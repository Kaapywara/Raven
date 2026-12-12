use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

use crate::domain::models::{
    DownloadProgressEvent, DownloadRequest, DownloadResult, DownloadState, EngineInstallProgress,
    EngineInstallSummary, EngineStatus, EngineUpdateResult, EnqueueRequest, HistoryRecord,
    MediaMetadata, Platform, PlaylistMetadata, PolicyStatus, QueueJobSnapshot, RavenError,
};
use crate::domain::platform::{detect_platform, looks_like_direct_media};
use crate::domain::policy::ContentPolicyEngine;
use crate::domain::validation::{
    resolve_and_validate_host, validate_destination_dir, validate_url_syntax,
};
use crate::infra::direct_http::{download_direct_http, probe_direct_media};
use crate::infra::engines::{detect_all_engines, resolve_gallery_dl_binary, resolve_ytdlp_binary};
use crate::infra::gallery_dl::probe_single_item_with_gallery_dl;
use crate::infra::process::TaskRegistry;
use crate::infra::queue::QueueManager;
use crate::infra::storage::RavenStorage;
use crate::infra::updater::{
    install_deno_with_progress, install_ffmpeg_with_progress,
    install_missing_engines as install_missing_engines_core, install_ytdlp_with_progress,
    rollback_ytdlp as rollback_ytdlp_bin,
};
use crate::infra::ytdlp::{
    analyze_playlist_with_ytdlp, analyze_with_ytdlp, download_mp4_with_ytdlp,
};

pub const PROGRESS_EVENT_NAME: &str = "raven://download-progress";
pub const QUEUE_EVENT_NAME: &str = "raven://queue-updated";
pub const ENGINE_INSTALL_EVENT_NAME: &str = "raven://engine-install-progress";

fn local_binaries_dir() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Raven")
        .join("binaries")
}

async fn ensure_queue_idle_for_engine_change(queue: &QueueManager) -> Result<(), RavenError> {
    if queue.has_active_jobs().await {
        return Err(RavenError::Execution(
            "aguarde a conclusão ou cancele as tarefas ativas na fila antes de instalar ou atualizar motores."
                .into(),
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn detect_engines() -> Result<EngineStatus, RavenError> {
    Ok(detect_all_engines().await)
}

#[tauri::command]
pub fn get_policy_status(
    policy: State<'_, ContentPolicyEngine>,
) -> Result<PolicyStatus, RavenError> {
    Ok(policy.status())
}

#[tauri::command]
pub fn default_download_dir() -> Result<String, RavenError> {
    let dir = dirs::download_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| {
            RavenError::InvalidDestination(
                "não foi possível localizar a pasta de Downloads.".into(),
            )
        })?;
    Ok(dir.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn analyze_url(
    policy: State<'_, ContentPolicyEngine>,
    url: String,
) -> Result<MediaMetadata, RavenError> {
    let parsed = validate_url_syntax(&url)?;
    // Mandatory Raven Content Policy check BEFORE any network resolution or engine call
    policy.enforce_url(&parsed)?;
    resolve_and_validate_host(&parsed).await?;

    let platform = detect_platform(&parsed);
    if platform == Platform::DirectHttp || looks_like_direct_media(&parsed) {
        return probe_direct_media(&parsed, &policy).await;
    }

    if let Some(ytdlp_bin) = resolve_ytdlp_binary().await {
        match analyze_with_ytdlp(&ytdlp_bin, &parsed, platform, &policy).await {
            Ok(meta) => return Ok(meta),
            Err(
                err @ (RavenError::ContentBlocked
                | RavenError::PolicyUnavailable(_)
                | RavenError::DrmProtected
                | RavenError::AuthOrPrivateContent(_)
                | RavenError::BlockedNetworkTarget(_)),
            ) => return Err(err),
            Err(primary_err) => {
                if matches!(
                    platform,
                    Platform::Pinterest | Platform::Instagram | Platform::X
                ) {
                    if let Some(gdl) = resolve_gallery_dl_binary().await {
                        match probe_single_item_with_gallery_dl(&gdl, &parsed, platform, &policy)
                            .await
                        {
                            Ok(fallback_meta) => return Ok(fallback_meta),
                            Err(RavenError::ContentBlocked) => {
                                return Err(RavenError::ContentBlocked)
                            }
                            Err(_) => {}
                        }
                    }
                }
                return Err(primary_err);
            }
        }
    }

    if matches!(
        platform,
        Platform::Pinterest | Platform::Instagram | Platform::X
    ) {
        if let Some(gdl) = resolve_gallery_dl_binary().await {
            return probe_single_item_with_gallery_dl(&gdl, &parsed, platform, &policy).await;
        }
    }

    Err(RavenError::MissingEngine(
        "yt-dlp não encontrado no PATH ou na pasta do Raven. Instale yt-dlp para analisar links de plataformas."
            .into(),
    ))
}

#[tauri::command]
pub async fn analyze_playlist(
    policy: State<'_, ContentPolicyEngine>,
    url: String,
) -> Result<PlaylistMetadata, RavenError> {
    let parsed = validate_url_syntax(&url)?;
    policy.enforce_url(&parsed)?;
    resolve_and_validate_host(&parsed).await?;

    let ytdlp_bin = resolve_ytdlp_binary().await.ok_or_else(|| {
        RavenError::MissingEngine("yt-dlp é necessário para analisar playlists.".into())
    })?;
    let platform = detect_platform(&parsed);
    analyze_playlist_with_ytdlp(&ytdlp_bin, &parsed, platform, &policy).await
}

#[tauri::command]
pub async fn enqueue_download(
    app: AppHandle,
    queue: State<'_, QueueManager>,
    request: EnqueueRequest,
) -> Result<QueueJobSnapshot, RavenError> {
    let emit_app = app.clone();
    let bound = queue.with_callback(Arc::new(move |snap| {
        let _ = emit_app.emit(QUEUE_EVENT_NAME, snap);
    }));
    bound.enqueue(request).await
}

#[tauri::command]
pub async fn list_queue(
    queue: State<'_, QueueManager>,
) -> Result<Vec<QueueJobSnapshot>, RavenError> {
    Ok(queue.list_jobs().await)
}

#[tauri::command]
pub async fn cancel_queue_job(
    queue: State<'_, QueueManager>,
    job_id: String,
) -> Result<bool, RavenError> {
    Ok(queue.cancel(&job_id).await)
}

#[tauri::command]
pub async fn retry_queue_job(
    app: AppHandle,
    queue: State<'_, QueueManager>,
    job_id: String,
) -> Result<QueueJobSnapshot, RavenError> {
    let emit_app = app.clone();
    let bound = queue.with_callback(Arc::new(move |snap| {
        let _ = emit_app.emit(QUEUE_EVENT_NAME, snap);
    }));
    bound.retry(&job_id).await
}

#[tauri::command]
pub async fn remove_queue_job(
    queue: State<'_, QueueManager>,
    job_id: String,
) -> Result<bool, RavenError> {
    Ok(queue.remove(&job_id).await)
}

#[tauri::command]
pub async fn set_concurrency(
    queue: State<'_, QueueManager>,
    storage: State<'_, RavenStorage>,
    concurrency: usize,
) -> Result<usize, RavenError> {
    let applied = queue.set_concurrency(concurrency).await;
    let _ = storage.set_setting("concurrency", &applied.to_string());
    Ok(applied)
}

#[tauri::command]
pub async fn get_concurrency(queue: State<'_, QueueManager>) -> Result<usize, RavenError> {
    Ok(queue.get_concurrency().await)
}

#[tauri::command]
pub fn search_history(
    storage: State<'_, RavenStorage>,
    query: Option<String>,
) -> Result<Vec<HistoryRecord>, RavenError> {
    storage.search_history(query.as_deref(), 100)
}

#[tauri::command]
pub fn clear_history(storage: State<'_, RavenStorage>) -> Result<usize, RavenError> {
    storage.clear_history()
}

#[tauri::command]
pub fn get_history_enabled(storage: State<'_, RavenStorage>) -> Result<bool, RavenError> {
    storage.is_history_enabled()
}

#[tauri::command]
pub async fn update_ytdlp(
    app: AppHandle,
    queue: State<'_, QueueManager>,
) -> Result<EngineUpdateResult, RavenError> {
    ensure_queue_idle_for_engine_change(&queue).await?;
    let bin_dir = local_binaries_dir();
    let emit_app = app.clone();
    install_ytdlp_with_progress(&bin_dir, move |ev: EngineInstallProgress| {
        let _ = emit_app.emit(ENGINE_INSTALL_EVENT_NAME, ev);
    })
    .await
}

#[tauri::command]
pub async fn install_ffmpeg(
    app: AppHandle,
    queue: State<'_, QueueManager>,
) -> Result<EngineUpdateResult, RavenError> {
    ensure_queue_idle_for_engine_change(&queue).await?;
    let bin_dir = local_binaries_dir();
    let emit_app = app.clone();
    install_ffmpeg_with_progress(&bin_dir, move |ev: EngineInstallProgress| {
        let _ = emit_app.emit(ENGINE_INSTALL_EVENT_NAME, ev);
    })
    .await
}

#[tauri::command]
pub async fn install_deno(
    app: AppHandle,
    queue: State<'_, QueueManager>,
) -> Result<EngineUpdateResult, RavenError> {
    ensure_queue_idle_for_engine_change(&queue).await?;
    let bin_dir = local_binaries_dir();
    let emit_app = app.clone();
    install_deno_with_progress(&bin_dir, move |ev: EngineInstallProgress| {
        let _ = emit_app.emit(ENGINE_INSTALL_EVENT_NAME, ev);
    })
    .await
}

#[tauri::command]
pub async fn install_missing_engines(
    app: AppHandle,
    queue: State<'_, QueueManager>,
) -> Result<EngineInstallSummary, RavenError> {
    ensure_queue_idle_for_engine_change(&queue).await?;
    let bin_dir = local_binaries_dir();
    let emit_app = app.clone();
    install_missing_engines_core(&bin_dir, move |ev: EngineInstallProgress| {
        let _ = emit_app.emit(ENGINE_INSTALL_EVENT_NAME, ev);
    })
    .await
}

#[tauri::command]
pub async fn rollback_ytdlp(queue: State<'_, QueueManager>) -> Result<String, RavenError> {
    ensure_queue_idle_for_engine_change(&queue).await?;
    let bin_dir = local_binaries_dir();
    rollback_ytdlp_bin(&bin_dir).await
}

/// Safely reveals a downloaded file's parent folder in the OS file manager.
/// Never executes or auto-opens the downloaded media file itself.
#[tauri::command]
pub fn reveal_in_folder(path: String) -> Result<(), RavenError> {
    let target = std::path::PathBuf::from(&path);
    if !target.exists() {
        return Err(RavenError::InvalidDestination(
            "o arquivo ou pasta não existe mais neste caminho.".into(),
        ));
    }

    #[cfg(target_os = "windows")]
    {
        if target.is_file() {
            let arg = format!("/select,{}", target.display());
            std::process::Command::new("explorer.exe")
                .arg(arg)
                .spawn()
                .map_err(|e| RavenError::Execution(format!("falha ao abrir Explorer: {e}")))?;
        } else {
            std::process::Command::new("explorer.exe")
                .arg(&target)
                .spawn()
                .map_err(|e| RavenError::Execution(format!("falha ao abrir Explorer: {e}")))?;
        }
    }

    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if target.is_file() {
            cmd.arg("-R");
        }
        cmd.arg(&target)
            .spawn()
            .map_err(|e| RavenError::Execution(format!("falha ao abrir Finder: {e}")))?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if target.is_file() {
            target.parent().unwrap_or(&target)
        } else {
            &target
        };
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| {
                RavenError::Execution(format!("falha ao abrir gerenciador de arquivos: {e}"))
            })?;
    }

    Ok(())
}

#[tauri::command]
pub fn set_history_enabled(
    storage: State<'_, RavenStorage>,
    enabled: bool,
) -> Result<bool, RavenError> {
    storage.set_history_enabled(enabled)?;
    Ok(enabled)
}

#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    registry: State<'_, TaskRegistry>,
    policy: State<'_, ContentPolicyEngine>,
    request: DownloadRequest,
) -> Result<DownloadResult, RavenError> {
    let parsed = validate_url_syntax(&request.url)?;
    policy.enforce_url(&parsed)?;
    resolve_and_validate_host(&parsed).await?;
    let dest_dir = validate_destination_dir(&request.destination_dir)?;

    let task_id = if request.task_id.trim().is_empty() {
        uuid::Uuid::new_v4().to_string()
    } else {
        request.task_id.clone()
    };

    let cancel_rx = registry.register(&task_id).await;
    let emit_app = app.clone();
    let emit_progress = move |ev: DownloadProgressEvent| {
        let _ = emit_app.emit(PROGRESS_EVENT_NAME, ev);
    };

    emit_progress(DownloadProgressEvent {
        task_id: task_id.clone(),
        state: DownloadState::Downloading,
        percent: Some(0.0),
        downloaded_bytes: 0,
        total_bytes: None,
        speed_bytes_per_sec: None,
        eta_seconds: None,
        message: Some("Buscando sua migalha...".into()),
    });

    let result = if request.direct_http || looks_like_direct_media(&parsed) {
        download_direct_http(
            &task_id,
            &parsed,
            &dest_dir,
            request.preferred_filename.as_deref(),
            &policy,
            cancel_rx,
            emit_progress,
        )
        .await
    } else {
        let ytdlp_bin = match resolve_ytdlp_binary().await {
            Some(bin) => bin,
            None => {
                registry.remove(&task_id).await;
                return Err(RavenError::MissingEngine(
                    "yt-dlp não encontrado para baixar este link.".into(),
                ));
            }
        };

        download_mp4_with_ytdlp(
            &ytdlp_bin,
            &task_id,
            &parsed,
            &dest_dir,
            request.preferred_filename.as_deref(),
            request.quality,
            &policy,
            cancel_rx,
            emit_progress,
        )
        .await
    };

    registry.remove(&task_id).await;
    result
}

#[tauri::command]
pub async fn cancel_download(
    registry: State<'_, TaskRegistry>,
    task_id: String,
) -> Result<bool, RavenError> {
    Ok(registry.cancel(&task_id).await)
}
