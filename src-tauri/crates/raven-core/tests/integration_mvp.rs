use std::process::Command;
use std::time::Duration;

use raven_core::domain::models::{
    DownloadState, EnqueueRequest, ExportFormat, Platform, QualityPreset, RavenError,
};
use raven_core::domain::platform::detect_platform;
use raven_core::domain::policy::ContentPolicyEngine;
use raven_core::domain::validation::{redact_sensitive_query_params, validate_url_syntax};
use raven_core::infra::direct_http::{download_direct_http, probe_direct_media};
use raven_core::infra::engines::{detect_all_engines, resolve_ytdlp_binary};
use raven_core::infra::process::TaskRegistry;
use raven_core::infra::queue::QueueManager;
use raven_core::infra::storage::RavenStorage;
use raven_core::infra::ytdlp::analyze_with_ytdlp;
use tempfile::tempdir;
use url::Url;

#[tokio::test]
async fn task_registry_tracks_and_cancels_active_tasks() {
    let registry = TaskRegistry::default();
    let rx = registry.register("job-1").await;
    assert!(!*rx.borrow());
    assert!(registry.cancel("job-1").await);
    assert!(*rx.borrow());
    registry.remove("job-1").await;
    assert!(!registry.cancel("job-1").await);
}

#[tokio::test]
async fn queue_clamps_concurrency_bounds() {
    let q = QueueManager::default();
    assert_eq!(q.get_concurrency().await, 2);
    assert_eq!(q.set_concurrency(0).await, 1);
    assert_eq!(q.set_concurrency(10).await, 4);
    assert_eq!(q.set_concurrency(2).await, 2);
}

#[tokio::test]
async fn queue_blocks_content_policy_domains_and_never_records_to_history() {
    let dir = tempdir().unwrap();
    let policy = ContentPolicyEngine::default();
    let storage = RavenStorage::open_in_memory().unwrap();
    let q = QueueManager::new(2, policy, Some(storage.clone()), None);

    let err = q
        .enqueue(EnqueueRequest {
            url: "https://sub.blocked.raven.invalid/sample.mp4".into(),
            title: None,
            platform: None,
            destination_dir: dir.path().to_string_lossy().into_owned(),
            preferred_filename: None,
            direct_http: true,
            export_format: ExportFormat::Mp4,
            quality: QualityPreset::Best,
            trim_start_seconds: None,
            trim_end_seconds: None,
        })
        .await
        .unwrap_err();

    assert!(matches!(err, RavenError::ContentBlocked));
    assert!(q.list_jobs().await.is_empty());
    assert!(storage.search_history(None, 20).unwrap().is_empty());
}

#[test]
fn redacts_pinterest_invite_code_from_redirect_url() {
    let url = Url::parse(
        "https://www.pinterest.com/pin/1143632899142540346/sent/?invite_code=secret123&sfo=1",
    )
    .unwrap();
    let clean = redact_sensitive_query_params(&url);
    assert!(clean.contains("invite_code=REDACTED"));
    assert!(clean.contains("sfo=1"));
    assert!(!clean.contains("secret123"));
}

#[test]
fn quality_presets_never_upscale() {
    assert_eq!(
        QualityPreset::available_from_max_height(Some(720)),
        vec![
            QualityPreset::Best,
            QualityPreset::P480,
            QualityPreset::P720
        ]
    );
    assert_eq!(
        QualityPreset::available_from_max_height(Some(360)),
        vec![QualityPreset::Best]
    );
}

#[tokio::test]
#[ignore = "requires outbound network and installed yt-dlp/ffprobe"]
async fn live_engines_detection_finds_installed_binaries() {
    let status = detect_all_engines().await;
    assert!(status.yt_dlp.available, "yt-dlp should be detected");
    assert!(status.ffmpeg.available, "ffmpeg should be detected");
    assert!(status.ffprobe.available, "ffprobe should be detected");
}

#[tokio::test]
#[ignore = "requires outbound network and ffprobe"]
async fn live_cc0_direct_download_and_ffprobe_verification() {
    let policy = ContentPolicyEngine::default();
    let url = validate_url_syntax(
        "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4",
    )
    .unwrap();
    let meta = probe_direct_media(&url, &policy).await.unwrap();
    assert_eq!(meta.platform, Platform::DirectHttp);
    assert!(meta.estimated_bytes.unwrap_or(0) > 100_000);

    let dir = tempdir().unwrap();
    let registry = TaskRegistry::default();
    let cancel_rx = registry.register("live-cc0").await;

    let result = download_direct_http(
        "live-cc0",
        &url,
        dir.path(),
        Some(&meta.suggested_filename),
        &policy,
        cancel_rx,
        |_| {},
    )
    .await
    .unwrap();

    assert_eq!(result.state, DownloadState::Completed);
    assert!(result.bytes_written > 100_000);

    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!name.ends_with(".part"), "leftover partial file: {name}");
    }

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=format_name",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            &result.output_path,
        ])
        .output()
        .expect("ffprobe must execute");
    assert!(probe.status.success(), "ffprobe failed on downloaded file");
    let fmt = String::from_utf8_lossy(&probe.stdout);
    assert!(fmt.contains("mp4"), "unexpected container: {fmt}");
}

#[tokio::test]
#[ignore = "requires outbound network, ffmpeg, and ffprobe"]
async fn live_queue_converts_concurrently_to_mp3_and_gif() {
    let dir = tempdir().unwrap();
    let dest = dir.path().to_string_lossy().into_owned();
    let policy = ContentPolicyEngine::default();
    let storage = RavenStorage::open_in_memory().unwrap();
    let queue = QueueManager::new(2, policy, Some(storage.clone()), None);

    let mp3_job = queue
        .enqueue(EnqueueRequest {
            url: "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4".into(),
            title: Some("flower-audio".into()),
            platform: Some(Platform::DirectHttp),
            destination_dir: dest.clone(),
            preferred_filename: Some("flower-audio.mp3".into()),
            direct_http: true,
            export_format: ExportFormat::Mp3,
            quality: QualityPreset::Best,
            trim_start_seconds: None,
            trim_end_seconds: None,
        })
        .await
        .unwrap();

    let gif_job = queue
        .enqueue(EnqueueRequest {
            url: "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4".into(),
            title: Some("flower-clip".into()),
            platform: Some(Platform::DirectHttp),
            destination_dir: dest,
            preferred_filename: Some("flower-clip.gif".into()),
            direct_http: true,
            export_format: ExportFormat::Gif,
            quality: QualityPreset::P480,
            trim_start_seconds: Some(1.0),
            trim_end_seconds: Some(3.0),
        })
        .await
        .unwrap();

    for _ in 0..90 {
        let jobs = queue.list_jobs().await;
        let done = jobs.iter().all(|j| {
            matches!(
                j.state,
                DownloadState::Completed | DownloadState::Failed | DownloadState::Cancelled
            )
        });
        if done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    let jobs = queue.list_jobs().await;
    let mp3_final = jobs.iter().find(|j| j.id == mp3_job.id).unwrap();
    let gif_final = jobs.iter().find(|j| j.id == gif_job.id).unwrap();

    assert_eq!(mp3_final.state, DownloadState::Completed);
    assert_eq!(gif_final.state, DownloadState::Completed);

    // SQLite history must have persisted both completed downloads
    let history = storage.search_history(Some("flower"), 10).unwrap();
    assert_eq!(history.len(), 2);
}

#[tokio::test]
#[ignore = "requires outbound network"]
async fn live_cancellation_removes_temp_files_cleanly() {
    let policy = ContentPolicyEngine::default();
    let url = validate_url_syntax(
        "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4",
    )
    .unwrap();
    let dir = tempdir().unwrap();
    let registry = TaskRegistry::default();
    let cancel_rx = registry.register("cancel-test").await;
    assert!(registry.cancel("cancel-test").await);

    let err = download_direct_http(
        "cancel-test",
        &url,
        dir.path(),
        Some("should-not-exist.mp4"),
        &policy,
        cancel_rx,
        |_| {},
    )
    .await
    .unwrap_err();

    assert!(matches!(err, RavenError::Cancelled));
    let remaining: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert!(remaining.is_empty());
}

#[tokio::test]
#[ignore = "requires outbound network and yt-dlp"]
async fn live_pinterest_short_link_analysis() {
    let policy = ContentPolicyEngine::default();
    let ytdlp = resolve_ytdlp_binary()
        .await
        .expect("yt-dlp must be installed");
    let url = validate_url_syntax("https://pin.it/xfxYDj93E").unwrap();
    assert_eq!(detect_platform(&url), Platform::Pinterest);

    let meta = analyze_with_ytdlp(&ytdlp, &url, Platform::Pinterest, &policy)
        .await
        .unwrap();
    assert_eq!(meta.platform, Platform::Pinterest);
    assert!(!meta.formats.is_empty());
    assert!(!meta.available_qualities.is_empty());
}
