use std::path::Path;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::redirect::Policy;
use reqwest::{Method, Response};
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;
use url::Url;

use crate::domain::models::{
    DownloadProgressEvent, DownloadResult, DownloadState, MediaFormatSummary, MediaMetadata,
    Platform, QualityPreset, RavenError,
};
use crate::domain::policy::ContentPolicyEngine;
use crate::domain::validation::{
    redact_sensitive_query_params, resolve_and_validate_host, resolve_unique_path,
    sanitize_filename, validate_url_syntax,
};

const MAX_REDIRECTS: usize = 5;

/// Executes an HTTP request with manual SSRF-safe + Content-Policy-enforced redirect handling
/// and DNS pinning (`resolve_to_addrs`) before every network hop.
async fn send_ssrf_safe_request(
    method: Method,
    initial_url: &Url,
    policy: &ContentPolicyEngine,
) -> Result<(Response, Url), RavenError> {
    let mut current = validate_url_syntax(initial_url.as_str())?;
    policy.enforce_url(&current)?;

    for hop in 0..=MAX_REDIRECTS {
        policy.enforce_url(&current)?;
        let host = current
            .host_str()
            .ok_or_else(|| RavenError::InvalidUrl("host ausente.".into()))?
            .to_string();
        let approved_addrs = resolve_and_validate_host(&current).await?;

        let client = reqwest::Client::builder()
            .user_agent("Raven/0.3.0")
            .no_proxy()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(600))
            .redirect(Policy::none())
            .resolve_to_addrs(&host, &approved_addrs)
            .build()
            .map_err(|e| {
                RavenError::Execution(format!("falha ao inicializar cliente HTTP: {e}"))
            })?;

        let resp = client
            .request(method.clone(), current.clone())
            .send()
            .await
            .map_err(|e| RavenError::Network(e.to_string()))?;

        if resp.status().is_redirection() {
            if hop == MAX_REDIRECTS {
                return Err(RavenError::Network(
                    "limite de redirecionamentos excedido.".into(),
                ));
            }
            let location = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| {
                    RavenError::Network("redirecionamento sem cabeçalho Location.".into())
                })?;

            let joined = current
                .join(location)
                .map_err(|_| RavenError::InvalidUrl("redirecionamento inválido.".into()))?;
            current = validate_url_syntax(joined.as_str())?;
            policy.enforce_url(&current)?;
            continue;
        }

        return Ok((resp, current));
    }

    Err(RavenError::Network(
        "limite de redirecionamentos excedido.".into(),
    ))
}

fn infer_extension_from_content_type(content_type: Option<&str>, url: &Url) -> String {
    if let Some(ct) = content_type {
        let main = ct
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        match main.as_str() {
            "video/mp4" => return "mp4".into(),
            "video/webm" => return "webm".into(),
            "video/x-matroska" => return "mkv".into(),
            "video/quicktime" => return "mov".into(),
            "audio/mpeg" => return "mp3".into(),
            "audio/wav" | "audio/x-wav" => return "wav".into(),
            "image/gif" => return "gif".into(),
            "image/png" => return "png".into(),
            "image/jpeg" => return "jpg".into(),
            "image/webp" => return "webp".into(),
            _ => {}
        }
    }

    url.path_segments()
        .and_then(|mut s| s.next_back())
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| sanitize_filename(ext, "mp4").to_ascii_lowercase())
        .filter(|ext| !ext.is_empty() && ext.len() <= 8)
        .unwrap_or_else(|| "mp4".into())
}

fn infer_title_from_url(url: &Url) -> String {
    let raw = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .unwrap_or("midia-raven");
    let stem = raw.rsplit_once('.').map(|(s, _)| s).unwrap_or(raw);
    sanitize_filename(stem, "midia-raven")
}

pub async fn probe_direct_media(
    url: &Url,
    policy: &ContentPolicyEngine,
) -> Result<MediaMetadata, RavenError> {
    let (resp, final_url) = send_ssrf_safe_request(Method::HEAD, url, policy).await?;

    if !resp.status().is_success() {
        return Err(RavenError::ContentUnavailable(format!(
            "servidor retornou HTTP {}.",
            resp.status().as_u16()
        )));
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let content_length = resp
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());

    let ext = infer_extension_from_content_type(content_type.as_deref(), &final_url);
    let title = infer_title_from_url(&final_url);

    let mut warnings = Vec::new();
    if let Some(ct) = &content_type {
        if ct.starts_with("text/html") {
            warnings.push(
                "A URL respondeu HTML em vez de mídia direta; recomenda-se o motor yt-dlp.".into(),
            );
        }
    }

    // Do not assume audio presence from MIME type alone; confirmed locally via FFprobe.
    let is_audio_mime = content_type
        .as_deref()
        .is_some_and(|c| c.starts_with("audio/"));

    Ok(MediaMetadata {
        url: url.to_string(),
        sanitized_url: redact_sensitive_query_params(url),
        platform: Platform::DirectHttp,
        title: title.clone(),
        thumbnail_url: None,
        duration_seconds: None,
        uploader: final_url.host_str().map(str::to_string),
        is_direct_media: true,
        estimated_bytes: content_length,
        has_audio: if is_audio_mime { Some(true) } else { None },
        max_height: None,
        available_qualities: vec![QualityPreset::Best],
        formats: vec![MediaFormatSummary {
            format_id: "direct".into(),
            ext: ext.clone(),
            resolution: None,
            height: None,
            fps: None,
            vcodec: content_type,
            acodec: None,
            filesize_bytes: content_length,
            has_audio: is_audio_mime,
        }],
        warnings,
        suggested_filename: format!("{title}.{ext}"),
        extractor_used: "reqwest-direct".into(),
    })
}

pub async fn download_direct_http<F>(
    task_id: &str,
    url: &Url,
    destination_dir: &Path,
    preferred_filename: Option<&str>,
    policy: &ContentPolicyEngine,
    mut cancel_rx: watch::Receiver<bool>,
    on_progress: F,
) -> Result<DownloadResult, RavenError>
where
    F: Fn(DownloadProgressEvent) + Send + Sync,
{
    policy.enforce_url(url)?;
    if *cancel_rx.borrow() {
        return Err(RavenError::Cancelled);
    }

    let (response, final_url) = send_ssrf_safe_request(Method::GET, url, policy).await?;

    if !response.status().is_success() {
        return Err(RavenError::ContentUnavailable(format!(
            "servidor retornou HTTP {}.",
            response.status().as_u16()
        )));
    }

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    let total_bytes = response.content_length();
    let ext = infer_extension_from_content_type(content_type, &final_url);
    let stem = preferred_filename
        .map(|f| f.rsplit_once('.').map(|(s, _)| s).unwrap_or(f))
        .map(|s| sanitize_filename(s, "midia-raven"))
        .unwrap_or_else(|| infer_title_from_url(&final_url));

    let final_path = resolve_unique_path(destination_dir, &stem, &ext);
    let temp_path = destination_dir.join(format!(
        ".{}.{}.raven.part",
        sanitize_filename(&stem, "midia"),
        uuid::Uuid::new_v4().simple()
    ));

    let mut file = fs::File::create(&temp_path)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao criar arquivo temporário: {e}")))?;

    let mut stream = response.bytes_stream();
    let mut downloaded: u64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now();

    loop {
        tokio::select! {
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    drop(file);
                    let _ = fs::remove_file(&temp_path).await;
                    on_progress(DownloadProgressEvent {
                        task_id: task_id.to_string(),
                        state: DownloadState::Cancelled,
                        percent: None,
                        downloaded_bytes: downloaded,
                        total_bytes,
                        speed_bytes_per_sec: None,
                        eta_seconds: None,
                        message: Some("Download cancelado e arquivo temporário removido.".into()),
                    });
                    return Err(RavenError::Cancelled);
                }
            }
            next = stream.next() => {
                match next {
                    Some(Ok(chunk)) => {
                        if let Err(e) = file.write_all(&chunk).await {
                            drop(file);
                            let _ = fs::remove_file(&temp_path).await;
                            return Err(RavenError::Execution(format!("erro ao gravar em disco: {e}")));
                        }
                        downloaded += chunk.len() as u64;

                        if last_emit.elapsed() >= Duration::from_millis(120) {
                            let elapsed = started.elapsed().as_secs_f64().max(0.001);
                            let speed = downloaded as f64 / elapsed;
                            let percent = total_bytes.map(|t| if t > 0 { (downloaded as f64 / t as f64) * 100.0 } else { 0.0 });
                            let eta = total_bytes.and_then(|t| {
                                if speed > 1.0 && t > downloaded {
                                    Some(((t - downloaded) as f64 / speed) as u64)
                                } else {
                                    None
                                }
                            });
                            on_progress(DownloadProgressEvent {
                                task_id: task_id.to_string(),
                                state: DownloadState::Downloading,
                                percent,
                                downloaded_bytes: downloaded,
                                total_bytes,
                                speed_bytes_per_sec: Some(speed),
                                eta_seconds: eta,
                                message: None,
                            });
                            last_emit = Instant::now();
                        }
                    }
                    Some(Err(e)) => {
                        drop(file);
                        let _ = fs::remove_file(&temp_path).await;
                        return Err(RavenError::Network(format!("interrupção durante download: {e}")));
                    }
                    None => break,
                }
            }
        }
    }

    file.flush()
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao sincronizar arquivo: {e}")))?;
    drop(file);

    fs::rename(&temp_path, &final_path)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao mover arquivo final: {e}")))?;

    on_progress(DownloadProgressEvent {
        task_id: task_id.to_string(),
        state: DownloadState::Completed,
        percent: Some(100.0),
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.or(Some(downloaded)),
        speed_bytes_per_sec: None,
        eta_seconds: Some(0),
        message: Some("Mais um tesouro para o ninho.".into()),
    });

    Ok(DownloadResult {
        task_id: task_id.to_string(),
        output_path: final_path.to_string_lossy().into_owned(),
        bytes_written: downloaded,
        state: DownloadState::Completed,
        warnings: Vec::new(),
    })
}
