use std::path::Path;

use url::Url;

use crate::domain::models::{
    MediaFormatSummary, MediaMetadata, Platform, QualityPreset, RavenError,
};
use crate::domain::policy::ContentPolicyEngine;
use crate::domain::validation::{
    redact_sensitive_query_params, sanitize_filename, validate_url_syntax,
};
use crate::infra::process::hidden_command;

/// Optional fallback metadata extractor using `gallery-dl` strictly for public
/// single-item Pinterest/gallery posts when `yt-dlp` cannot extract them.
/// Enforces Raven Content Policy on both input and discovered URLs.
pub async fn probe_single_item_with_gallery_dl(
    gallery_dl_bin: &Path,
    url: &Url,
    platform: Platform,
    policy: &ContentPolicyEngine,
) -> Result<MediaMetadata, RavenError> {
    policy.enforce_url(url)?;
    let output = hidden_command(gallery_dl_bin)
        .arg("--ignore-config")
        .arg("--no-input")
        .arg("--range")
        .arg("1")
        .arg("--get-urls")
        .arg("--")
        .arg(url.as_str())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao invocar gallery-dl: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let lower = stderr.to_ascii_lowercase();
        if lower.contains("auth") || lower.contains("login") || lower.contains("403") {
            return Err(RavenError::AuthOrPrivateContent(
                "gallery-dl indicou necessidade de autenticação ou restrição na origem.".into(),
            ));
        }
        return Err(RavenError::ContentUnavailable(
            "gallery-dl não encontrou mídia pública acessível neste link.".into(),
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let first_url_line = stdout
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("http://") || line.starts_with("https://"))
        .ok_or_else(|| {
            RavenError::ContentUnavailable(
                "nenhuma URL de mídia direta foi retornada pelo fallback gallery-dl.".into(),
            )
        })?;

    let direct_url = validate_url_syntax(first_url_line)?;
    policy.enforce_url(&direct_url)?;
    let ext = direct_url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, e)| sanitize_filename(e, "mp4").to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 6)
        .unwrap_or_else(|| "mp4".into());

    let stem = sanitize_filename(
        direct_url
            .path_segments()
            .and_then(|mut s| s.next_back())
            .and_then(|n| n.rsplit_once('.').map(|(s, _)| s))
            .unwrap_or("midia-raven"),
        "midia-raven",
    );

    Ok(MediaMetadata {
        url: direct_url.to_string(),
        sanitized_url: redact_sensitive_query_params(&direct_url),
        platform,
        title: stem.clone(),
        thumbnail_url: None,
        duration_seconds: None,
        uploader: url.host_str().map(str::to_string),
        is_direct_media: true,
        estimated_bytes: None,
        has_audio: None,
        max_height: None,
        available_qualities: vec![QualityPreset::Best],
        formats: vec![MediaFormatSummary {
            format_id: "gallery-dl-fallback".into(),
            ext: ext.clone(),
            resolution: None,
            height: None,
            fps: None,
            vcodec: None,
            acodec: None,
            filesize_bytes: None,
            has_audio: false,
        }],
        warnings: vec!["Mídia localizada via motor auxiliar gallery-dl.".into()],
        suggested_filename: format!("{stem}.{ext}"),
        extractor_used: "gallery-dl".into(),
    })
}
