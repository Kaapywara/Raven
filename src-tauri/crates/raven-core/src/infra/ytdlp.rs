use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::Deserialize;
use tokio::fs;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;
use url::Url;

use crate::domain::models::{
    DownloadProgressEvent, DownloadResult, DownloadState, MediaFormatSummary, MediaMetadata,
    Platform, PlaylistItem, PlaylistMetadata, QualityPreset, RavenError,
};
use crate::domain::policy::ContentPolicyEngine;
use crate::domain::validation::{
    redact_sensitive_query_params, resolve_unique_path, sanitize_filename, validate_url_syntax,
};
use crate::infra::engines::{resolve_deno_binary, resolve_ffmpeg_binary};
use crate::infra::process::hidden_command;

#[derive(Debug, Deserialize)]
struct YtDlpJson {
    title: Option<String>,
    thumbnail: Option<String>,
    duration: Option<f64>,
    uploader: Option<String>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
    formats: Option<Vec<YtDlpFormat>>,
}

#[derive(Debug, Deserialize)]
struct YtDlpFormat {
    format_id: Option<String>,
    ext: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    vcodec: Option<String>,
    acodec: Option<String>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
}

pub fn classify_ytdlp_stderr(stderr: &str) -> RavenError {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("drm") || lower.contains("widevine") || lower.contains("fairplay") {
        return RavenError::DrmProtected;
    }
    if lower.contains("login")
        || lower.contains("sign in")
        || lower.contains("private")
        || lower.contains("authentication")
        || lower.contains("cookies")
        || lower.contains("403")
        || lower.contains("401")
    {
        return RavenError::AuthOrPrivateContent(
            "a origem exige autenticação ou restringe o acesso a este conteúdo.".into(),
        );
    }
    if lower.contains("404")
        || lower.contains("unavailable")
        || lower.contains("removed")
        || lower.contains("not found")
    {
        return RavenError::ContentUnavailable(
            "o link informado não está disponível na origem.".into(),
        );
    }
    if lower.contains("unable to download webpage")
        || lower.contains("timed out")
        || lower.contains("connection")
        || lower.contains("dns")
    {
        return RavenError::Network("falha de conexão ao consultar a origem.".into());
    }

    let first_error = stderr
        .lines()
        .find(|l| l.contains("ERROR:"))
        .unwrap_or("não foi possível extrair os metadados desta URL.")
        .trim()
        .to_string();

    RavenError::Execution(first_error)
}

pub async fn analyze_with_ytdlp(
    ytdlp_bin: &Path,
    url: &Url,
    platform: Platform,
    policy: &ContentPolicyEngine,
) -> Result<MediaMetadata, RavenError> {
    policy.enforce_url(url)?;
    let mut cmd = hidden_command(ytdlp_bin);
    cmd.arg("--ignore-config")
        .arg("--dump-single-json")
        .arg("--no-playlist")
        .arg("--no-warnings")
        .arg("--no-exec")
        .arg("--skip-download");

    if let Some(deno_bin) = resolve_deno_binary().await {
        cmd.arg("--js-runtimes")
            .arg(format!("deno:{}", deno_bin.display()));
    }

    let output = cmd
        .arg("--")
        .arg(url.as_str())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao invocar yt-dlp: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(classify_ytdlp_stderr(&stderr));
    }

    let parsed: YtDlpJson = serde_json::from_slice(&output.stdout)
        .map_err(|e| RavenError::Execution(format!("resposta JSON inesperada do yt-dlp: {e}")))?;

    let title = parsed
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Mídia sem título")
        .to_string();

    let mut formats = Vec::new();
    let mut has_any_audio = false;
    let mut max_height: Option<u32> = None;

    if let Some(raw_formats) = parsed.formats {
        for f in raw_formats {
            let vcodec = f.vcodec.filter(|v| v != "none");
            let acodec = f.acodec.filter(|a| a != "none");
            let has_audio = acodec.is_some();
            if has_audio {
                has_any_audio = true;
            }
            if let Some(h) = f.height {
                max_height = Some(max_height.map_or(h, |cur| cur.max(h)));
            }
            let resolution = match (f.width, f.height) {
                (Some(w), Some(h)) => Some(format!("{w}x{h}")),
                (None, Some(h)) => Some(format!("{h}p")),
                _ => None,
            };
            formats.push(MediaFormatSummary {
                format_id: f.format_id.unwrap_or_else(|| "unknown".into()),
                ext: f.ext.unwrap_or_else(|| "mp4".into()),
                resolution,
                height: f.height,
                fps: f.fps,
                vcodec,
                acodec,
                filesize_bytes: f.filesize.or(f.filesize_approx),
                has_audio,
            });
        }
    }

    let mut warnings = Vec::new();
    if !formats.is_empty() && !has_any_audio {
        warnings
            .push("Nenhum fluxo de áudio detectado nos formatos informados pela origem.".into());
    }

    let estimated_bytes = parsed
        .filesize
        .or(parsed.filesize_approx)
        .or_else(|| formats.iter().filter_map(|f| f.filesize_bytes).max());

    let safe_stem = sanitize_filename(&title, "midia-raven");
    let available_qualities = QualityPreset::available_from_max_height(max_height);
    let safe_thumbnail = parsed.thumbnail.filter(|t| {
        validate_url_syntax(t)
            .ok()
            .is_some_and(|u| policy.enforce_url(&u).is_ok())
    });

    Ok(MediaMetadata {
        url: url.to_string(),
        sanitized_url: redact_sensitive_query_params(url),
        platform,
        title,
        thumbnail_url: safe_thumbnail,
        duration_seconds: parsed.duration,
        uploader: parsed.uploader,
        is_direct_media: false,
        estimated_bytes,
        has_audio: if formats.is_empty() {
            None
        } else {
            Some(has_any_audio)
        },
        max_height,
        available_qualities,
        formats,
        warnings,
        suggested_filename: format!("{safe_stem}.mp4"),
        extractor_used: "yt-dlp".into(),
    })
}

/// Parses our structured progress line emitted by yt-dlp:
/// `RAVEN_PROG|<downloaded>|<total>|<speed>|<eta>`
pub fn parse_progress_line(task_id: &str, line: &str) -> Option<DownloadProgressEvent> {
    let rest = line.strip_prefix("RAVEN_PROG|")?;
    let parts: Vec<&str> = rest.split('|').collect();
    if parts.len() < 4 {
        return None;
    }

    let downloaded = parts[0].trim().parse::<u64>().unwrap_or(0);
    let total = parts[1].trim().parse::<u64>().ok().filter(|v| *v > 0);
    let speed = parts[2]
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0);
    let eta = parts[3].trim().parse::<u64>().ok();
    let percent = total.map(|t| (downloaded as f64 / t as f64) * 100.0);

    Some(DownloadProgressEvent {
        task_id: task_id.to_string(),
        state: DownloadState::Downloading,
        percent,
        downloaded_bytes: downloaded,
        total_bytes: total,
        speed_bytes_per_sec: speed,
        eta_seconds: eta,
        message: None,
    })
}

pub fn format_selector_for_quality(quality: QualityPreset) -> String {
    match quality.max_height() {
        None => "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best[ext=mp4]/best".into(),
        Some(h) => format!(
            "bestvideo[height<={h}][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<={h}]+bestaudio/best[height<={h}]/best"
        ),
    }
}

#[derive(Debug, Deserialize)]
struct YtDlpPlaylistJson {
    title: Option<String>,
    entries: Option<Vec<YtDlpPlaylistEntry>>,
}

#[derive(Debug, Deserialize)]
struct YtDlpPlaylistEntry {
    id: Option<String>,
    title: Option<String>,
    url: Option<String>,
    webpage_url: Option<String>,
    duration: Option<f64>,
}

/// Inspects a playlist without downloading any item (`--flat-playlist`) and evaluates
/// every item URL against the Raven Content Policy.
pub async fn analyze_playlist_with_ytdlp(
    ytdlp_bin: &Path,
    url: &Url,
    platform: Platform,
    policy: &ContentPolicyEngine,
) -> Result<PlaylistMetadata, RavenError> {
    policy.enforce_url(url)?;

    let mut cmd = hidden_command(ytdlp_bin);
    cmd.arg("--ignore-config")
        .arg("--flat-playlist")
        .arg("--dump-single-json")
        .arg("--no-warnings")
        .arg("--no-exec")
        .arg("--skip-download")
        .arg("--playlist-end")
        .arg("50");

    if let Some(deno_bin) = resolve_deno_binary().await {
        cmd.arg("--js-runtimes")
            .arg(format!("deno:{}", deno_bin.display()));
    }

    let output = cmd
        .arg("--")
        .arg(url.as_str())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| {
            RavenError::Execution(format!("falha ao invocar yt-dlp para playlist: {e}"))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(classify_ytdlp_stderr(&stderr));
    }

    let parsed: YtDlpPlaylistJson = serde_json::from_slice(&output.stdout)
        .map_err(|e| RavenError::Execution(format!("JSON de playlist inesperado: {e}")))?;

    let mut items = Vec::new();
    for (idx, entry) in parsed.entries.unwrap_or_default().into_iter().enumerate() {
        let raw_url = entry.webpage_url.or(entry.url).unwrap_or_default();
        if raw_url.is_empty() {
            continue;
        }
        let blocked = validate_url_syntax(&raw_url)
            .ok()
            .is_some_and(|u| policy.enforce_url(&u).is_err());
        items.push(PlaylistItem {
            id: entry.id.unwrap_or_else(|| format!("item-{}", idx + 1)),
            title: entry
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Item sem título")
                .to_string(),
            url: raw_url,
            duration_seconds: entry.duration,
            blocked_by_policy: blocked,
        });
    }

    Ok(PlaylistMetadata {
        title: parsed
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Playlist")
            .to_string(),
        platform,
        source_url: redact_sensitive_query_params(url),
        items,
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn download_mp4_with_ytdlp<F>(
    ytdlp_bin: &Path,
    task_id: &str,
    url: &Url,
    destination_dir: &Path,
    preferred_filename: Option<&str>,
    quality: QualityPreset,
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

    let stem = preferred_filename
        .map(|f| f.rsplit_once('.').map(|(s, _)| s).unwrap_or(f))
        .map(|s| sanitize_filename(s, "midia-raven"))
        .unwrap_or_else(|| "midia-raven".into());

    let final_path = resolve_unique_path(destination_dir, &stem, "mp4");
    let temp_token = uuid::Uuid::new_v4().simple().to_string();
    let temp_template: PathBuf = destination_dir.join(format!(".raven-{temp_token}.%(ext)s"));
    let format_selector = format_selector_for_quality(quality);

    let mut cmd = hidden_command(ytdlp_bin);
    cmd.arg("--ignore-config")
        .arg("--no-playlist")
        .arg("--no-exec")
        .arg("--newline")
        .arg("--progress")
        .arg("--progress-template")
        .arg("download:RAVEN_PROG|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s")
        .arg("-f")
        .arg(&format_selector)
        .arg("--merge-output-format")
        .arg("mp4");

    if let Some(ffmpeg_bin) = resolve_ffmpeg_binary().await {
        if let Some(ffmpeg_dir) = ffmpeg_bin.parent() {
            if !ffmpeg_dir.as_os_str().is_empty() {
                cmd.arg("--ffmpeg-location").arg(ffmpeg_dir);
            }
        }
    }

    if let Some(deno_bin) = resolve_deno_binary().await {
        cmd.arg("--js-runtimes")
            .arg(format!("deno:{}", deno_bin.display()));
    }

    let mut child = cmd
        .arg("-o")
        .arg(&temp_template)
        .arg("--")
        .arg(url.as_str())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| RavenError::Execution(format!("falha ao iniciar yt-dlp: {e}")))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| RavenError::Execution("stdout do yt-dlp indisponível.".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| RavenError::Execution("stderr do yt-dlp indisponível.".into()))?;

    let stderr_handle = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        let mut buf = String::new();
        while let Ok(Some(line)) = reader.next_line().await {
            if buf.len() < 8192 {
                buf.push_str(&line);
                buf.push('\n');
            }
        }
        buf
    });

    let mut lines = BufReader::new(stdout).lines();

    loop {
        tokio::select! {
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    cleanup_temp_prefix(destination_dir, &format!(".raven-{temp_token}")).await;
                    on_progress(DownloadProgressEvent {
                        task_id: task_id.to_string(),
                        state: DownloadState::Cancelled,
                        percent: None,
                        downloaded_bytes: 0,
                        total_bytes: None,
                        speed_bytes_per_sec: None,
                        eta_seconds: None,
                        message: Some("Processo encerrado e temporários removidos.".into()),
                    });
                    return Err(RavenError::Cancelled);
                }
            }
            next = lines.next_line() => {
                match next {
                    Ok(Some(line)) => {
                        if let Some(ev) = parse_progress_line(task_id, &line) {
                            on_progress(ev);
                        }
                    }
                    Ok(None) => break,
                    Err(_) => break,
                }
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| RavenError::Execution(format!("erro ao aguardar yt-dlp: {e}")))?;
    let stderr_text = stderr_handle.await.unwrap_or_default();

    if !status.success() {
        cleanup_temp_prefix(destination_dir, &format!(".raven-{temp_token}")).await;
        return Err(classify_ytdlp_stderr(&stderr_text));
    }

    let produced = find_produced_temp_file(destination_dir, &format!(".raven-{temp_token}"))
        .await
        .ok_or_else(|| {
            RavenError::Execution(
                "yt-dlp finalizou, mas o arquivo de saída não foi encontrado.".into(),
            )
        })?;

    let target_ext = produced
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4");
    let final_output = if target_ext.eq_ignore_ascii_case("mp4") {
        final_path
    } else {
        resolve_unique_path(destination_dir, &stem, target_ext)
    };

    fs::rename(&produced, &final_output)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao mover arquivo final: {e}")))?;

    let bytes_written = fs::metadata(&final_output)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    on_progress(DownloadProgressEvent {
        task_id: task_id.to_string(),
        state: DownloadState::Completed,
        percent: Some(100.0),
        downloaded_bytes: bytes_written,
        total_bytes: Some(bytes_written),
        speed_bytes_per_sec: None,
        eta_seconds: Some(0),
        message: Some("Mais um tesouro para o ninho.".into()),
    });

    Ok(DownloadResult {
        task_id: task_id.to_string(),
        output_path: final_output.to_string_lossy().into_owned(),
        bytes_written,
        state: DownloadState::Completed,
        warnings: Vec::new(),
    })
}

async fn find_produced_temp_file(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let mut entries = fs::read_dir(dir).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with(prefix) && !name_str.ends_with(".part") {
            return Some(entry.path());
        }
    }
    None
}

async fn cleanup_temp_prefix(dir: &Path, prefix: &str) {
    if let Ok(mut entries) = fs::read_dir(dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            if entry.file_name().to_string_lossy().starts_with(prefix) {
                let _ = fs::remove_file(entry.path()).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_structured_progress_line() {
        let ev = parse_progress_line("t1", "RAVEN_PROG|524288|1048576|131072.5|4").unwrap();
        assert_eq!(ev.task_id, "t1");
        assert_eq!(ev.downloaded_bytes, 524_288);
        assert_eq!(ev.total_bytes, Some(1_048_576));
        assert_eq!(ev.percent, Some(50.0));
        assert_eq!(ev.eta_seconds, Some(4));
    }

    #[test]
    fn classifies_drm_and_auth_errors() {
        assert!(matches!(
            classify_ytdlp_stderr("ERROR: This video is DRM protected"),
            RavenError::DrmProtected
        ));
        assert!(matches!(
            classify_ytdlp_stderr("ERROR: Private video. Sign in if you have access"),
            RavenError::AuthOrPrivateContent(_)
        ));
    }

    #[test]
    fn builds_quality_capped_format_selector_without_upscaling() {
        let sel = format_selector_for_quality(QualityPreset::P720);
        assert!(sel.contains("height<=720"));
    }
}
