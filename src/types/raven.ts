export type Platform =
  | "pinterest"
  | "youtube"
  | "instagram"
  | "tiktok"
  | "reddit"
  | "x"
  | "direct_http"
  | "generic";

export type DownloadState =
  | "queued"
  | "analyzing"
  | "downloading"
  | "converting"
  | "completed"
  | "failed"
  | "cancelled";

export type ExportFormat = "mp4" | "mkv" | "webm" | "mp3" | "wav" | "gif";

export type QualityPreset = "best" | "p480" | "p720" | "p1080" | "p2160";

export interface EngineBinaryInfo {
  available: boolean;
  path: string | null;
  version: string | null;
}

export interface EngineStatus {
  ytDlp: EngineBinaryInfo;
  ffmpeg: EngineBinaryInfo;
  ffprobe: EngineBinaryInfo;
  deno: EngineBinaryInfo;
  galleryDl: EngineBinaryInfo;
}

export interface PolicyStatus {
  policyVersion: string;
  seq: number;
  rulesCount: number;
  issuedAt: string;
  expiresAt: string;
  lastCheckedAt: string | null;
  signatureVerified: boolean;
  refreshIntervalHours: number;
}

export interface HistoryRecord {
  id: string;
  sanitizedUrl: string;
  platform: Platform;
  title: string;
  exportFormat: ExportFormat;
  quality: QualityPreset;
  state: DownloadState;
  outputPath: string | null;
  bytesWritten: number;
  createdAt: string;
}

export interface MediaFormatSummary {
  formatId: string;
  ext: string;
  resolution: string | null;
  height: number | null;
  fps: number | null;
  vcodec: string | null;
  acodec: string | null;
  filesizeBytes: number | null;
  hasAudio: boolean;
}

export interface MediaMetadata {
  url: string;
  sanitizedUrl: string;
  platform: Platform;
  title: string;
  thumbnailUrl: string | null;
  durationSeconds: number | null;
  uploader: string | null;
  isDirectMedia: boolean;
  estimatedBytes: number | null;
  hasAudio: boolean | null;
  maxHeight: number | null;
  availableQualities: QualityPreset[];
  formats: MediaFormatSummary[];
  warnings: string[];
  suggestedFilename: string;
  extractorUsed: string;
}

export interface PlaylistItem {
  id: string;
  title: string;
  url: string;
  durationSeconds: number | null;
  blockedByPolicy: boolean;
}

export interface PlaylistMetadata {
  title: string;
  platform: Platform;
  sourceUrl: string;
  items: PlaylistItem[];
}

export interface EngineUpdateResult {
  engine: string;
  version: string;
  sha256: string;
  installedPath: string;
  rollbackAvailable: boolean;
}

export interface EngineInstallProgress {
  engine: string;
  stage: string;
  percent: number | null;
  message: string;
}

export interface EngineInstallSummary {
  installed: EngineUpdateResult[];
  skipped: string[];
  errors: string[];
}

export interface EnqueueRequest {
  url: string;
  title: string | null;
  platform: Platform | null;
  destinationDir: string;
  preferredFilename: string | null;
  directHttp: boolean;
  exportFormat: ExportFormat;
  quality: QualityPreset;
  trimStartSeconds?: number | null;
  trimEndSeconds?: number | null;
}

export interface QueueJobSnapshot {
  id: string;
  url: string;
  sanitizedUrl: string;
  title: string;
  platform: Platform;
  exportFormat: ExportFormat;
  quality: QualityPreset;
  destinationDir: string;
  state: DownloadState;
  percent: number | null;
  downloadedBytes: number;
  totalBytes: number | null;
  speedBytesPerSec: number | null;
  etaSeconds: number | null;
  outputPath: string | null;
  message: string | null;
  error: string | null;
  warnings: string[];
  retries: number;
}
