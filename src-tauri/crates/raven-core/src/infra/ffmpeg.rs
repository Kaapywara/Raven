use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::Deserialize;
use tokio::fs;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;

use crate::domain::models::{
    ConversionPlan, DownloadProgressEvent, DownloadState, ExportFormat, LocalMediaProbe,
    QualityPreset, RavenError,
};
use crate::domain::validation::{resolve_unique_path, sanitize_filename};
use crate::infra::process::hidden_command;

#[derive(Debug, Deserialize)]
struct FfprobeJson {
    format: Option<FfprobeFormat>,
    streams: Option<Vec<FfprobeStream>>,
}

#[derive(Debug, Deserialize)]
struct FfprobeFormat {
    format_name: Option<String>,
    duration: Option<String>,
    size: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

/// Inspects a local media file with FFprobe to verify real codecs, streams, dimensions, and audio.
pub async fn probe_local_media(
    ffprobe_bin: &Path,
    input_path: &Path,
) -> Result<LocalMediaProbe, RavenError> {
    let output = hidden_command(ffprobe_bin)
        .arg("-v")
        .arg("error")
        .arg("-show_entries")
        .arg("format=format_name,duration,size")
        .arg("-show_entries")
        .arg("stream=codec_type,codec_name,width,height")
        .arg("-of")
        .arg("json")
        .arg(input_path)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao invocar ffprobe: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(RavenError::Execution(format!(
            "ffprobe não conseguiu inspecionar o arquivo: {}",
            stderr.trim()
        )));
    }

    let parsed: FfprobeJson = serde_json::from_slice(&output.stdout)
        .map_err(|e| RavenError::Execution(format!("saída JSON inesperada do ffprobe: {e}")))?;

    let mut video_codec = None;
    let mut audio_codec = None;
    let mut width = None;
    let mut height = None;

    if let Some(streams) = parsed.streams {
        for s in streams {
            match s.codec_type.as_deref() {
                Some("video") if video_codec.is_none() => {
                    video_codec = s.codec_name;
                    width = s.width;
                    height = s.height;
                }
                Some("audio") if audio_codec.is_none() => {
                    audio_codec = s.codec_name;
                }
                _ => {}
            }
        }
    }

    let fmt = parsed.format;
    let duration_seconds = fmt
        .as_ref()
        .and_then(|f| f.duration.as_deref())
        .and_then(|d| d.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d >= 0.0);
    let size_bytes = fmt
        .as_ref()
        .and_then(|f| f.size.as_deref())
        .and_then(|s| s.parse::<u64>().ok());

    Ok(LocalMediaProbe {
        format_name: fmt
            .and_then(|f| f.format_name)
            .unwrap_or_else(|| "unknown".into()),
        duration_seconds,
        size_bytes,
        has_video: video_codec.is_some(),
        has_audio: audio_codec.is_some(),
        video_codec,
        audio_codec,
        width,
        height,
    })
}

/// Computes a transparent conversion plan and user-facing warnings before running FFmpeg.
pub fn plan_conversion(
    probe: &LocalMediaProbe,
    target_format: ExportFormat,
    quality: QualityPreset,
    trim_start_seconds: Option<f64>,
    trim_end_seconds: Option<f64>,
) -> Result<ConversionPlan, RavenError> {
    if target_format.is_audio_only() && !probe.has_audio {
        return Err(RavenError::IncompatibleFormat(
            "a mídia de origem não possui faixa de áudio para exportar em MP3 ou WAV.".into(),
        ));
    }
    if target_format == ExportFormat::Gif && !probe.has_video {
        return Err(RavenError::IncompatibleFormat(
            "a mídia de origem não possui faixa de vídeo para exportar em GIF.".into(),
        ));
    }

    let has_trim = trim_start_seconds.is_some() || trim_end_seconds.is_some();
    let needs_scale = quality
        .max_height()
        .zip(probe.height)
        .is_some_and(|(cap, src_h)| src_h > cap);

    let mut warnings = Vec::new();
    let mut will_transcode = needs_scale || has_trim;
    let mut lossy = false;
    let mut strips_audio = false;

    if has_trim {
        warnings
            .push("Corte de trecho aplicado via FFmpeg (recodificação precisa de quadros).".into());
    }

    if !probe.has_audio && target_format.is_video() && target_format != ExportFormat::Gif {
        warnings.push("A mídia de origem não possui faixa de áudio.".into());
    }

    match target_format {
        ExportFormat::Mp4 => {
            let v_ok = matches!(probe.video_codec.as_deref(), Some("h264" | "hevc" | "av1"));
            let a_ok =
                !probe.has_audio || matches!(probe.audio_codec.as_deref(), Some("aac" | "mp3"));
            if !v_ok || !a_ok || needs_scale {
                will_transcode = true;
                lossy = true;
                warnings.push("Haverá recodificação para compatibilidade MP4 (H.264/AAC).".into());
            }
        }
        ExportFormat::Mkv => {
            if needs_scale {
                will_transcode = true;
                lossy = true;
                warnings.push(
                    "Haverá recodificação de vídeo para ajustar a resolução escolhida.".into(),
                );
            }
        }
        ExportFormat::Webm => {
            let v_ok = matches!(probe.video_codec.as_deref(), Some("vp8" | "vp9" | "av1"));
            let a_ok =
                !probe.has_audio || matches!(probe.audio_codec.as_deref(), Some("opus" | "vorbis"));
            if !v_ok || !a_ok || needs_scale {
                will_transcode = true;
                lossy = true;
                warnings.push("Haverá transcodificação para WebM (VP9/Opus), com possível perda de qualidade.".into());
            }
        }
        ExportFormat::Mp3 => {
            will_transcode = true;
            lossy = true;
            warnings.push("Exportação MP3 aplica compressão com perdas no áudio.".into());
        }
        ExportFormat::Wav => {
            will_transcode = true;
            warnings.push("WAV gera arquivo PCM sem compressão (tamanho elevado; não recupera qualidade original).".into());
        }
        ExportFormat::Gif => {
            will_transcode = true;
            lossy = true;
            strips_audio = true;
            warnings.push(
                "GIF remove o áudio, reduz a paleta de cores e limita a duração a 30 segundos."
                    .into(),
            );
        }
    }

    Ok(ConversionPlan {
        target_format,
        quality,
        trim_start_seconds,
        trim_end_seconds,
        will_transcode,
        lossy,
        strips_audio,
        warnings,
    })
}

fn muxer_for_format(format: ExportFormat) -> &'static str {
    match format {
        ExportFormat::Mp4 => "mp4",
        ExportFormat::Mkv => "matroska",
        ExportFormat::Webm => "webm",
        ExportFormat::Mp3 => "mp3",
        ExportFormat::Wav => "wav",
        ExportFormat::Gif => "gif",
    }
}

/// Converts or remuxes a local media file using FFmpeg with restricted `file` protocol,
/// structured progress output, clean cancellation, and FFprobe verification of the output.
#[allow(clippy::too_many_arguments)]
pub async fn convert_local_media<F>(
    ffmpeg_bin: &Path,
    ffprobe_bin: Option<&Path>,
    task_id: &str,
    input_path: &Path,
    destination_dir: &Path,
    stem: &str,
    probe: &LocalMediaProbe,
    plan: &ConversionPlan,
    mut cancel_rx: watch::Receiver<bool>,
    on_progress: F,
) -> Result<PathBuf, RavenError>
where
    F: Fn(DownloadProgressEvent) + Send + Sync,
{
    if *cancel_rx.borrow() {
        return Err(RavenError::Cancelled);
    }

    let safe_stem = sanitize_filename(stem, "midia-raven");
    let target_ext = plan.target_format.extension();
    let final_path = resolve_unique_path(destination_dir, &safe_stem, target_ext);
    let temp_path = destination_dir.join(format!(
        ".raven-conv-{}.part",
        uuid::Uuid::new_v4().simple()
    ));

    let mut cmd = hidden_command(ffmpeg_bin);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-protocol_whitelist")
        .arg("file");

    if let Some(start) = plan.trim_start_seconds {
        cmd.arg("-ss").arg(format!("{start:.3}"));
    }

    cmd.arg("-i").arg(input_path);

    if let Some(end) = plan.trim_end_seconds {
        let dur = match plan.trim_start_seconds {
            Some(s) => (end - s).max(0.1),
            None => end,
        };
        cmd.arg("-t").arg(format!("{dur:.3}"));
    }

    let scale_filter = plan.quality.max_height().and_then(|cap| {
        probe
            .height
            .filter(|src_h| *src_h > cap)
            .map(|_| format!("scale=-2:{cap}:flags=lanczos"))
    });

    match plan.target_format {
        ExportFormat::Mp4 => {
            if !plan.will_transcode {
                cmd.args(["-c", "copy", "-movflags", "+faststart"]);
            } else {
                if let Some(vf) = &scale_filter {
                    cmd.args(["-vf", vf]);
                }
                cmd.args([
                    "-c:v",
                    "libx264",
                    "-preset",
                    "veryfast",
                    "-crf",
                    "22",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "192k",
                    "-movflags",
                    "+faststart",
                ]);
            }
        }
        ExportFormat::Mkv => {
            if !plan.will_transcode {
                cmd.args(["-c", "copy"]);
            } else {
                if let Some(vf) = &scale_filter {
                    cmd.args(["-vf", vf]);
                }
                cmd.args([
                    "-c:v", "libx264", "-preset", "veryfast", "-crf", "21", "-c:a", "copy",
                ]);
            }
        }
        ExportFormat::Webm => {
            if !plan.will_transcode {
                cmd.args(["-c", "copy"]);
            } else {
                if let Some(vf) = &scale_filter {
                    cmd.args(["-vf", vf]);
                }
                cmd.args([
                    "-c:v",
                    "libvpx-vp9",
                    "-crf",
                    "32",
                    "-b:v",
                    "0",
                    "-deadline",
                    "realtime",
                    "-cpu-used",
                    "5",
                    "-c:a",
                    "libopus",
                    "-b:a",
                    "128k",
                ]);
            }
        }
        ExportFormat::Mp3 => {
            cmd.args(["-vn", "-c:a", "libmp3lame", "-q:a", "2"]);
        }
        ExportFormat::Wav => {
            cmd.args(["-vn", "-c:a", "pcm_s16le"]);
        }
        ExportFormat::Gif => {
            let max_h = plan.quality.max_height().unwrap_or(480).min(480);
            let vf = format!(
                "fps=12,scale='min(640,iw)':'min({max_h},ih)':force_original_aspect_ratio=decrease:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
            );
            cmd.args(["-t", "30", "-an", "-vf", &vf]);
        }
    }

    cmd.arg("-progress")
        .arg("pipe:1")
        .arg("-nostats")
        .arg("-f")
        .arg(muxer_for_format(plan.target_format))
        .arg(&temp_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| RavenError::Execution(format!("falha ao iniciar ffmpeg: {e}")))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| RavenError::Execution("stdout do ffmpeg indisponível.".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| RavenError::Execution("stderr do ffmpeg indisponível.".into()))?;

    let stderr_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        let mut buf = String::new();
        while let Ok(Some(line)) = reader.next_line().await {
            if buf.len() < 4096 {
                buf.push_str(&line);
                buf.push('\n');
            }
        }
        buf
    });

    let mut lines = BufReader::new(stdout).lines();
    let total_us = probe.duration_seconds.map(|d| (d * 1_000_000.0).max(1.0));

    loop {
        tokio::select! {
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    let _ = fs::remove_file(&temp_path).await;
                    on_progress(DownloadProgressEvent {
                        task_id: task_id.to_string(),
                        state: DownloadState::Cancelled,
                        percent: None,
                        downloaded_bytes: 0,
                        total_bytes: None,
                        speed_bytes_per_sec: None,
                        eta_seconds: None,
                        message: Some("Conversão cancelada e temporário removido.".into()),
                    });
                    return Err(RavenError::Cancelled);
                }
            }
            next = lines.next_line() => {
                match next {
                    Ok(Some(line)) => {
                        if let Some(raw_us) = line.strip_prefix("out_time_us=") {
                            if let (Ok(cur_us), Some(dur_us)) = (raw_us.trim().parse::<f64>(), total_us) {
                                let pct = ((cur_us / dur_us) * 100.0).clamp(0.0, 99.0);
                                on_progress(DownloadProgressEvent {
                                    task_id: task_id.to_string(),
                                    state: DownloadState::Converting,
                                    percent: Some(pct),
                                    downloaded_bytes: 0,
                                    total_bytes: None,
                                    speed_bytes_per_sec: None,
                                    eta_seconds: None,
                                    message: Some(format!("Convertendo para {}...", target_ext.to_uppercase())),
                                });
                            }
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
        .map_err(|e| RavenError::Execution(format!("erro ao aguardar ffmpeg: {e}")))?;
    let stderr_text = stderr_task.await.unwrap_or_default();

    if !status.success() {
        let _ = fs::remove_file(&temp_path).await;
        return Err(RavenError::Execution(format!(
            "falha na conversão FFmpeg: {}",
            stderr_text.trim()
        )));
    }

    if let Some(probe_bin) = ffprobe_bin {
        if let Err(err) = probe_local_media(probe_bin, &temp_path).await {
            let _ = fs::remove_file(&temp_path).await;
            return Err(RavenError::Execution(format!(
                "arquivo convertido falhou na validação FFprobe: {err}"
            )));
        }
    }

    fs::rename(&temp_path, &final_path)
        .await
        .map_err(|e| RavenError::Execution(format!("falha ao salvar arquivo convertido: {e}")))?;

    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_video_probe(has_audio: bool, height: u32) -> LocalMediaProbe {
        LocalMediaProbe {
            format_name: "mov,mp4".into(),
            duration_seconds: Some(10.0),
            size_bytes: Some(1_000_000),
            video_codec: Some("h264".into()),
            audio_codec: if has_audio { Some("aac".into()) } else { None },
            width: Some(1920),
            height: Some(height),
            has_video: true,
            has_audio,
        }
    }

    #[test]
    fn remuxes_compatible_mp4_without_transcoding() {
        let probe = sample_video_probe(true, 1080);
        let plan =
            plan_conversion(&probe, ExportFormat::Mp4, QualityPreset::Best, None, None).unwrap();
        assert!(!plan.will_transcode);
        assert!(!plan.lossy);
    }

    #[test]
    fn rejects_audio_export_when_source_has_no_audio() {
        let probe = sample_video_probe(false, 720);
        assert!(matches!(
            plan_conversion(&probe, ExportFormat::Mp3, QualityPreset::Best, None, None),
            Err(RavenError::IncompatibleFormat(_))
        ));
    }

    #[test]
    fn warns_on_gif_trim_and_downscale() {
        let probe = sample_video_probe(true, 1080);
        let gif_plan = plan_conversion(
            &probe,
            ExportFormat::Gif,
            QualityPreset::P480,
            Some(1.0),
            Some(4.0),
        )
        .unwrap();
        assert!(gif_plan.strips_audio);
        assert!(gif_plan.will_transcode);
        assert_eq!(gif_plan.trim_start_seconds, Some(1.0));
        assert_eq!(gif_plan.trim_end_seconds, Some(4.0));
        assert!(!gif_plan.warnings.is_empty());

        let mp4_downscale =
            plan_conversion(&probe, ExportFormat::Mp4, QualityPreset::P720, None, None).unwrap();
        assert!(mp4_downscale.will_transcode);
    }
}
