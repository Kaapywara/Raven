use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::fs;
use tokio::sync::{watch, Mutex};

use crate::domain::models::{
    DownloadProgressEvent, DownloadResult, DownloadState, EnqueueRequest, ExportFormat,
    QualityPreset, QueueJobSnapshot, RavenError,
};
use crate::domain::platform::{detect_platform, looks_like_direct_media};
use crate::domain::policy::ContentPolicyEngine;
use crate::domain::validation::{
    check_free_disk_space, redact_sensitive_query_params, resolve_and_validate_host,
    sanitize_filename, validate_destination_dir, validate_trim_bounds, validate_url_syntax,
};
use crate::infra::direct_http::download_direct_http;
use crate::infra::engines::{resolve_ffmpeg_binary, resolve_ffprobe_binary, resolve_ytdlp_binary};
use crate::infra::ffmpeg::{convert_local_media, plan_conversion, probe_local_media};
use crate::infra::storage::RavenStorage;
use crate::infra::ytdlp::download_mp4_with_ytdlp;

pub type QueueEventCallback = Arc<dyn Fn(QueueJobSnapshot) + Send + Sync>;

struct JobEntry {
    snapshot: QueueJobSnapshot,
    direct_http: bool,
    preferred_filename: Option<String>,
    trim_start_seconds: Option<f64>,
    trim_end_seconds: Option<f64>,
    cancel_tx: Option<watch::Sender<bool>>,
}

struct QueueState {
    max_concurrency: usize,
    active_count: usize,
    order: Vec<String>,
    pending: VecDeque<String>,
    jobs: HashMap<String, JobEntry>,
}

/// Concurrent download + conversion queue manager (default: 2 concurrent tasks).
#[derive(Clone)]
pub struct QueueManager {
    state: Arc<Mutex<QueueState>>,
    policy: ContentPolicyEngine,
    storage: Option<RavenStorage>,
    on_update: Option<QueueEventCallback>,
}

impl Default for QueueManager {
    fn default() -> Self {
        Self::new(2, ContentPolicyEngine::default(), None, None)
    }
}

impl QueueManager {
    pub fn new(
        max_concurrency: usize,
        policy: ContentPolicyEngine,
        storage: Option<RavenStorage>,
        on_update: Option<QueueEventCallback>,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(QueueState {
                max_concurrency: max_concurrency.clamp(1, 4),
                active_count: 0,
                order: Vec::new(),
                pending: VecDeque::new(),
                jobs: HashMap::new(),
            })),
            policy,
            storage,
            on_update,
        }
    }

    pub fn with_callback(&self, cb: QueueEventCallback) -> Self {
        Self {
            state: self.state.clone(),
            policy: self.policy.clone(),
            storage: self.storage.clone(),
            on_update: Some(cb),
        }
    }

    pub async fn get_concurrency(&self) -> usize {
        self.state.lock().await.max_concurrency
    }

    pub async fn has_active_jobs(&self) -> bool {
        let st = self.state.lock().await;
        st.active_count > 0 || !st.pending.is_empty()
    }

    pub async fn set_concurrency(&self, next: usize) -> usize {
        let clamped = next.clamp(1, 4);
        {
            let mut st = self.state.lock().await;
            st.max_concurrency = clamped;
        }
        self.pump().await;
        clamped
    }

    pub async fn list_jobs(&self) -> Vec<QueueJobSnapshot> {
        let st = self.state.lock().await;
        st.order
            .iter()
            .filter_map(|id| st.jobs.get(id).map(|e| e.snapshot.clone()))
            .collect()
    }

    pub async fn enqueue(&self, req: EnqueueRequest) -> Result<QueueJobSnapshot, RavenError> {
        let parsed = validate_url_syntax(&req.url)?;
        self.policy.enforce_url(&parsed)?;
        let dest_dir = validate_destination_dir(&req.destination_dir)?;
        // Guard against full disks (require at least 50 MB free before starting)
        check_free_disk_space(&dest_dir, 50 * 1024 * 1024)?;
        let (trim_start, trim_end) =
            validate_trim_bounds(req.trim_start_seconds, req.trim_end_seconds)?;

        let platform = req.platform.unwrap_or_else(|| detect_platform(&parsed));
        let id = uuid::Uuid::new_v4().to_string();
        let title = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| parsed.host_str().unwrap_or("Mídia").to_string());

        let snapshot = QueueJobSnapshot {
            id: id.clone(),
            url: parsed.to_string(),
            sanitized_url: redact_sensitive_query_params(&parsed),
            title,
            platform,
            export_format: req.export_format,
            quality: req.quality,
            destination_dir: req.destination_dir,
            state: DownloadState::Queued,
            percent: None,
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bytes_per_sec: None,
            eta_seconds: None,
            output_path: None,
            message: Some("Na fila aguardando vaga...".into()),
            error: None,
            warnings: Vec::new(),
            retries: 0,
        };

        {
            let mut st = self.state.lock().await;
            st.order.insert(0, id.clone());
            st.pending.push_back(id.clone());
            st.jobs.insert(
                id.clone(),
                JobEntry {
                    snapshot: snapshot.clone(),
                    direct_http: req.direct_http || looks_like_direct_media(&parsed),
                    preferred_filename: req.preferred_filename,
                    trim_start_seconds: trim_start,
                    trim_end_seconds: trim_end,
                    cancel_tx: None,
                },
            );
        }

        self.emit(&snapshot);
        self.pump().await;
        Ok(snapshot)
    }

    pub async fn cancel(&self, job_id: &str) -> bool {
        let mut updated_snapshot = None;
        {
            let mut st = self.state.lock().await;
            st.pending.retain(|id| id != job_id);
            if let Some(entry) = st.jobs.get_mut(job_id) {
                if let Some(tx) = &entry.cancel_tx {
                    let _ = tx.send(true);
                    return true;
                }
                if entry.snapshot.state == DownloadState::Queued {
                    entry.snapshot.state = DownloadState::Cancelled;
                    entry.snapshot.message = Some("Cancelado antes de iniciar.".into());
                    updated_snapshot = Some(entry.snapshot.clone());
                }
            }
        }
        if let Some(snap) = updated_snapshot {
            self.emit(&snap);
            return true;
        }
        false
    }

    pub async fn retry(&self, job_id: &str) -> Result<QueueJobSnapshot, RavenError> {
        let snapshot = {
            let mut st = self.state.lock().await;
            let entry = st
                .jobs
                .get_mut(job_id)
                .ok_or_else(|| RavenError::Execution("tarefa não encontrada na fila.".into()))?;
            if !matches!(
                entry.snapshot.state,
                DownloadState::Failed | DownloadState::Cancelled
            ) {
                return Ok(entry.snapshot.clone());
            }
            entry.snapshot.state = DownloadState::Queued;
            entry.snapshot.percent = None;
            entry.snapshot.downloaded_bytes = 0;
            entry.snapshot.speed_bytes_per_sec = None;
            entry.snapshot.eta_seconds = None;
            entry.snapshot.error = None;
            entry.snapshot.message = Some("Reenfileirado para nova tentativa...".into());
            entry.snapshot.retries += 1;
            let snap = entry.snapshot.clone();
            st.pending.push_back(job_id.to_string());
            snap
        };

        self.emit(&snapshot);
        self.pump().await;
        Ok(snapshot)
    }

    pub async fn remove(&self, job_id: &str) -> bool {
        let mut st = self.state.lock().await;
        if let Some(entry) = st.jobs.get(job_id) {
            if matches!(
                entry.snapshot.state,
                DownloadState::Downloading | DownloadState::Converting | DownloadState::Analyzing
            ) {
                return false;
            }
        }
        st.pending.retain(|id| id != job_id);
        st.order.retain(|id| id != job_id);
        st.jobs.remove(job_id).is_some()
    }

    fn pump(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            let mut to_spawn = Vec::new();
            {
                let mut st = self.state.lock().await;
                while st.active_count < st.max_concurrency {
                    let Some(job_id) = st.pending.pop_front() else {
                        break;
                    };
                    if let Some(entry) = st.jobs.get_mut(&job_id) {
                        if entry.snapshot.state != DownloadState::Queued {
                            continue;
                        }
                        let (tx, rx) = watch::channel(false);
                        entry.cancel_tx = Some(tx);
                        entry.snapshot.state = DownloadState::Downloading;
                        entry.snapshot.message = Some("Buscando sua migalha...".into());
                        to_spawn.push((
                            job_id,
                            entry.snapshot.clone(),
                            entry.direct_http,
                            entry.preferred_filename.clone(),
                            entry.trim_start_seconds,
                            entry.trim_end_seconds,
                            rx,
                        ));
                        st.active_count += 1;
                    }
                }
            }

            for (job_id, snap, direct_http, preferred_filename, trim_start, trim_end, cancel_rx) in
                to_spawn
            {
                self.emit(&snap);
                let manager = self.clone();
                tokio::spawn(async move {
                    manager
                        .run_job(
                            job_id,
                            snap,
                            direct_http,
                            preferred_filename,
                            trim_start,
                            trim_end,
                            cancel_rx,
                        )
                        .await;
                });
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_job(
        &self,
        job_id: String,
        initial: QueueJobSnapshot,
        direct_http: bool,
        preferred_filename: Option<String>,
        trim_start: Option<f64>,
        trim_end: Option<f64>,
        cancel_rx: watch::Receiver<bool>,
    ) {
        let outcome = self
            .execute_pipeline(
                &job_id,
                &initial,
                direct_http,
                preferred_filename.as_deref(),
                trim_start,
                trim_end,
                cancel_rx,
            )
            .await;

        let final_snapshot = {
            let mut st = self.state.lock().await;
            st.active_count = st.active_count.saturating_sub(1);
            if let Some(entry) = st.jobs.get_mut(&job_id) {
                entry.cancel_tx = None;
                match outcome {
                    Ok(res) => {
                        entry.snapshot.state = DownloadState::Completed;
                        entry.snapshot.percent = Some(100.0);
                        entry.snapshot.downloaded_bytes = res.bytes_written;
                        entry.snapshot.total_bytes = Some(res.bytes_written);
                        entry.snapshot.speed_bytes_per_sec = None;
                        entry.snapshot.eta_seconds = Some(0);
                        entry.snapshot.output_path = Some(res.output_path);
                        entry.snapshot.warnings = res.warnings;
                        entry.snapshot.error = None;
                        entry.snapshot.message = Some("Mais um tesouro para o ninho.".into());
                    }
                    Err(RavenError::Cancelled) => {
                        entry.snapshot.state = DownloadState::Cancelled;
                        entry.snapshot.speed_bytes_per_sec = None;
                        entry.snapshot.eta_seconds = None;
                        entry.snapshot.error = None;
                        entry.snapshot.message = Some("Download cancelado.".into());
                    }
                    Err(err) => {
                        entry.snapshot.state = DownloadState::Failed;
                        entry.snapshot.speed_bytes_per_sec = None;
                        entry.snapshot.eta_seconds = None;
                        entry.snapshot.error = Some(err.to_string());
                        entry.snapshot.message = None;
                    }
                }
                Some(entry.snapshot.clone())
            } else {
                None
            }
        };

        if let Some(snap) = final_snapshot {
            if snap.state == DownloadState::Completed {
                if let Some(storage) = &self.storage {
                    let _ = storage.record_completed_job(&snap);
                }
            }
            self.emit(&snap);
        }

        // Pump next queued job into the freed concurrency slot
        let next_mgr = self.clone();
        tokio::spawn(async move {
            next_mgr.pump().await;
        });
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_pipeline(
        &self,
        job_id: &str,
        snap: &QueueJobSnapshot,
        direct_http: bool,
        preferred_filename: Option<&str>,
        trim_start: Option<f64>,
        trim_end: Option<f64>,
        cancel_rx: watch::Receiver<bool>,
    ) -> Result<DownloadResult, RavenError> {
        let parsed = validate_url_syntax(&snap.url)?;
        self.policy.enforce_url(&parsed)?;
        resolve_and_validate_host(&parsed).await?;
        let dest_dir = validate_destination_dir(&snap.destination_dir)?;

        let progress_manager = self.clone();
        let progress_id = job_id.to_string();
        let on_progress = move |ev: DownloadProgressEvent| {
            let mgr = progress_manager.clone();
            let id = progress_id.clone();
            tokio::spawn(async move {
                mgr.apply_progress(&id, ev).await;
            });
        };

        // Download raw media first into destination_dir (or temp workspace if converting)
        let has_trim = trim_start.is_some() || trim_end.is_some();
        let needs_conversion = snap.export_format != ExportFormat::Mp4
            || snap.quality != QualityPreset::Best
            || has_trim;
        let stage_dir = if needs_conversion {
            let dir = dest_dir.join(format!(".raven-stage-{}", uuid::Uuid::new_v4().simple()));
            fs::create_dir_all(&dir).await.map_err(|e| {
                RavenError::Execution(format!("falha ao preparar pasta temporária: {e}"))
            })?;
            dir
        } else {
            dest_dir.clone()
        };

        let raw_result = if direct_http {
            download_direct_http(
                job_id,
                &parsed,
                &stage_dir,
                preferred_filename,
                &self.policy,
                cancel_rx.clone(),
                on_progress.clone(),
            )
            .await
        } else {
            let ytdlp_bin = resolve_ytdlp_binary().await.ok_or_else(|| {
                RavenError::MissingEngine("yt-dlp não encontrado para baixar este link.".into())
            })?;
            download_mp4_with_ytdlp(
                &ytdlp_bin,
                job_id,
                &parsed,
                &stage_dir,
                preferred_filename,
                snap.quality,
                &self.policy,
                cancel_rx.clone(),
                on_progress.clone(),
            )
            .await
        };

        let downloaded = match raw_result {
            Ok(res) => res,
            Err(err) => {
                if needs_conversion {
                    let _ = fs::remove_dir_all(&stage_dir).await;
                }
                return Err(err);
            }
        };

        if !needs_conversion {
            return Ok(downloaded);
        }

        // Convert / remux via FFprobe + FFmpeg
        let ffmpeg_bin = match resolve_ffmpeg_binary().await {
            Some(bin) => bin,
            None => {
                let _ = fs::remove_dir_all(&stage_dir).await;
                return Err(RavenError::MissingEngine(
                    "FFmpeg é necessário para converter para o formato ou qualidade escolhida."
                        .into(),
                ));
            }
        };
        let ffprobe_bin = resolve_ffprobe_binary().await.ok_or_else(|| {
            RavenError::MissingEngine(
                "FFprobe é necessário para inspecionar e validar a mídia antes da conversão."
                    .into(),
            )
        })?;

        let raw_path = PathBuf::from(&downloaded.output_path);
        let probe = match probe_local_media(&ffprobe_bin, &raw_path).await {
            Ok(p) => p,
            Err(err) => {
                let _ = fs::remove_dir_all(&stage_dir).await;
                return Err(err);
            }
        };

        let plan = match plan_conversion(
            &probe,
            snap.export_format,
            snap.quality,
            trim_start,
            trim_end,
        ) {
            Ok(p) => p,
            Err(err) => {
                let _ = fs::remove_dir_all(&stage_dir).await;
                return Err(err);
            }
        };

        let stem = preferred_filename
            .map(|f| f.rsplit_once('.').map(|(s, _)| s).unwrap_or(f))
            .unwrap_or(&snap.title);
        let safe_stem = sanitize_filename(stem, "midia-raven");

        let converted_path = convert_local_media(
            &ffmpeg_bin,
            Some(&ffprobe_bin),
            job_id,
            &raw_path,
            &dest_dir,
            &safe_stem,
            &probe,
            &plan,
            cancel_rx,
            on_progress,
        )
        .await;

        // Always clean up staging directory
        let _ = fs::remove_dir_all(&stage_dir).await;

        let final_path = converted_path?;
        let bytes_written = fs::metadata(&final_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);

        Ok(DownloadResult {
            task_id: job_id.to_string(),
            output_path: final_path.to_string_lossy().into_owned(),
            bytes_written,
            state: DownloadState::Completed,
            warnings: plan.warnings,
        })
    }

    async fn apply_progress(&self, job_id: &str, ev: DownloadProgressEvent) {
        let snap = {
            let mut st = self.state.lock().await;
            let Some(entry) = st.jobs.get_mut(job_id) else {
                return;
            };
            if matches!(
                entry.snapshot.state,
                DownloadState::Completed | DownloadState::Failed | DownloadState::Cancelled
            ) {
                return;
            }
            // Don't prematurely flip to Completed before conversion finishes
            if ev.state != DownloadState::Completed {
                entry.snapshot.state = ev.state;
            }
            if ev.percent.is_some() {
                entry.snapshot.percent = ev.percent;
            }
            if ev.downloaded_bytes > 0 {
                entry.snapshot.downloaded_bytes = ev.downloaded_bytes;
            }
            if ev.total_bytes.is_some() {
                entry.snapshot.total_bytes = ev.total_bytes;
            }
            entry.snapshot.speed_bytes_per_sec = ev.speed_bytes_per_sec;
            entry.snapshot.eta_seconds = ev.eta_seconds;
            if ev.message.is_some() {
                entry.snapshot.message = ev.message;
            }
            entry.snapshot.clone()
        };
        self.emit(&snap);
    }

    fn emit(&self, snap: &QueueJobSnapshot) {
        if let Some(cb) = &self.on_update {
            cb(snap.clone());
        }
    }
}

/// Helper used by Tauri single-download command to inspect destination cleanly.
pub fn ensure_valid_dir(dir: &str) -> Result<PathBuf, RavenError> {
    validate_destination_dir(dir)
}

pub fn ensure_valid_dest_path(path: &Path) -> bool {
    path.exists()
}
