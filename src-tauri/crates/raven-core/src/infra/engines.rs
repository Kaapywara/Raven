use std::path::PathBuf;

use crate::domain::models::{EngineBinaryInfo, EngineStatus};
use crate::infra::process::hidden_command;

fn candidate_binary_paths(base_name: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let exe_name = if cfg!(windows) {
        format!("{base_name}.exe")
    } else {
        base_name.to_string()
    };

    if let Some(data_dir) = dirs::data_local_dir() {
        candidates.push(data_dir.join("Raven").join("binaries").join(&exe_name));
    }

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(dir) = current_exe.parent() {
            candidates.push(dir.join(&exe_name));
            candidates.push(dir.join("binaries").join(&exe_name));
        }
    }

    candidates.push(PathBuf::from(exe_name));
    candidates
}

async fn probe_binary(base_name: &str, version_arg: &str) -> EngineBinaryInfo {
    for candidate in candidate_binary_paths(base_name) {
        let output = hidden_command(&candidate)
            .arg(version_arg)
            .kill_on_drop(true)
            .output()
            .await;

        if let Ok(out) = output {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let first_line = stdout.lines().next().unwrap_or("").trim().to_string();
                return EngineBinaryInfo {
                    available: true,
                    path: Some(candidate.to_string_lossy().into_owned()),
                    version: if first_line.is_empty() {
                        None
                    } else {
                        Some(first_line)
                    },
                };
            }
        }
    }

    EngineBinaryInfo {
        available: false,
        path: None,
        version: None,
    }
}

pub async fn detect_all_engines() -> EngineStatus {
    let (yt_dlp, ffmpeg, ffprobe, deno, gallery_dl) = tokio::join!(
        probe_binary("yt-dlp", "--version"),
        probe_binary("ffmpeg", "-version"),
        probe_binary("ffprobe", "-version"),
        probe_binary("deno", "--version"),
        probe_binary("gallery-dl", "--version")
    );

    EngineStatus {
        yt_dlp,
        ffmpeg,
        ffprobe,
        deno,
        gallery_dl,
    }
}

pub async fn resolve_ytdlp_binary() -> Option<PathBuf> {
    probe_binary("yt-dlp", "--version")
        .await
        .path
        .map(PathBuf::from)
}

pub async fn resolve_ffmpeg_binary() -> Option<PathBuf> {
    probe_binary("ffmpeg", "-version")
        .await
        .path
        .map(PathBuf::from)
}

pub async fn resolve_ffprobe_binary() -> Option<PathBuf> {
    probe_binary("ffprobe", "-version")
        .await
        .path
        .map(PathBuf::from)
}

pub async fn resolve_deno_binary() -> Option<PathBuf> {
    probe_binary("deno", "--version")
        .await
        .path
        .map(PathBuf::from)
}

pub async fn resolve_gallery_dl_binary() -> Option<PathBuf> {
    probe_binary("gallery-dl", "--version")
        .await
        .path
        .map(PathBuf::from)
}
