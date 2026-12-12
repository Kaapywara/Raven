use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::redirect::Policy;
use sha2::{Digest, Sha256};
use tokio::fs;

use crate::domain::models::{EngineUpdateResult, RavenError};
use crate::infra::process::hidden_command;

const YTDLP_CHECKSUMS_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";

fn expected_ytdlp_asset_name() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else {
        "yt-dlp"
    }
}

pub fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?;
        if file == asset_name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads the latest official `yt-dlp` binary from GitHub releases, verifies its
/// SHA-256 against official `SHA2-256SUMS`, runs a `--version` smoke check in staging,
/// swaps atomically, and preserves a `.bak` backup for 1-click rollback.
pub async fn update_ytdlp_verified(target_dir: &Path) -> Result<EngineUpdateResult, RavenError> {
    fs::create_dir_all(target_dir)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao criar pasta de binários: {e}")))?;

    let asset = expected_ytdlp_asset_name();
    let binary_url = format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{asset}");

    let client = reqwest::Client::builder()
        .user_agent("Raven/1.0.0")
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(180))
        .redirect(Policy::limited(5))
        .build()
        .map_err(|e| RavenError::Execution(format!("cliente HTTP falhou: {e}")))?;

    let sums_resp =
        client.get(YTDLP_CHECKSUMS_URL).send().await.map_err(|e| {
            RavenError::Network(format!("falha ao baixar SHA2-256SUMS oficial: {e}"))
        })?;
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

    let expected_hash = parse_sha256_for_asset(&sums_text, asset).ok_or_else(|| {
        RavenError::Execution(format!(
            "checksum SHA-256 não encontrado para '{asset}' no manifesto oficial."
        ))
    })?;

    let bin_resp = client
        .get(&binary_url)
        .send()
        .await
        .map_err(|e| RavenError::Network(format!("falha ao baixar binário yt-dlp: {e}")))?;
    if !bin_resp.status().is_success() {
        return Err(RavenError::Network(format!(
            "download do yt-dlp retornou HTTP {}.",
            bin_resp.status().as_u16()
        )));
    }
    let bin_bytes = bin_resp
        .bytes()
        .await
        .map_err(|e| RavenError::Network(format!("falha ao ler binário yt-dlp: {e}")))?;

    let actual_hash = compute_sha256_hex(&bin_bytes);
    if actual_hash != expected_hash {
        return Err(RavenError::Execution(
            "verificação SHA-256 falhou: binário rejeitado por segurança.".into(),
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
        .map_err(|e| RavenError::Execution(format!("falha ao gravar staging: {e}")))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staging_path, std::fs::Permissions::from_mode(0o755));
    }

    // Smoke test staged binary before swapping
    let check = hidden_command(&staging_path)
        .arg("--version")
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| {
            let _ = std::fs::remove_file(&staging_path);
            RavenError::Execution(format!("binário yt-dlp baixado não executou: {e}"))
        })?;
    if !check.status.success() {
        let _ = fs::remove_file(&staging_path).await;
        return Err(RavenError::Execution(
            "verificação --version do novo yt-dlp falhou.".into(),
        ));
    }
    let version = String::from_utf8_lossy(&check.stdout).trim().to_string();

    let mut rollback_available = false;
    if final_path.exists() {
        let _ = fs::copy(&final_path, &backup_path).await;
        rollback_available = backup_path.exists();
    }

    fs::rename(&staging_path, &final_path).await.map_err(|e| {
        let _ = std::fs::remove_file(&staging_path);
        RavenError::Execution(format!("falha ao substituir yt-dlp: {e}"))
    })?;

    Ok(EngineUpdateResult {
        engine: "yt-dlp".into(),
        version,
        sha256: actual_hash,
        installed_path: final_path.to_string_lossy().into_owned(),
        rollback_available,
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

    let out = hidden_command(&final_path)
        .arg("--version")
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao validar yt-dlp restaurado: {e}")))?;

    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_official_sha256_manifest() {
        let sample = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  yt-dlp\n\
                      bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb  yt-dlp.exe\n";
        assert_eq!(
            parse_sha256_for_asset(sample, "yt-dlp.exe").as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert!(parse_sha256_for_asset(sample, "missing").is_none());
    }

    #[test]
    fn computes_exact_sha256_digest() {
        assert_eq!(
            compute_sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
