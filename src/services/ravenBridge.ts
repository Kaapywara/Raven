import type {
  EngineInstallProgress,
  EngineInstallSummary,
  EngineStatus,
  EngineUpdateResult,
  EnqueueRequest,
  ExportFormat,
  HistoryRecord,
  MediaMetadata,
  PlaylistMetadata,
  PolicyStatus,
  QualityPreset,
  QueueJobSnapshot,
} from "../types/raven";

export class ContentBlockedError extends Error {
  constructor() {
    super("Download bloqueado pela política de conteúdo do Raven.");
    this.name = "ContentBlockedError";
  }
}

export function isContentBlockedError(err: unknown): boolean {
  if (err instanceof ContentBlockedError) return true;
  const msg = err instanceof Error ? err.message : String(err);
  return msg.includes("CONTENT_POLICY_BLOCKED");
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const PREVIEW_BLOCKED_DOMAINS = [
  "portalzacarias.com.br",
  "portaldozacarias.com.br",
  "blocked.raven.invalid",
];

function hostMatchesBlocked(hostname: string): boolean {
  const h = hostname.trim().replace(/\.$/, "").toLowerCase();
  return PREVIEW_BLOCKED_DOMAINS.some(
    (d) => h === d || (h.length > d.length + 1 && h.endsWith(`.${d}`))
  );
}

export async function detectEngines(): Promise<EngineStatus> {
  if (!isTauriRuntime()) {
    return {
      ytDlp: { available: previewInstalledEngines.has("yt-dlp"), path: null, version: previewInstalledEngines.has("yt-dlp") ? "2026.12.06 (prévia)" : null },
      ffmpeg: { available: previewInstalledEngines.has("ffmpeg"), path: null, version: previewInstalledEngines.has("ffmpeg") ? "ffmpeg 8.1 (prévia)" : null },
      ffprobe: { available: previewInstalledEngines.has("ffmpeg"), path: null, version: previewInstalledEngines.has("ffmpeg") ? "ffprobe 8.1 (prévia)" : null },
      deno: { available: previewInstalledEngines.has("deno"), path: null, version: previewInstalledEngines.has("deno") ? "deno 2.9.9 (prévia)" : null },
      galleryDl: { available: false, path: null, version: null },
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<EngineStatus>("detect_engines");
}

export async function getPolicyStatus(): Promise<PolicyStatus> {
  if (!isTauriRuntime()) {
    return {
      policyVersion: "0.3.0-baseline",
      seq: 1,
      rulesCount: 3,
      issuedAt: "2026-01-01T00:00:00Z",
      expiresAt: "2028-12-31T23:59:59Z",
      lastCheckedAt: new Date().toISOString(),
      signatureVerified: true,
      refreshIntervalHours: 24,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<PolicyStatus>("get_policy_status");
}

export async function getDefaultDownloadDir(): Promise<string> {
  if (!isTauriRuntime()) {
    return "~/Downloads";
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<string>("default_download_dir");
}

export async function pickDestinationFolder(
  defaultPath?: string
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return defaultPath ?? "~/Downloads";
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({
    directory: true,
    multiple: false,
    defaultPath,
    title: "Escolher pasta de destino — Raven",
  });
  return typeof selected === "string" ? selected : null;
}

function validatePreviewUrl(raw: string): URL {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.startsWith("-")) {
    throw new Error("Nem eu como isso. Informe um endereço http:// ou https://.");
  }
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    throw new Error("Nem eu como isso. Formato de URL não reconhecido.");
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    throw new Error(
      `Nem eu como isso. Esquema '${parsed.protocol}' não permitido; use apenas http:// ou https://.`
    );
  }
  if (hostMatchesBlocked(parsed.hostname)) {
    throw new ContentBlockedError();
  }
  const host = parsed.hostname.toLowerCase();
  if (
    host === "localhost" ||
    host === "127.0.0.1" ||
    host === "::1" ||
    host.startsWith("10.") ||
    host.startsWith("192.168.") ||
    host.startsWith("169.254.")
  ) {
    throw new Error(
      `Nem eu como isso. Destino de rede local ('${host}') bloqueado por segurança.`
    );
  }
  return parsed;
}

export async function analyzePlaylist(url: string): Promise<PlaylistMetadata> {
  if (!isTauriRuntime()) {
    const parsed = validatePreviewUrl(url);
    return {
      title: "Coleção de amostras (Prévia de Playlist)",
      platform: "generic",
      sourceUrl: `${parsed.origin}${parsed.pathname}`,
      items: [
        {
          id: "pl-1",
          title: "Clip 01 — Flor ao vento (CC0)",
          url: "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4",
          durationSeconds: 5,
          blockedByPolicy: false,
        },
        {
          id: "pl-2",
          title: "Clip 02 — Flor em câmera lenta (CC0)",
          url: "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4?clip=2",
          durationSeconds: 5,
          blockedByPolicy: false,
        },
        {
          id: "pl-3",
          title: "Item sintético bloqueado pela política",
          url: "https://blocked.raven.invalid/item3.mp4",
          durationSeconds: 12,
          blockedByPolicy: true,
        },
      ],
    };
  }
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    return await invoke<PlaylistMetadata>("analyze_playlist", { url });
  } catch (err) {
    if (isContentBlockedError(err)) throw new ContentBlockedError();
    throw err;
  }
}

export async function revealInFolder(path: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  await invoke<void>("reveal_in_folder", { path });
}

const previewInstalledEngines = new Set<string>();
const previewEngineProgressListeners = new Set<(ev: EngineInstallProgress) => void>();

function emitPreviewEngineProgress(ev: EngineInstallProgress) {
  previewEngineProgressListeners.forEach((cb) => cb(ev));
}

export async function subscribeEngineInstallProgress(
  onProgress: (ev: EngineInstallProgress) => void
): Promise<() => void> {
  if (!isTauriRuntime()) {
    previewEngineProgressListeners.add(onProgress);
    return () => {
      previewEngineProgressListeners.delete(onProgress);
    };
  }
  const { listen } = await import("@tauri-apps/api/event");
  return listen<EngineInstallProgress>("raven://engine-install-progress", (event) => {
    onProgress(event.payload);
  });
}

export async function updateYtDlp(): Promise<EngineUpdateResult> {
  if (!isTauriRuntime()) {
    emitPreviewEngineProgress({
      engine: "yt-dlp",
      stage: "completed",
      percent: 100,
      message: "yt-dlp 2026.12.06 (prévia) verificado.",
    });
    previewInstalledEngines.add("yt-dlp");
    return {
      engine: "yt-dlp",
      version: "2026.12.06 (prévia)",
      sha256: "verified-sha256-preview",
      installedPath: "~/Raven/binaries/yt-dlp",
      rollbackAvailable: true,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<EngineUpdateResult>("update_ytdlp");
}

export async function installFfmpeg(): Promise<EngineUpdateResult> {
  if (!isTauriRuntime()) {
    emitPreviewEngineProgress({
      engine: "ffmpeg",
      stage: "completed",
      percent: 100,
      message: "FFmpeg e FFprobe (prévia) verificados.",
    });
    previewInstalledEngines.add("ffmpeg");
    return {
      engine: "ffmpeg",
      version: "ffmpeg 8.1 (prévia)",
      sha256: "verified-sha256-preview",
      installedPath: "~/Raven/binaries/ffmpeg",
      rollbackAvailable: false,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<EngineUpdateResult>("install_ffmpeg");
}

export async function installDeno(): Promise<EngineUpdateResult> {
  if (!isTauriRuntime()) {
    emitPreviewEngineProgress({
      engine: "deno",
      stage: "completed",
      percent: 100,
      message: "Deno 2.9.9 (prévia) verificado.",
    });
    previewInstalledEngines.add("deno");
    return {
      engine: "deno",
      version: "deno 2.9.9 (prévia)",
      sha256: "verified-sha256-preview",
      installedPath: "~/Raven/binaries/deno",
      rollbackAvailable: false,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<EngineUpdateResult>("install_deno");
}

export async function installMissingEngines(): Promise<EngineInstallSummary> {
  if (!isTauriRuntime()) {
    const installed: EngineUpdateResult[] = [];
    const skipped: string[] = [];
    if (previewInstalledEngines.has("yt-dlp")) {
      skipped.push("yt-dlp");
    } else {
      installed.push(await updateYtDlp());
    }
    if (previewInstalledEngines.has("ffmpeg")) {
      skipped.push("ffmpeg");
    } else {
      installed.push(await installFfmpeg());
    }
    if (previewInstalledEngines.has("deno")) {
      skipped.push("deno");
    } else {
      installed.push(await installDeno());
    }
    return { installed, skipped, errors: [] };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<EngineInstallSummary>("install_missing_engines");
}

export async function rollbackYtDlp(): Promise<string> {
  if (!isTauriRuntime()) {
    return "2026.11.20 (prévia)";
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<string>("rollback_ytdlp");
}

export async function analyzeUrl(url: string): Promise<MediaMetadata> {
  if (!isTauriRuntime()) {
    const parsed = validatePreviewUrl(url);
    const isPinterest =
      parsed.hostname === "pin.it" || parsed.hostname.endsWith("pinterest.com");
    const isDirect = /\.(mp4|webm|mkv|mp3|wav|gif)$/i.test(parsed.pathname);
    return {
      url: parsed.toString(),
      sanitizedUrl: `${parsed.origin}${parsed.pathname}`,
      platform: isPinterest ? "pinterest" : isDirect ? "direct_http" : "generic",
      title: isPinterest
        ? "Prévia de Pin (modo navegador — requer app desktop + yt-dlp)"
        : "flower (amostra MP4 de prévia)",
      thumbnailUrl: null,
      durationSeconds: isDirect ? 5 : 14,
      uploader: parsed.hostname,
      isDirectMedia: isDirect,
      estimatedBytes: isDirect ? 1_128_375 : 2_450_000,
      hasAudio: true,
      maxHeight: isDirect ? 540 : 1080,
      availableQualities: isDirect
        ? ["best", "p480"]
        : ["best", "p480", "p720", "p1080"],
      formats: [
        {
          formatId: isDirect ? "direct" : "best-mp4",
          ext: "mp4",
          resolution: isDirect ? "960x540" : "1920x1080",
          height: isDirect ? 540 : 1080,
          fps: 30,
          vcodec: "h264",
          acodec: "aac",
          filesizeBytes: isDirect ? 1_128_375 : 2_450_000,
          hasAudio: true,
        },
      ],
      warnings: [
        "Executando em prévia web; execute no app desktop Tauri para extração e conversão FFmpeg reais.",
      ],
      suggestedFilename: isPinterest ? "pinterest-pin.mp4" : "flower.mp4",
      extractorUsed: isDirect ? "reqwest-direct" : "yt-dlp",
    };
  }

  try {
    const { invoke } = await import("@tauri-apps/api/core");
    return await invoke<MediaMetadata>("analyze_url", { url });
  } catch (err) {
    if (isContentBlockedError(err)) {
      throw new ContentBlockedError();
    }
    throw err;
  }
}

export function computeConversionNotices(
  metadata: MediaMetadata,
  format: ExportFormat,
  quality: QualityPreset
): { blocked: boolean; warnings: string[] } {
  const warnings: string[] = [];
  const audioOnly = format === "mp3" || format === "wav";
  const blocked = audioOnly && metadata.hasAudio === false;

  if (blocked) {
    warnings.push("A mídia de origem não possui áudio para exportar em MP3 ou WAV.");
    return { blocked: true, warnings };
  }

  if (metadata.hasAudio === false && format !== "gif") {
    warnings.push("A mídia de origem não possui faixa de áudio.");
  }

  if (format === "mp3") {
    warnings.push("Transcodificação para MP3: aplica compressão com perdas no áudio.");
  } else if (format === "wav") {
    warnings.push(
      "Transcodificação para WAV (PCM): arquivo grande; não recupera qualidade original."
    );
  } else if (format === "gif") {
    warnings.push(
      "Transcodificação para GIF: remove o áudio, reduz a paleta de cores e limita a 30s."
    );
  } else if (format === "webm") {
    warnings.push(
      "Pode exigir transcodificação para WebM (VP9/Opus), com possível perda de qualidade."
    );
  } else if (quality !== "best") {
    warnings.push(
      `Resolução limitada até ${quality.replace("p", "")}p (sem ampliação artificial); pode recodificar via FFmpeg.`
    );
  }

  return { blocked: false, warnings };
}

/* --- Web-preview queue & history simulator (outside Tauri desktop) --- */
let previewConcurrency = 2;
let previewHistoryEnabled = true;
const previewHistory: HistoryRecord[] = [];
const previewJobs = new Map<string, QueueJobSnapshot>();
const previewCancelFlags = new Set<string>();
const previewListeners = new Set<(snap: QueueJobSnapshot) => void>();

function emitPreview(snap: QueueJobSnapshot) {
  previewJobs.set(snap.id, snap);
  if (snap.state === "completed" && snap.outputPath && previewHistoryEnabled) {
    if (!previewHistory.some((h) => h.id === snap.id)) {
      previewHistory.unshift({
        id: snap.id,
        sanitizedUrl: snap.sanitizedUrl,
        platform: snap.platform,
        title: snap.title,
        exportFormat: snap.exportFormat,
        quality: snap.quality,
        state: snap.state,
        outputPath: snap.outputPath,
        bytesWritten: snap.downloadedBytes,
        createdAt: new Date().toISOString(),
      });
    }
  }
  previewListeners.forEach((cb) => cb(snap));
}

function runPreviewJob(job: QueueJobSnapshot) {
  const needsConvert = job.exportFormat !== "mp4" || job.quality !== "best";
  const total = 1_128_375;

  const steps: Array<() => void> = [
    () =>
      emitPreview({
        ...job,
        state: "downloading",
        percent: 35,
        downloadedBytes: Math.round(total * 0.35),
        totalBytes: total,
        speedBytesPerSec: 1_850_000,
        etaSeconds: 2,
        message: "Buscando sua migalha...",
      }),
    () =>
      emitPreview({
        ...job,
        state: "downloading",
        percent: 85,
        downloadedBytes: Math.round(total * 0.85),
        totalBytes: total,
        speedBytesPerSec: 2_100_000,
        etaSeconds: 1,
        message: "Buscando sua migalha...",
      }),
  ];

  if (needsConvert) {
    steps.push(() =>
      emitPreview({
        ...job,
        state: "converting",
        percent: 65,
        downloadedBytes: total,
        totalBytes: total,
        speedBytesPerSec: null,
        etaSeconds: 1,
        message: `Convertendo para ${job.exportFormat.toUpperCase()}...`,
      })
    );
  }

  steps.push(() => {
    const stem = (job.title || "midia-raven").replace(/\.[^.]+$/, "");
    emitPreview({
      ...job,
      state: "completed",
      percent: 100,
      downloadedBytes: total,
      totalBytes: total,
      speedBytesPerSec: null,
      etaSeconds: 0,
      outputPath: `${job.destinationDir}/${stem}.${job.exportFormat}`,
      message: "Mais um tesouro para o ninho.",
    });
  });

  steps.forEach((step, idx) => {
    window.setTimeout(() => {
      if (previewCancelFlags.has(job.id)) return;
      step();
    }, (idx + 1) * 140);
  });
}

export async function subscribeQueueUpdates(
  onUpdate: (snap: QueueJobSnapshot) => void
): Promise<() => void> {
  if (!isTauriRuntime()) {
    previewListeners.add(onUpdate);
    return () => {
      previewListeners.delete(onUpdate);
    };
  }
  const { listen } = await import("@tauri-apps/api/event");
  return listen<QueueJobSnapshot>("raven://queue-updated", (event) => {
    onUpdate(event.payload);
  });
}

export async function enqueueDownload(req: EnqueueRequest): Promise<QueueJobSnapshot> {
  if (!isTauriRuntime()) {
    const parsed = validatePreviewUrl(req.url);
    const id = `raven-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    const snap: QueueJobSnapshot = {
      id,
      url: parsed.toString(),
      sanitizedUrl: `${parsed.origin}${parsed.pathname}`,
      title: req.title ?? "midia-raven",
      platform: req.platform ?? "direct_http",
      exportFormat: req.exportFormat,
      quality: req.quality,
      destinationDir: req.destinationDir,
      state: "queued",
      percent: null,
      downloadedBytes: 0,
      totalBytes: null,
      speedBytesPerSec: null,
      etaSeconds: null,
      outputPath: null,
      message: "Na fila aguardando vaga...",
      error: null,
      warnings: [],
      retries: 0,
    };
    previewCancelFlags.delete(id);
    emitPreview(snap);
    runPreviewJob(snap);
    return snap;
  }

  try {
    const { invoke } = await import("@tauri-apps/api/core");
    return await invoke<QueueJobSnapshot>("enqueue_download", { request: req });
  } catch (err) {
    if (isContentBlockedError(err)) {
      throw new ContentBlockedError();
    }
    throw err;
  }
}

export async function listQueue(): Promise<QueueJobSnapshot[]> {
  if (!isTauriRuntime()) {
    return Array.from(previewJobs.values()).reverse();
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<QueueJobSnapshot[]>("list_queue");
}

export async function cancelQueueJob(jobId: string): Promise<boolean> {
  if (!isTauriRuntime()) {
    previewCancelFlags.add(jobId);
    const existing = previewJobs.get(jobId);
    if (existing) {
      emitPreview({
        ...existing,
        state: "cancelled",
        speedBytesPerSec: null,
        etaSeconds: null,
        message: "Download cancelado.",
      });
    }
    return true;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<boolean>("cancel_queue_job", { jobId });
}

export async function retryQueueJob(jobId: string): Promise<QueueJobSnapshot> {
  if (!isTauriRuntime()) {
    const existing = previewJobs.get(jobId);
    if (!existing) throw new Error("Tarefa não encontrada.");
    previewCancelFlags.delete(jobId);
    const next: QueueJobSnapshot = {
      ...existing,
      state: "queued",
      error: null,
      percent: null,
      retries: existing.retries + 1,
      message: "Reenfileirado para nova tentativa...",
    };
    emitPreview(next);
    runPreviewJob(next);
    return next;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<QueueJobSnapshot>("retry_queue_job", { jobId });
}

export async function removeQueueJob(jobId: string): Promise<boolean> {
  if (!isTauriRuntime()) {
    return previewJobs.delete(jobId);
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<boolean>("remove_queue_job", { jobId });
}

export async function getConcurrency(): Promise<number> {
  if (!isTauriRuntime()) return previewConcurrency;
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<number>("get_concurrency");
}

export async function setConcurrency(concurrency: number): Promise<number> {
  if (!isTauriRuntime()) {
    previewConcurrency = Math.min(4, Math.max(1, concurrency));
    return previewConcurrency;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<number>("set_concurrency", { concurrency });
}

export async function searchHistory(query?: string): Promise<HistoryRecord[]> {
  if (!isTauriRuntime()) {
    const q = query?.trim().toLowerCase();
    if (!q) return [...previewHistory];
    return previewHistory.filter(
      (h) =>
        h.title.toLowerCase().includes(q) ||
        h.sanitizedUrl.toLowerCase().includes(q) ||
        h.platform.toLowerCase().includes(q)
    );
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<HistoryRecord[]>("search_history", { query: query ?? null });
}

export async function clearHistory(): Promise<number> {
  if (!isTauriRuntime()) {
    const n = previewHistory.length;
    previewHistory.length = 0;
    return n;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<number>("clear_history");
}

export async function getHistoryEnabled(): Promise<boolean> {
  if (!isTauriRuntime()) return previewHistoryEnabled;
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<boolean>("get_history_enabled");
}

export async function setHistoryEnabled(enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) {
    previewHistoryEnabled = enabled;
    return enabled;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<boolean>("set_history_enabled", { enabled });
}

export function formatBytes(bytes: number | null): string {
  if (bytes === null || !Number.isFinite(bytes)) return "—";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx++;
  }
  return `${value.toFixed(1)} ${units[idx]}`;
}

export function formatDuration(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds)) return "—";
  const total = Math.max(0, Math.round(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${m}:${String(s).padStart(2, "0")}`;
}
