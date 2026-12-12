use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Pinterest,
    Youtube,
    Instagram,
    Tiktok,
    Reddit,
    X,
    DirectHttp,
    Generic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadState {
    Queued,
    Analyzing,
    Downloading,
    Converting,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Mp4,
    Mkv,
    Webm,
    Mp3,
    Wav,
    Gif,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
            Self::Gif => "gif",
        }
    }

    pub fn is_audio_only(self) -> bool {
        matches!(self, Self::Mp3 | Self::Wav)
    }

    pub fn is_video(self) -> bool {
        matches!(self, Self::Mp4 | Self::Mkv | Self::Webm | Self::Gif)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QualityPreset {
    #[default]
    Best,
    P480,
    P720,
    P1080,
    P2160,
}

impl QualityPreset {
    pub fn max_height(self) -> Option<u32> {
        match self {
            Self::Best => None,
            Self::P480 => Some(480),
            Self::P720 => Some(720),
            Self::P1080 => Some(1080),
            Self::P2160 => Some(2160),
        }
    }

    /// Returns only the presets genuinely offered by the source (no upscaling).
    pub fn available_from_max_height(max_height: Option<u32>) -> Vec<Self> {
        let mut presets = vec![Self::Best];
        if let Some(h) = max_height {
            if h >= 480 {
                presets.push(Self::P480);
            }
            if h >= 720 {
                presets.push(Self::P720);
            }
            if h >= 1080 {
                presets.push(Self::P1080);
            }
            if h >= 2160 {
                presets.push(Self::P2160);
            }
        }
        presets
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineBinaryInfo {
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub yt_dlp: EngineBinaryInfo,
    pub ffmpeg: EngineBinaryInfo,
    pub ffprobe: EngineBinaryInfo,
    pub deno: EngineBinaryInfo,
    pub gallery_dl: EngineBinaryInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFormatSummary {
    pub format_id: String,
    pub ext: String,
    pub resolution: Option<String>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub filesize_bytes: Option<u64>,
    pub has_audio: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaMetadata {
    pub url: String,
    pub sanitized_url: String,
    pub platform: Platform,
    pub title: String,
    pub thumbnail_url: Option<String>,
    pub duration_seconds: Option<f64>,
    pub uploader: Option<String>,
    pub is_direct_media: bool,
    pub estimated_bytes: Option<u64>,
    pub has_audio: Option<bool>,
    pub max_height: Option<u32>,
    pub available_qualities: Vec<QualityPreset>,
    pub formats: Vec<MediaFormatSummary>,
    pub warnings: Vec<String>,
    pub suggested_filename: String,
    pub extractor_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalMediaProbe {
    pub format_name: String,
    pub duration_seconds: Option<f64>,
    pub size_bytes: Option<u64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub has_video: bool,
    pub has_audio: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversionPlan {
    pub target_format: ExportFormat,
    pub quality: QualityPreset,
    pub trim_start_seconds: Option<f64>,
    pub trim_end_seconds: Option<f64>,
    pub will_transcode: bool,
    pub lossy: bool,
    pub strips_audio: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub task_id: String,
    pub url: String,
    pub destination_dir: String,
    pub preferred_filename: Option<String>,
    pub direct_http: bool,
    #[serde(default)]
    pub export_format: ExportFormat,
    #[serde(default)]
    pub quality: QualityPreset,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueRequest {
    pub url: String,
    pub title: Option<String>,
    pub platform: Option<Platform>,
    pub destination_dir: String,
    pub preferred_filename: Option<String>,
    pub direct_http: bool,
    #[serde(default)]
    pub export_format: ExportFormat,
    #[serde(default)]
    pub quality: QualityPreset,
    #[serde(default)]
    pub trim_start_seconds: Option<f64>,
    #[serde(default)]
    pub trim_end_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueJobSnapshot {
    pub id: String,
    pub url: String,
    pub sanitized_url: String,
    pub title: String,
    pub platform: Platform,
    pub export_format: ExportFormat,
    pub quality: QualityPreset,
    pub destination_dir: String,
    pub state: DownloadState,
    pub percent: Option<f64>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bytes_per_sec: Option<f64>,
    pub eta_seconds: Option<u64>,
    pub output_path: Option<String>,
    pub message: Option<String>,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    pub retries: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    pub task_id: String,
    pub state: DownloadState,
    pub percent: Option<f64>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bytes_per_sec: Option<f64>,
    pub eta_seconds: Option<u64>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
    pub task_id: String,
    pub output_path: String,
    pub bytes_written: u64,
    pub state: DownloadState,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    pub id: String,
    pub sanitized_url: String,
    pub platform: Platform,
    pub title: String,
    pub export_format: ExportFormat,
    pub quality: QualityPreset,
    pub state: DownloadState,
    pub output_path: Option<String>,
    pub bytes_written: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub duration_seconds: Option<f64>,
    pub blocked_by_policy: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistMetadata {
    pub title: String,
    pub platform: Platform,
    pub source_url: String,
    pub items: Vec<PlaylistItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyStatus {
    pub policy_version: String,
    pub seq: u64,
    pub rules_count: usize,
    pub issued_at: String,
    pub expires_at: String,
    pub last_checked_at: Option<String>,
    pub signature_verified: bool,
    pub refresh_interval_hours: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineUpdateResult {
    pub engine: String,
    pub version: String,
    pub sha256: String,
    pub installed_path: String,
    pub rollback_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInstallProgress {
    pub engine: String,
    pub stage: String,
    pub percent: Option<f64>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInstallSummary {
    pub installed: Vec<EngineUpdateResult>,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Error)]
pub enum RavenError {
    #[error("Nem eu como isso. URL inválida: {0}")]
    InvalidUrl(String),

    #[error("Nem eu como isso. Destino de rede bloqueado por segurança: {0}")]
    BlockedNetworkTarget(String),

    #[error("CONTENT_POLICY_BLOCKED: Download bloqueado pela política de conteúdo do Raven.")]
    ContentBlocked,

    #[error("Política de conteúdo indisponível ou desatualizada: {0}")]
    PolicyUnavailable(String),

    #[error("Espaço livre insuficiente em disco: {0}")]
    InsufficientDiskSpace(String),

    #[error("Diretório de destino inválido: {0}")]
    InvalidDestination(String),

    #[error("Motor externo ausente: {0}")]
    MissingEngine(String),

    #[error("Autenticação necessária ou conteúdo privado/restrito: {0}")]
    AuthOrPrivateContent(String),

    #[error("Conteúdo protegido por DRM não é suportado.")]
    DrmProtected,

    #[error("Formato incompatível: {0}")]
    IncompatibleFormat(String),

    #[error("Conteúdo indisponível ou removido: {0}")]
    ContentUnavailable(String),

    #[error("Minhas asas não alcançam esse lugar. Falha de rede: {0}")]
    Network(String),

    #[error("Download cancelado pelo usuário.")]
    Cancelled,

    #[error("Erro interno de execução: {0}")]
    Execution(String),
}

impl Serialize for RavenError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}
