use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::redirect::Policy;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::fs;
use tokio::time::timeout;

use crate::domain::models::{
    EngineInstallProgress, EngineInstallSummary, EngineUpdateResult, RavenError,
};
use crate::infra::engines::detect_all_engines;
use crate::infra::process::hidden_command;

const USER_AGENT: &str = "Raven/1.2.0";
const YTDLP_RELEASE_API: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
const FFMPEG_RELEASE_API: &str = "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest";
const DENO_RELEASE_API: &str = "https://api.github.com/repos/denoland/deno/releases/latest";
const SMOKE_TEST_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

fn expected_ytdlp_asset_name() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else {
        "yt-dlp"
    }
}

fn expected_ffmpeg_zip_asset_name() -> Result<&'static str, RavenError> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Ok("ffmpeg-master-latest-win64-gpl.zip")
    } else if cfg!(all(windows, target_arch = "aarch64")) {
        Ok("ffmpeg-master-latest-winarm64-gpl.zip")
    } else {
        Err(RavenError::Execution(
            "instalação automática de FFmpeg via ZIP está disponível para Windows x64/ARM64; em Linux/macOS instale via gerenciador de pacotes do sistema."
                .into(),
        ))
    }
}

fn expected_deno_zip_asset_name() -> Result<&'static str, RavenError> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Ok("deno-x86_64-pc-windows-msvc.zip")
    } else if cfg!(all(windows, target_arch = "aarch64")) {
        Ok("deno-aarch64-pc-windows-msvc.zip")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Ok("deno-x86_64-unknown-linux-gnu.zip")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Ok("deno-aarch64-apple-darwin.zip")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Ok("deno-x86_64-apple-darwin.zip")
    } else {
        Err(RavenError::Execution(
            "arquitetura não suportada para instalação automática do Deno.".into(),
        ))
    }
}

fn is_valid_sha256(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Parses SHA-256 manifests in GNU coreutils / GitHub release formats:
/// - `<64-hex>  <filename>` (including optional `*` binary flag or `./` prefix)
/// - Single-entry `.sha256sum` files containing only `<64-hex>` when `allow_bare_hash` is true
pub fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        if !is_valid_sha256(hash) {
            continue;
        }
        if let Some(raw_file) = parts.next() {
            let clean_file = raw_file.trim_start_matches('*').trim_start_matches("./");
            let basename = clean_file.rsplit(['/', '\\']).next().unwrap_or(clean_file);
            if clean_file == asset_name || basename == asset_name {
                return Some(hash.to_ascii_lowercase());
            }
        }
    }
    None
}

/// Parses a single-file `.sha256sum` payload (either `<64-hex>  <file>` or bare `<64-hex>`).
pub fn parse_single_sha256(sums_text: &str, asset_name: &str) -> Option<String> {
    if let Some(matched) = parse_sha256_for_asset(sums_text, asset_name) {
        return Some(matched);
    }
    let first_token = sums_text.split_whitespace().next()?;
    if is_valid_sha256(first_token) {
        return Some(first_token.to_ascii_lowercase());
    }
    None
}

fn parse_github_asset_digest(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let hex = raw.strip_prefix("sha256:").unwrap_or(raw);
    if is_valid_sha256(hex) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn build_http_client(timeout_secs: u64) -> Result<reqwest::Client, RavenError> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(Policy::limited(5))
        .build()
        .map_err(|e| RavenError::Execution(format!("cliente HTTP falhou: {e}")))
}

async fn fetch_release_metadata(
    client: &reqwest::Client,
    api_url: &str,
    label: &str,
) -> Result<GitHubRelease, RavenError> {
    let resp = client
        .get(api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| RavenError::Network(format!("falha ao consultar release de {label}: {e}")))?;

    if !resp.status().is_success() {
        return Err(RavenError::Network(format!(
            "API do GitHub para {label} retornou HTTP {}.",
            resp.status().as_u16()
        )));
    }

    let body = resp.text().await.map_err(|e| {
        RavenError::Network(format!("falha ao ler JSON da release de {label}: {e}"))
    })?;

    serde_json::from_str::<GitHubRelease>(&body).map_err(|e| {
        RavenError::Execution(format!(
            "resposta JSON inesperada da release de {label}: {e}"
        ))
    })
}

async fn download_bytes_with_progress<F>(
    client: &reqwest::Client,
    url: &str,
    engine: &str,
    on_progress: &F,
) -> Result<(Vec<u8>, String), RavenError>
where
    F: Fn(EngineInstallProgress) + Send + Sync,
{
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| RavenError::Network(format!("falha ao baixar {engine}: {e}")))?;
    if !resp.status().is_success() {
        return Err(RavenError::Network(format!(
            "download de {engine} retornou HTTP {}.",
            resp.status().as_u16()
        )));
    }

    let total = resp.content_length();
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::with_capacity(total.unwrap_or(0).min(64 * 1024 * 1024) as usize);
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_bucket: u64 = 0;

    on_progress(EngineInstallProgress {
        engine: engine.into(),
        stage: "downloading".into(),
        percent: Some(0.0),
        message: format!("Baixando {engine}…"),
    });

    while let Some(chunk) = stream.next().await {
        let bytes = chunk
            .map_err(|e| RavenError::Network(format!("falha ao receber dados de {engine}: {e}")))?;
        hasher.update(&bytes);
        buf.extend_from_slice(&bytes);
        downloaded += bytes.len() as u64;

        if let Some(tot) = total.filter(|t| *t > 0) {
            let pct = ((downloaded as f64 / tot as f64) * 100.0).min(100.0);
            let bucket = (pct as u64) / 4;
            if bucket > last_bucket || downloaded >= tot {
                last_bucket = bucket;
                on_progress(EngineInstallProgress {
                    engine: engine.into(),
                    stage: "downloading".into(),
                    percent: Some(pct),
                    message: format!("Baixando {engine} ({:.0}%)…", pct),
                });
            }
        }
    }

    let digest = hasher.finalize();
    let sha256: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    Ok((buf, sha256))
}

async fn smoke_test_binary(
    binary_path: &Path,
    version_arg: &str,
    label: &str,
) -> Result<String, RavenError> {
    let mut cmd = hidden_command(binary_path);
    cmd.arg(version_arg).kill_on_drop(true);

    let output = timeout(SMOKE_TEST_TIMEOUT, cmd.output())
        .await
        .map_err(|_| {
            RavenError::Execution(format!(
                "tempo limite excedido ao validar {label} em staging."
            ))
        })?
        .map_err(|e| RavenError::Execution(format!("binário {label} não executou: {e}")))?;

    if !output.status.success() {
        return Err(RavenError::Execution(format!(
            "validação {version_arg} de {label} falhou."
        )));
    }

    let first_line = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(first_line)
}

#[cfg(unix)]
fn mark_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
}

#[cfg(not(unix))]
fn mark_executable(_path: &Path) {}

async fn swap_staged_binary(
    staging_path: &Path,
    final_path: &Path,
    backup_path: &Path,
    label: &str,
) -> Result<bool, RavenError> {
    let mut rollback_available = false;
    if final_path.exists() {
        let _ = fs::copy(final_path, backup_path).await;
        rollback_available = backup_path.exists();
    }

    fs::rename(staging_path, final_path).await.map_err(|e| {
        let _ = std::fs::remove_file(staging_path);
        RavenError::Execution(format!("falha ao ativar {label}: {e}"))
    })?;

    Ok(rollback_available)
}

/// Safely extracts ONLY exact target filenames (case-insensitive on Windows) from a ZIP archive
/// into memory. Completely ignores archive directory structure to prevent Zip Slip.
pub fn extract_named_files_from_zip(
    zip_bytes: &[u8],
    wanted_filenames: &[&str],
) -> Result<HashMap<String, Vec<u8>>, RavenError> {
    let cursor = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| RavenError::Execution(format!("arquivo ZIP inválido: {e}")))?;

    let mut extracted = HashMap::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| RavenError::Execution(format!("falha ao ler entrada ZIP: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if name.contains("..") {
            continue;
        }
        let basename = name.rsplit(['/', '\\']).next().unwrap_or(&name);
        if let Some(&wanted) = wanted_filenames
            .iter()
            .find(|&&w| basename.eq_ignore_ascii_case(w))
        {
            let mut content = Vec::with_capacity(entry.size().min(256 * 1024 * 1024) as usize);
            entry
                .read_to_end(&mut content)
                .map_err(|e| RavenError::Execution(format!("falha ao extrair {wanted}: {e}")))?;
            extracted.insert(wanted.to_string(), content);
        }
    }

    Ok(extracted)
}

/// Resolves the latest pinned `yt-dlp` GitHub release once (eliminating latest-URL race conditions),
/// verifies SHA-256 against that release's `SHA2-256SUMS`, smoke-tests in staging, and swaps atomically.
pub async fn install_ytdlp_with_progress<F>(
    target_dir: &Path,
    on_progress: F,
) -> Result<EngineUpdateResult, RavenError>
where
    F: Fn(EngineInstallProgress) + Send + Sync,
{
    fs::create_dir_all(target_dir)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao criar pasta de binários: {e}")))?;

    let asset_name = expected_ytdlp_asset_name();
    let client = build_http_client(180)?;

    on_progress(EngineInstallProgress {
        engine: "yt-dlp".into(),
        stage: "resolving".into(),
        percent: None,
        message: "Consultando release oficial do yt-dlp…".into(),
    });

    let release = fetch_release_metadata(&client, YTDLP_RELEASE_API, "yt-dlp").await?;
    let bin_asset = release
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .ok_or_else(|| {
            RavenError::Execution(format!(
                "binário '{asset_name}' não encontrado na release {} do yt-dlp.",
                release.tag_name
            ))
        })?;
    let sums_asset = release
        .assets
        .iter()
        .find(|a| a.name == "SHA2-256SUMS")
        .ok_or_else(|| {
            RavenError::Execution("manifesto SHA2-256SUMS ausente na release do yt-dlp.".into())
        })?;

    let sums_resp = client
        .get(&sums_asset.browser_download_url)
        .send()
        .await
        .map_err(|e| RavenError::Network(format!("falha ao baixar SHA2-256SUMS oficial: {e}")))?;
    if !sums_resp.status().is_success() {
        return Err(RavenError::Network(format!(
            "SHA2-256SUMS retornou HTTP {}.",
            sums_resp.status().as_u16()
        )));
    }
    let sums_text = sums_resp
        .text()
        .await
        .map_err(|e| RavenError::Network(format!("falha ao ler SHA2-256SUMS: {e}")))?;

    let expected_hash = parse_sha256_for_asset(&sums_text, asset_name)
        .or_else(|| parse_github_asset_digest(bin_asset.digest.as_deref()))
        .ok_or_else(|| {
            RavenError::Execution(format!(
                "checksum SHA-256 não encontrado para '{asset_name}' na release {}.",
                release.tag_name
            ))
        })?;

    let (bin_bytes, actual_hash) = download_bytes_with_progress(
        &client,
        &bin_asset.browser_download_url,
        "yt-dlp",
        &on_progress,
    )
    .await?;

    on_progress(EngineInstallProgress {
        engine: "yt-dlp".into(),
        stage: "verifying".into(),
        percent: Some(100.0),
        message: "Verificando SHA-256 do yt-dlp…".into(),
    });

    if actual_hash != expected_hash {
        return Err(RavenError::Execution(
            "verificação SHA-256 falhou para yt-dlp: binário rejeitado por segurança.".into(),
        ));
    }

    let final_name = if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    let final_path = target_dir.join(final_name);
    let staging_path = if cfg!(windows) {
        target_dir.join("yt-dlp.staging.exe")
    } else {
        target_dir.join(format!(".{final_name}.staging"))
    };
    let backup_path = target_dir.join(format!("{final_name}.bak"));

    fs::write(&staging_path, &bin_bytes)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao gravar staging do yt-dlp: {e}")))?;
    mark_executable(&staging_path);

    on_progress(EngineInstallProgress {
        engine: "yt-dlp".into(),
        stage: "testing".into(),
        percent: Some(100.0),
        message: "Validando yt-dlp em staging…".into(),
    });

    let version = match smoke_test_binary(&staging_path, "--version", "yt-dlp").await {
        Ok(v) => v,
        Err(err) => {
            let _ = fs::remove_file(&staging_path).await;
            return Err(err);
        }
    };

    let rollback_available =
        swap_staged_binary(&staging_path, &final_path, &backup_path, "yt-dlp").await?;

    on_progress(EngineInstallProgress {
        engine: "yt-dlp".into(),
        stage: "completed".into(),
        percent: Some(100.0),
        message: format!("yt-dlp {version} instalado e verificado."),
    });

    Ok(EngineUpdateResult {
        engine: "yt-dlp".into(),
        version,
        sha256: actual_hash,
        installed_path: final_path.to_string_lossy().into_owned(),
        rollback_available,
    })
}

/// Backwards-compatible wrapper for verified `yt-dlp` install/update without progress callback.
pub async fn update_ytdlp_verified(target_dir: &Path) -> Result<EngineUpdateResult, RavenError> {
    install_ytdlp_with_progress(target_dir, |_| {}).await
}

/// Downloads and verifies the official BtbN FFmpeg + FFprobe GPL static ZIP build for Windows,
/// extracts both `ffmpeg.exe` and `ffprobe.exe` from the exact same archive, validates both
/// in staging with timeout, and activates them atomically.
pub async fn install_ffmpeg_with_progress<F>(
    target_dir: &Path,
    on_progress: F,
) -> Result<EngineUpdateResult, RavenError>
where
    F: Fn(EngineInstallProgress) + Send + Sync,
{
    let zip_asset_name = expected_ffmpeg_zip_asset_name()?;
    fs::create_dir_all(target_dir)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao criar pasta de binários: {e}")))?;

    let client = build_http_client(420)?;

    on_progress(EngineInstallProgress {
        engine: "ffmpeg".into(),
        stage: "resolving".into(),
        percent: None,
        message: "Consultando build oficial do FFmpeg + FFprobe…".into(),
    });

    let release = fetch_release_metadata(&client, FFMPEG_RELEASE_API, "FFmpeg").await?;
    let zip_asset = release
        .assets
        .iter()
        .find(|a| a.name == zip_asset_name)
        .ok_or_else(|| {
            RavenError::Execution(format!(
                "pacote '{zip_asset_name}' não encontrado na release oficial do FFmpeg."
            ))
        })?;

    let expected_hash =
        if let Some(sums_asset) = release.assets.iter().find(|a| a.name == "checksums.sha256") {
            let resp = client
                .get(&sums_asset.browser_download_url)
                .send()
                .await
                .map_err(|e| {
                    RavenError::Network(format!("falha ao baixar checksums.sha256 do FFmpeg: {e}"))
                })?;
            if !resp.status().is_success() {
                return Err(RavenError::Network(format!(
                    "checksums.sha256 do FFmpeg retornou HTTP {}.",
                    resp.status().as_u16()
                )));
            }
            let sums_text = resp.text().await.map_err(|e| {
                RavenError::Network(format!("falha ao ler checksums do FFmpeg: {e}"))
            })?;
            parse_sha256_for_asset(&sums_text, zip_asset_name)
        } else {
            None
        }
        .or_else(|| parse_github_asset_digest(zip_asset.digest.as_deref()))
        .ok_or_else(|| {
            RavenError::Execution(format!(
                "checksum SHA-256 não encontrado para '{zip_asset_name}'."
            ))
        })?;

    let (zip_bytes, actual_hash) = download_bytes_with_progress(
        &client,
        &zip_asset.browser_download_url,
        "ffmpeg",
        &on_progress,
    )
    .await?;

    on_progress(EngineInstallProgress {
        engine: "ffmpeg".into(),
        stage: "verifying".into(),
        percent: Some(100.0),
        message: "Verificando SHA-256 do pacote FFmpeg…".into(),
    });

    if actual_hash != expected_hash {
        return Err(RavenError::Execution(
            "verificação SHA-256 falhou para FFmpeg: pacote rejeitado por segurança.".into(),
        ));
    }

    on_progress(EngineInstallProgress {
        engine: "ffmpeg".into(),
        stage: "extracting".into(),
        percent: Some(100.0),
        message: "Extraindo ffmpeg.exe e ffprobe.exe…".into(),
    });

    let extracted = tokio::task::spawn_blocking(move || {
        extract_named_files_from_zip(&zip_bytes, &["ffmpeg.exe", "ffprobe.exe"])
    })
    .await
    .map_err(|e| RavenError::Execution(format!("falha ao extrair ZIP do FFmpeg: {e}")))??;

    let ffmpeg_bytes = extracted.get("ffmpeg.exe").ok_or_else(|| {
        RavenError::Execution("ffmpeg.exe não encontrado dentro do pacote ZIP.".into())
    })?;
    let ffprobe_bytes = extracted.get("ffprobe.exe").ok_or_else(|| {
        RavenError::Execution("ffprobe.exe não encontrado dentro do pacote ZIP.".into())
    })?;

    let ffmpeg_staging = target_dir.join("ffmpeg.staging.exe");
    let ffprobe_staging = target_dir.join("ffprobe.staging.exe");
    let ffmpeg_final = target_dir.join("ffmpeg.exe");
    let ffprobe_final = target_dir.join("ffprobe.exe");
    let ffmpeg_bak = target_dir.join("ffmpeg.exe.bak");
    let ffprobe_bak = target_dir.join("ffprobe.exe.bak");

    fs::write(&ffmpeg_staging, ffmpeg_bytes)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao gravar staging do ffmpeg: {e}")))?;
    if let Err(e) = fs::write(&ffprobe_staging, ffprobe_bytes).await {
        let _ = fs::remove_file(&ffmpeg_staging).await;
        return Err(RavenError::Execution(format!(
            "falha ao gravar staging do ffprobe: {e}"
        )));
    }

    on_progress(EngineInstallProgress {
        engine: "ffmpeg".into(),
        stage: "testing".into(),
        percent: Some(100.0),
        message: "Validando FFmpeg e FFprobe em staging…".into(),
    });

    let ffmpeg_version = match smoke_test_binary(&ffmpeg_staging, "-version", "ffmpeg").await {
        Ok(v) => v,
        Err(err) => {
            let _ = fs::remove_file(&ffmpeg_staging).await;
            let _ = fs::remove_file(&ffprobe_staging).await;
            return Err(err);
        }
    };
    if let Err(err) = smoke_test_binary(&ffprobe_staging, "-version", "ffprobe").await {
        let _ = fs::remove_file(&ffmpeg_staging).await;
        let _ = fs::remove_file(&ffprobe_staging).await;
        return Err(err);
    }

    let rollback_ff =
        swap_staged_binary(&ffmpeg_staging, &ffmpeg_final, &ffmpeg_bak, "ffmpeg").await?;
    let _ = swap_staged_binary(&ffprobe_staging, &ffprobe_final, &ffprobe_bak, "ffprobe").await?;

    on_progress(EngineInstallProgress {
        engine: "ffmpeg".into(),
        stage: "completed".into(),
        percent: Some(100.0),
        message: "FFmpeg e FFprobe instalados e verificados.".into(),
    });

    Ok(EngineUpdateResult {
        engine: "ffmpeg".into(),
        version: ffmpeg_version,
        sha256: actual_hash,
        installed_path: ffmpeg_final.to_string_lossy().into_owned(),
        rollback_available: rollback_ff,
    })
}

/// Downloads and verifies the official Deno JS runtime (required by modern yt-dlp for full
/// YouTube challenge extraction), extracts `deno(.exe)`, smoke-tests `--version`, and swaps atomically.
pub async fn install_deno_with_progress<F>(
    target_dir: &Path,
    on_progress: F,
) -> Result<EngineUpdateResult, RavenError>
where
    F: Fn(EngineInstallProgress) + Send + Sync,
{
    let zip_asset_name = expected_deno_zip_asset_name()?;
    fs::create_dir_all(target_dir)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao criar pasta de binários: {e}")))?;

    let client = build_http_client(240)?;

    on_progress(EngineInstallProgress {
        engine: "deno".into(),
        stage: "resolving".into(),
        percent: None,
        message: "Consultando release oficial do Deno (runtime JS)…".into(),
    });

    let release = fetch_release_metadata(&client, DENO_RELEASE_API, "Deno").await?;
    let zip_asset = release
        .assets
        .iter()
        .find(|a| a.name == zip_asset_name)
        .ok_or_else(|| {
            RavenError::Execution(format!(
                "pacote '{zip_asset_name}' não encontrado na release {} do Deno.",
                release.tag_name
            ))
        })?;

    let sum_asset_name = format!("{zip_asset_name}.sha256sum");
    let expected_hash = if let Some(sum_asset) =
        release.assets.iter().find(|a| a.name == sum_asset_name)
    {
        let resp = client
            .get(&sum_asset.browser_download_url)
            .send()
            .await
            .map_err(|e| RavenError::Network(format!("falha ao baixar sha256sum do Deno: {e}")))?;
        if !resp.status().is_success() {
            return Err(RavenError::Network(format!(
                "sha256sum do Deno retornou HTTP {}.",
                resp.status().as_u16()
            )));
        }
        let sums_text = resp
            .text()
            .await
            .map_err(|e| RavenError::Network(format!("falha ao ler sha256sum do Deno: {e}")))?;
        parse_single_sha256(&sums_text, zip_asset_name)
    } else {
        None
    }
    .or_else(|| parse_github_asset_digest(zip_asset.digest.as_deref()))
    .ok_or_else(|| {
        RavenError::Execution(format!(
            "checksum SHA-256 não encontrado para '{zip_asset_name}'."
        ))
    })?;

    let (zip_bytes, actual_hash) = download_bytes_with_progress(
        &client,
        &zip_asset.browser_download_url,
        "deno",
        &on_progress,
    )
    .await?;

    on_progress(EngineInstallProgress {
        engine: "deno".into(),
        stage: "verifying".into(),
        percent: Some(100.0),
        message: "Verificando SHA-256 do Deno…".into(),
    });

    if actual_hash != expected_hash {
        return Err(RavenError::Execution(
            "verificação SHA-256 falhou para Deno: pacote rejeitado por segurança.".into(),
        ));
    }

    on_progress(EngineInstallProgress {
        engine: "deno".into(),
        stage: "extracting".into(),
        percent: Some(100.0),
        message: "Extraindo Deno…".into(),
    });

    let bin_name = if cfg!(windows) { "deno.exe" } else { "deno" };
    let extracted =
        tokio::task::spawn_blocking(move || extract_named_files_from_zip(&zip_bytes, &[bin_name]))
            .await
            .map_err(|e| RavenError::Execution(format!("falha ao extrair ZIP do Deno: {e}")))??;

    let deno_bytes = extracted.get(bin_name).ok_or_else(|| {
        RavenError::Execution(format!("{bin_name} não encontrado dentro do pacote ZIP."))
    })?;

    let final_path = target_dir.join(bin_name);
    let staging_path = if cfg!(windows) {
        target_dir.join("deno.staging.exe")
    } else {
        target_dir.join(".deno.staging")
    };
    let backup_path = target_dir.join(format!("{bin_name}.bak"));

    fs::write(&staging_path, deno_bytes)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao gravar staging do Deno: {e}")))?;
    mark_executable(&staging_path);

    on_progress(EngineInstallProgress {
        engine: "deno".into(),
        stage: "testing".into(),
        percent: Some(100.0),
        message: "Validando Deno em staging…".into(),
    });

    let version = match smoke_test_binary(&staging_path, "--version", "deno").await {
        Ok(v) => v,
        Err(err) => {
            let _ = fs::remove_file(&staging_path).await;
            return Err(err);
        }
    };

    let rollback_available =
        swap_staged_binary(&staging_path, &final_path, &backup_path, "deno").await?;

    on_progress(EngineInstallProgress {
        engine: "deno".into(),
        stage: "completed".into(),
        percent: Some(100.0),
        message: format!("Deno ({version}) instalado e verificado."),
    });

    Ok(EngineUpdateResult {
        engine: "deno".into(),
        version,
        sha256: actual_hash,
        installed_path: final_path.to_string_lossy().into_owned(),
        rollback_available,
    })
}

/// Installs whichever core engines (`yt-dlp`, `FFmpeg`/`FFprobe`, and `Deno`) are currently missing.
pub async fn install_missing_engines<F>(
    target_dir: &Path,
    on_progress: F,
) -> Result<EngineInstallSummary, RavenError>
where
    F: Fn(EngineInstallProgress) + Send + Sync,
{
    let status = detect_all_engines().await;
    let mut installed = Vec::new();
    let mut skipped = Vec::new();
    let mut errors = Vec::new();

    if status.yt_dlp.available {
        skipped.push("yt-dlp".into());
    } else {
        match install_ytdlp_with_progress(target_dir, &on_progress).await {
            Ok(res) => installed.push(res),
            Err(err) => {
                on_progress(EngineInstallProgress {
                    engine: "yt-dlp".into(),
                    stage: "failed".into(),
                    percent: None,
                    message: err.to_string(),
                });
                errors.push(format!("yt-dlp: {err}"));
            }
        }
    }

    if status.ffmpeg.available && status.ffprobe.available {
        skipped.push("ffmpeg".into());
    } else {
        match install_ffmpeg_with_progress(target_dir, &on_progress).await {
            Ok(res) => installed.push(res),
            Err(err) => {
                on_progress(EngineInstallProgress {
                    engine: "ffmpeg".into(),
                    stage: "failed".into(),
                    percent: None,
                    message: err.to_string(),
                });
                errors.push(format!("ffmpeg: {err}"));
            }
        }
    }

    if status.deno.available {
        skipped.push("deno".into());
    } else {
        match install_deno_with_progress(target_dir, &on_progress).await {
            Ok(res) => installed.push(res),
            Err(err) => {
                on_progress(EngineInstallProgress {
                    engine: "deno".into(),
                    stage: "failed".into(),
                    percent: None,
                    message: err.to_string(),
                });
                errors.push(format!("deno: {err}"));
            }
        }
    }

    Ok(EngineInstallSummary {
        installed,
        skipped,
        errors,
    })
}

/// Restores the previously backed-up `yt-dlp` binary if available.
pub async fn rollback_ytdlp(target_dir: &Path) -> Result<String, RavenError> {
    let final_name = if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    let final_path: PathBuf = target_dir.join(final_name);
    let backup_path: PathBuf = target_dir.join(format!("{final_name}.bak"));

    if !backup_path.exists() {
        return Err(RavenError::Execution(
            "nenhuma versão anterior de backup disponível para rollback.".into(),
        ));
    }

    fs::copy(&backup_path, &final_path)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao restaurar backup do yt-dlp: {e}")))?;

    smoke_test_binary(&final_path, "--version", "yt-dlp").await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn parses_official_sha256_manifest_variants() {
        let sample = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  yt-dlp\n\
                      bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *./yt-dlp.exe\n\
                      cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc  dir/ffmpeg-master-latest-win64-gpl.zip\n";
        assert_eq!(
            parse_sha256_for_asset(sample, "yt-dlp.exe").as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert_eq!(
            parse_sha256_for_asset(sample, "ffmpeg-master-latest-win64-gpl.zip").as_deref(),
            Some("cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc")
        );
        assert!(parse_sha256_for_asset(sample, "missing").is_none());
    }

    #[test]
    fn parses_single_entry_sha256sum_files() {
        let bare = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd\n";
        assert_eq!(
            parse_single_sha256(bare, "deno-x86_64-pc-windows-msvc.zip").as_deref(),
            Some("dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd")
        );
    }

    #[test]
    fn computes_exact_sha256_digest() {
        assert_eq!(
            compute_sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn extracts_only_expected_binaries_and_ignores_zip_slip() {
        let mut raw = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut raw));
            let opts = SimpleFileOptions::default();
            writer.start_file("../evil/ffmpeg.exe", opts).unwrap();
            writer.write_all(b"BAD").unwrap();
            writer
                .start_file("ffmpeg-master/bin/ffmpeg.exe", opts)
                .unwrap();
            writer.write_all(b"GOOD_FFMPEG").unwrap();
            writer
                .start_file("ffmpeg-master/bin/ffprobe.exe", opts)
                .unwrap();
            writer.write_all(b"GOOD_FFPROBE").unwrap();
            writer.start_file("ffmpeg-master/README.txt", opts).unwrap();
            writer.write_all(b"IGNORED").unwrap();
            writer.finish().unwrap();
        }

        let map = extract_named_files_from_zip(&raw, &["ffmpeg.exe", "ffprobe.exe"]).unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(map.get("ffmpeg.exe").unwrap(), b"GOOD_FFMPEG");
        assert_eq!(map.get("ffprobe.exe").unwrap(), b"GOOD_FFPROBE");
    }
}
