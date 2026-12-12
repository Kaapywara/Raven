import { useCallback, useEffect, useState } from "react";
import { BoilingFilterDefs, type BoilIntensity } from "./components/BoilingFilterDefs";
import {
  ContentBlockedCard,
  pickRandomBlockedReaction,
  type BlockedReactionKind,
} from "./components/ContentBlockedCard";
import { EngineStatusBar } from "./components/EngineStatusBar";
import { MediaPreviewCard } from "./components/MediaPreviewCard";
import { PlaylistCard } from "./components/PlaylistCard";
import { QueuePanel } from "./components/QueuePanel";
import { RavenIntro } from "./components/RavenIntro";
import { RavenMascot } from "./components/RavenMascot";
import {
  SettingsDrawer,
  type EngineCheckState,
  type ThemeChoice,
} from "./components/SettingsDrawer";
import { SupportedSitesPanel } from "./components/SupportedSitesPanel";
import { UrlBar } from "./components/UrlBar";
import { getStrings, type Locale } from "./i18n";
import {
  analyzePlaylist,
  analyzeUrl,
  cancelQueueJob,
  clearHistory,
  detectEngines,
  enqueueDownload,
  getConcurrency,
  getDefaultDownloadDir,
  getHistoryEnabled,
  getPolicyStatus,
  installMissingEngines,
  isContentBlockedError,
  isTauriRuntime,
  listQueue,
  pickDestinationFolder,
  removeQueueJob,
  retryQueueJob,
  revealInFolder,
  searchHistory,
  setConcurrency as setBackendConcurrency,
  setHistoryEnabled as setBackendHistoryEnabled,
  subscribeEngineInstallProgress,
  subscribeQueueUpdates,
} from "./services/ravenBridge";
import type {
  EngineInstallProgress,
  EngineStatus,
  ExportFormat,
  HistoryRecord,
  MediaMetadata,
  PlaylistItem,
  PlaylistMetadata,
  PolicyStatus,
  QualityPreset,
  QueueJobSnapshot,
} from "./types/raven";

const STORAGE_THEME = "raven-color-scheme";
const STORAGE_LOCALE = "raven-locale";
const STORAGE_BOIL_INTENSITY = "raven-boil-intensity";
const STORAGE_IDLE = "raven-idle-gestures";
const STORAGE_AUTO_INTRO = "raven-auto-intro";

const NEST_FORMAT_FILTERS: Array<"all" | ExportFormat> = [
  "all",
  "mp4",
  "mkv",
  "webm",
  "mp3",
  "wav",
  "gif",
];

function readBoolPref(key: string, fallback: boolean): boolean {
  try {
    const val = localStorage.getItem(key);
    if (val === "true") return true;
    if (val === "false") return false;
  } catch {
    // Ignore
  }
  return fallback;
}

function readThemePref(): ThemeChoice {
  try {
    const val = localStorage.getItem(STORAGE_THEME);
    if (val === "light" || val === "dark") return val;
  } catch {
    // Ignore
  }
  return "system";
}

function readLocalePref(): Locale {
  try {
    const val = localStorage.getItem(STORAGE_LOCALE);
    if (val === "en-US" || val === "pt-BR") return val;
  } catch {
    // Ignore
  }
  return "pt-BR";
}

function readBoilIntensity(): BoilIntensity {
  try {
    const val = localStorage.getItem(STORAGE_BOIL_INTENSITY);
    if (val === "off" || val === "subtle" || val === "balanced" || val === "expressive") {
      return val;
    }
  } catch {
    // Ignore
  }
  return "balanced";
}

function applyMetaColorScheme(choice: ThemeChoice) {
  const meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (meta) {
    meta.content = choice === "system" ? "light dark" : choice;
  }
}

export function App() {
  const [locale, setLocale] = useState<Locale>(() => readLocalePref());
  const strings = getStrings(locale);

  const [theme, setTheme] = useState<ThemeChoice>(() => readThemePref());
  const [boilIntensity, setBoilIntensity] = useState<BoilIntensity>(() => readBoilIntensity());
  const [idleGesturesEnabled, setIdleGesturesEnabled] = useState<boolean>(() =>
    readBoolPref(STORAGE_IDLE, true)
  );
  const [autoIntroEnabled, setAutoIntroEnabled] = useState<boolean>(() =>
    readBoolPref(STORAGE_AUTO_INTRO, true)
  );
  const [showIntro, setShowIntro] = useState<boolean>(() =>
    readBoolPref(STORAGE_AUTO_INTRO, true)
  );
  const [pageVisible, setPageVisible] = useState<boolean>(() =>
    typeof document === "undefined" ? true : !document.hidden
  );
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [activeTab, setActiveTab] = useState<"download" | "supported">("download");
  const [isTyping, setIsTyping] = useState(false);
  const [celebrating, setCelebrating] = useState(false);

  const [url, setUrl] = useState("");
  const [analyzing, setAnalyzing] = useState(false);
  const [analysisError, setAnalysisError] = useState<string | null>(null);
  const [blockedReaction, setBlockedReaction] = useState<BlockedReactionKind | null>(null);
  const [metadata, setMetadata] = useState<MediaMetadata | null>(null);
  const [playlist, setPlaylist] = useState<PlaylistMetadata | null>(null);
  const [selectedFormat, setSelectedFormat] = useState<ExportFormat>("mp4");
  const [selectedQuality, setSelectedQuality] = useState<QualityPreset>("best");
  const [trimStart, setTrimStart] = useState("");
  const [trimEnd, setTrimEnd] = useState("");

  const [destinationDir, setDestinationDir] = useState("~/Downloads");
  const [concurrency, setConcurrency] = useState(2);
  const [historyEnabled, setHistoryEnabled] = useState(true);
  const [historyQuery, setHistoryQuery] = useState("");
  const [historyFormatFilter, setHistoryFormatFilter] = useState<"all" | ExportFormat>("all");
  const [policyStatus, setPolicyStatus] = useState<PolicyStatus | null>(null);
  const [engines, setEngines] = useState<EngineStatus | null>(null);
  const [engineState, setEngineState] = useState<EngineCheckState>("checking");
  const [installingEngines, setInstallingEngines] = useState(false);
  const [engineInstallProgress, setEngineInstallProgress] = useState<EngineInstallProgress | null>(
    null
  );
  const [engineInstallNotice, setEngineInstallNotice] = useState<string | null>(null);
  const [setupBannerDismissed, setSetupBannerDismissed] = useState(false);

  const [enqueuing, setEnqueuing] = useState(false);
  const [queueJobs, setQueueJobs] = useState<QueueJobSnapshot[]>([]);
  const [nestHistory, setNestHistory] = useState<HistoryRecord[]>([]);

  useEffect(() => {
    const onVis = () => setPageVisible(!document.hidden);
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);

  useEffect(() => {
    document.documentElement.lang = locale;
    try {
      localStorage.setItem(STORAGE_LOCALE, locale);
    } catch {
      // Ignore
    }
  }, [locale]);

  useEffect(() => {
    applyMetaColorScheme(theme);
    try {
      if (theme === "system") localStorage.removeItem(STORAGE_THEME);
      else localStorage.setItem(STORAGE_THEME, theme);
    } catch {
      // Ignore
    }
  }, [theme]);

  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === STORAGE_THEME) setTheme(readThemePref());
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);

  const handleChangeBoilIntensity = (next: BoilIntensity) => {
    setBoilIntensity(next);
    try {
      localStorage.setItem(STORAGE_BOIL_INTENSITY, next);
    } catch {
      // Ignore
    }
  };

  const handleToggleIdleGestures = () => {
    setIdleGesturesEnabled((prev) => {
      const next = !prev;
      try {
        localStorage.setItem(STORAGE_IDLE, String(next));
      } catch {
        // Ignore
      }
      return next;
    });
  };

  const handleToggleAutoIntro = () => {
    setAutoIntroEnabled((prev) => {
      const next = !prev;
      try {
        localStorage.setItem(STORAGE_AUTO_INTRO, String(next));
      } catch {
        // Ignore
      }
      return next;
    });
  };

  const refreshEngines = useCallback(async () => {
    setEngineState("checking");
    try {
      const status = await detectEngines();
      setEngines(status);
      setEngineState("ready");
    } catch {
      setEngineState("error");
    }
  }, []);

  const refreshHistory = useCallback(async (query?: string) => {
    try {
      const items = await searchHistory(query);
      setNestHistory(items);
    } catch {
      // Keep current list
    }
  }, []);

  useEffect(() => {
    refreshEngines();
    getDefaultDownloadDir()
      .then((dir) => setDestinationDir(dir))
      .catch(() => {});
    getConcurrency()
      .then((c) => setConcurrency(c))
      .catch(() => {});
    getHistoryEnabled()
      .then((enabled) => setHistoryEnabled(enabled))
      .catch(() => {});
    getPolicyStatus()
      .then((st) => setPolicyStatus(st))
      .catch(() => {});
    listQueue()
      .then((jobs) => setQueueJobs(jobs))
      .catch(() => {});
    refreshHistory();

    let unlisten: (() => void) | null = null;
    let unlistenEngine: (() => void) | null = null;
    let celebrateTimer: number | null = null;
    subscribeQueueUpdates((snap) => {
      setQueueJobs((prev) => {
        const exists = prev.some((j) => j.id === snap.id);
        return exists ? prev.map((j) => (j.id === snap.id ? snap : j)) : [snap, ...prev];
      });
      if (snap.state === "completed") {
        refreshHistory();
        setCelebrating(true);
        if (celebrateTimer !== null) window.clearTimeout(celebrateTimer);
        celebrateTimer = window.setTimeout(() => setCelebrating(false), 900);
      }
    }).then((fn) => {
      unlisten = fn;
    });

    subscribeEngineInstallProgress((ev) => {
      setEngineInstallProgress(ev);
    }).then((fn) => {
      unlistenEngine = fn;
    });

    return () => {
      unlisten?.();
      unlistenEngine?.();
      if (celebrateTimer !== null) window.clearTimeout(celebrateTimer);
    };
  }, [refreshEngines, refreshHistory]);

  const handleAnalyze = async (targetUrl: string) => {
    setAnalyzing(true);
    setMetadata(null);
    setPlaylist(null);
    setAnalysisError(null);
    setBlockedReaction(null);
    setTrimStart("");
    setTrimEnd("");

    try {
      const meta = await analyzeUrl(targetUrl);
      setMetadata(meta);
      setSelectedFormat("mp4");
      setSelectedQuality("best");
    } catch (err) {
      setMetadata(null);
      if (isContentBlockedError(err)) {
        setBlockedReaction(pickRandomBlockedReaction());
      } else {
        setAnalysisError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setAnalyzing(false);
    }
  };

  const handleAnalyzePlaylist = async (targetUrl: string) => {
    setAnalyzing(true);
    setMetadata(null);
    setPlaylist(null);
    setAnalysisError(null);
    setBlockedReaction(null);

    try {
      const pl = await analyzePlaylist(targetUrl);
      setPlaylist(pl);
    } catch (err) {
      if (isContentBlockedError(err)) {
        setBlockedReaction(pickRandomBlockedReaction());
      } else {
        setAnalysisError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setAnalyzing(false);
    }
  };

  const handleEnqueueBatch = async (urls: string[]) => {
    setAnalysisError(null);
    setBlockedReaction(null);
    setMetadata(null);
    setPlaylist(null);

    for (const raw of urls) {
      try {
        const job = await enqueueDownload({
          url: raw,
          title: null,
          platform: null,
          destinationDir,
          preferredFilename: null,
          directHttp: false,
          exportFormat: selectedFormat,
          quality: selectedQuality,
        });
        setQueueJobs((prev) => (prev.some((j) => j.id === job.id) ? prev : [job, ...prev]));
      } catch (err) {
        if (isContentBlockedError(err)) {
          setBlockedReaction(pickRandomBlockedReaction());
          return;
        }
        setAnalysisError(err instanceof Error ? err.message : String(err));
      }
    }
    setUrl("");
  };

  const handleEnqueuePlaylistItems = async (items: PlaylistItem[], format: ExportFormat) => {
    for (const item of items) {
      try {
        const job = await enqueueDownload({
          url: item.url,
          title: item.title,
          platform: playlist?.platform ?? null,
          destinationDir,
          preferredFilename: `${item.title}.${format}`,
          directHttp: false,
          exportFormat: format,
          quality: "best",
        });
        setQueueJobs((prev) => (prev.some((j) => j.id === job.id) ? prev : [job, ...prev]));
      } catch (err) {
        if (isContentBlockedError(err)) {
          setBlockedReaction(pickRandomBlockedReaction());
          return;
        }
        setAnalysisError(err instanceof Error ? err.message : String(err));
      }
    }
    setPlaylist(null);
  };

  const handlePickFolder = async () => {
    const picked = await pickDestinationFolder(destinationDir);
    if (picked) setDestinationDir(picked);
  };

  const handleChangeConcurrency = async (next: number) => {
    const applied = await setBackendConcurrency(next);
    setConcurrency(applied);
  };

  const handleToggleHistoryEnabled = async () => {
    const next = await setBackendHistoryEnabled(!historyEnabled);
    setHistoryEnabled(next);
  };

  const handleClearHistory = async () => {
    await clearHistory();
    setNestHistory([]);
  };

  const handleSearchHistory = (nextQuery: string) => {
    setHistoryQuery(nextQuery);
    refreshHistory(nextQuery);
  };

  const handleEnqueue = async () => {
    if (!metadata) return;
    setEnqueuing(true);
    setBlockedReaction(null);
    const startNum = trimStart.trim() === "" ? null : Number(trimStart);
    const endNum = trimEnd.trim() === "" ? null : Number(trimEnd);

    try {
      const job = await enqueueDownload({
        url: metadata.url,
        title: metadata.title,
        platform: metadata.platform,
        destinationDir,
        preferredFilename: metadata.suggestedFilename,
        directHttp: metadata.isDirectMedia,
        exportFormat: selectedFormat,
        quality: selectedQuality,
        trimStartSeconds: startNum,
        trimEndSeconds: endNum,
      });
      setQueueJobs((prev) => (prev.some((j) => j.id === job.id) ? prev : [job, ...prev]));
    } catch (err) {
      if (isContentBlockedError(err)) {
        setMetadata(null);
        setBlockedReaction(pickRandomBlockedReaction());
      } else {
        setAnalysisError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setEnqueuing(false);
    }
  };

  const handleCancelJob = async (jobId: string) => {
    await cancelQueueJob(jobId);
  };

  const handleRetryJob = async (jobId: string) => {
    try {
      const updated = await retryQueueJob(jobId);
      setQueueJobs((prev) => prev.map((j) => (j.id === updated.id ? updated : j)));
    } catch {
      // Handled via queue snapshot
    }
  };

  const handleRemoveJob = async (jobId: string) => {
    const removed = await removeQueueJob(jobId);
    if (removed) setQueueJobs((prev) => prev.filter((j) => j.id !== jobId));
  };

  const handleOpenFolder = async (path: string) => {
    try {
      await revealInFolder(path);
    } catch (err) {
      setAnalysisError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleInstallMissingEngines = async () => {
    setInstallingEngines(true);
    setEngineInstallNotice(null);
    setEngineInstallProgress({
      engine: "engines",
      stage: "resolving",
      percent: null,
      message: strings.settings.installingEngines,
    });
    try {
      const summary = await installMissingEngines();
      await refreshEngines();
      if (summary.errors.length > 0) {
        setEngineInstallNotice(summary.errors.join(" · "));
      } else {
        setEngineInstallNotice(strings.settings.setupBannerDone);
      }
    } catch (err) {
      setEngineInstallNotice(err instanceof Error ? err.message : String(err));
    } finally {
      setInstallingEngines(false);
    }
  };

  const showCoreEngineSetupBanner =
    isTauriRuntime() &&
    engineState === "ready" &&
    !setupBannerDismissed &&
    (!engines?.ytDlp.available || !engines?.ffmpeg.available || !engines?.ffprobe.available);

  const hasActiveDownloads = queueJobs.some(
    (j) => j.state === "downloading" || j.state === "converting" || j.state === "queued"
  );
  const idlePaused = isTyping || analyzing || hasActiveDownloads || settingsOpen || showIntro;

  const visibleHistory =
    historyFormatFilter === "all"
      ? nestHistory
      : nestHistory.filter((item) => item.exportFormat === historyFormatFilter);

  return (
    <div
      className="app-shell"
      data-boil-active={boilIntensity !== "off" ? "true" : "false"}
      data-boil-intensity={boilIntensity}
      data-page-visible={pageVisible ? "true" : "false"}
    >
      <BoilingFilterDefs intensity={boilIntensity} />

      {showIntro && <RavenIntro strings={strings} onComplete={() => setShowIntro(false)} />}

      <header className="app-header">
        <div className="brand-lockup">
          <div className={celebrating && idleGesturesEnabled ? "raven-celebrate" : ""}>
            <div className="boil-ink">
              <RavenMascot
                pose={hasActiveDownloads ? "flying" : "perched"}
                size={52}
                decorative={false}
              />
            </div>
          </div>
          <div className="brand-title-group">
            <div className="brand-title-row">
              <h1 className="brand-title">{strings.appName}</h1>
              <span className="brand-version">{strings.version}</span>
            </div>
            <p className="brand-tagline">{strings.tagline}</p>
          </div>
        </div>

        <button
          type="button"
          className="btn"
          onClick={() => setSettingsOpen(true)}
          aria-haspopup="dialog"
        >
          <span className="btn-label">{strings.header.settings}</span>
        </button>
      </header>

      <main style={{ display: "flex", flexDirection: "column", gap: 16 }}>
        <div className="app-tabs" role="tablist" aria-label={strings.tabs.navLabel}>
          <button
            id="tab-download"
            type="button"
            role="tab"
            className="app-tab"
            aria-selected={activeTab === "download"}
            aria-controls="panel-download"
            onClick={() => setActiveTab("download")}
          >
            {strings.tabs.download}
          </button>
          <button
            id="tab-supported"
            type="button"
            role="tab"
            className="app-tab"
            aria-selected={activeTab === "supported"}
            aria-controls="panel-supported"
            onClick={() => setActiveTab("supported")}
          >
            {strings.tabs.supported}
          </button>
        </div>

        {activeTab === "supported" ? (
          <div id="panel-supported" role="tabpanel" aria-labelledby="tab-supported">
            <SupportedSitesPanel
              strings={strings}
              engines={engines}
              installingEngines={installingEngines}
              onInstallMissingEngines={handleInstallMissingEngines}
              onOpenSettings={() => setSettingsOpen(true)}
            />
          </div>
        ) : (
          <div
            id="panel-download"
            role="tabpanel"
            aria-labelledby="tab-download"
            style={{ display: "flex", flexDirection: "column", gap: 16 }}
          >
            {(showCoreEngineSetupBanner || installingEngines || engineInstallNotice) && (
              <section className="ink-card" role="status" aria-live="polite">
                <div className="supported-header">
                  <div>
                    <h2 className="supported-section-title">
                      {strings.settings.setupBannerTitle}
                    </h2>
                    <p className="supported-section-desc">
                      {engineInstallNotice ?? strings.settings.setupBannerBody}
                    </p>
                  </div>
                  <div className="preview-actions">
                    {showCoreEngineSetupBanner && (
                      <button
                        type="button"
                        className="btn btn-primary"
                        onClick={handleInstallMissingEngines}
                        disabled={installingEngines}
                      >
                        <span className="btn-label">
                          {installingEngines
                            ? strings.settings.installingEngines
                            : strings.settings.installMissing}
                        </span>
                      </button>
                    )}
                    {!installingEngines && (
                      <button
                        type="button"
                        className="btn btn-subtle"
                        onClick={() => {
                          setSetupBannerDismissed(true);
                          setEngineInstallNotice(null);
                        }}
                      >
                        <span className="btn-label">{strings.settings.setupDismiss}</span>
                      </button>
                    )}
                  </div>
                </div>
                {installingEngines && engineInstallProgress && (
                  <div style={{ marginTop: 12, display: "flex", flexDirection: "column", gap: 6 }}>
                    <span className="field-hint meta-mono">{engineInstallProgress.message}</span>
                    <div className="progress-track">
                      <div
                        className={`progress-fill ${engineInstallProgress.percent === null ? "progress-fill-indeterminate" : ""}`}
                        style={
                          engineInstallProgress.percent !== null
                            ? { width: `${Math.min(100, Math.max(0, engineInstallProgress.percent))}%` }
                            : undefined
                        }
                      />
                    </div>
                  </div>
                )}
              </section>
            )}
            <UrlBar
          strings={strings}
          url={url}
          onChangeUrl={(next) => {
            setUrl(next);
            if (blockedReaction) setBlockedReaction(null);
          }}
          onAnalyze={handleAnalyze}
          onAnalyzePlaylist={handleAnalyzePlaylist}
          onEnqueueBatch={handleEnqueueBatch}
          onTypingStateChange={setIsTyping}
          analyzing={analyzing}
          errorMessage={analysisError}
        />

        {blockedReaction && (
          <ContentBlockedCard
            strings={strings}
            reaction={blockedReaction}
            animationsEnabled={idleGesturesEnabled}
            onDismiss={() => setBlockedReaction(null)}
          />
        )}

        {analyzing && (
          <section className="ink-card hero-stage" role="status" aria-live="polite">
            <div className="boil-ink">
              <RavenMascot pose="pecking" size={168} />
            </div>
            <h2 className="empty-title">{strings.preview.analyzingStatus}</h2>
          </section>
        )}

        {!analyzing && !blockedReaction && playlist && (
          <PlaylistCard
            strings={strings}
            playlist={playlist}
            onEnqueueItems={handleEnqueuePlaylistItems}
            onDismiss={() => setPlaylist(null)}
          />
        )}

        {!analyzing && !blockedReaction && !playlist && metadata && (
          <MediaPreviewCard
            strings={strings}
            metadata={metadata}
            selectedFormat={selectedFormat}
            onChangeFormat={setSelectedFormat}
            selectedQuality={selectedQuality}
            onChangeQuality={setSelectedQuality}
            trimStart={trimStart}
            onChangeTrimStart={setTrimStart}
            trimEnd={trimEnd}
            onChangeTrimEnd={setTrimEnd}
            destinationDir={destinationDir}
            onPickFolder={handlePickFolder}
            onEnqueue={handleEnqueue}
            enqueuing={enqueuing}
          />
        )}

        {!analyzing && !blockedReaction && !playlist && !metadata && queueJobs.length === 0 && (
          <section className="ink-card hero-stage">
            <div className="boil-ink">
              <RavenMascot
                pose="perched"
                size={176}
                enableIdle={idleGesturesEnabled}
                idlePaused={idlePaused}
              />
            </div>
            <h2 className="empty-title">{strings.preview.emptyTitle}</h2>
            <p className="empty-body">{strings.preview.emptyBody}</p>
          </section>
        )}

        <QueuePanel
          strings={strings}
          jobs={queueJobs}
          onCancel={handleCancelJob}
          onRetry={handleRetryJob}
          onRemove={handleRemoveJob}
          onOpenFolder={handleOpenFolder}
        />

        <section className="nest-section" aria-label={strings.nest.title}>
          <div className="nest-header">
            <h2 className="nest-title">{strings.nest.title}</h2>
            <div className="preview-actions">
              {(nestHistory.length > 0 || historyQuery) && (
                <div className="url-input-frame nest-search-frame">
                  <input
                    type="search"
                    className="url-input nest-search-input"
                    value={historyQuery}
                    onChange={(e) => handleSearchHistory(e.target.value)}
                    placeholder={strings.nest.searchPlaceholder}
                    aria-label={strings.nest.searchPlaceholder}
                  />
                </div>
              )}
              {nestHistory.length > 0 && (
                <button
                  type="button"
                  className="btn btn-subtle"
                  onClick={handleClearHistory}
                >
                  <span className="btn-label">{strings.nest.clear}</span>
                </button>
              )}
            </div>
          </div>

          {nestHistory.length > 0 && (
            <div className="choice-chips" style={{ marginTop: 10 }}>
              {NEST_FORMAT_FILTERS.map((f) => (
                <button
                  key={f}
                  type="button"
                  className="segmented-btn nest-filter-btn"
                  aria-pressed={historyFormatFilter === f}
                  onClick={() => setHistoryFormatFilter(f)}
                >
                  {f === "all" ? strings.nest.filterAll : f.toUpperCase()}
                </button>
              ))}
            </div>
          )}

          {!historyEnabled && (
            <p className="nest-empty">{strings.nest.disabledNote}</p>
          )}
          {visibleHistory.length === 0 ? (
            <p className="nest-empty">
              {historyQuery || historyFormatFilter !== "all"
                ? strings.nest.emptySearch
                : strings.nest.empty}
            </p>
          ) : (
            <ul className="nest-list">
              {visibleHistory.map((item) => (
                <li key={item.id} className="nest-item">
                  <div className="nest-item-info">
                    <strong>
                      {item.title}{" "}
                      <span className="meta-mono">[{item.exportFormat.toUpperCase()}]</span>
                    </strong>
                    <span className="meta-mono field-hint">
                      {item.outputPath ?? item.sanitizedUrl}
                    </span>
                  </div>
                  {item.outputPath && (
                    <button
                      type="button"
                      className="btn btn-subtle"
                      onClick={() => handleOpenFolder(item.outputPath as string)}
                    >
                      <span className="btn-label">{strings.nest.openFolder}</span>
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </section>
          </div>
        )}
      </main>

      <EngineStatusBar
        strings={strings}
        engines={engines}
        engineState={engineState}
        installingEngines={installingEngines}
        onInstallMissingEngines={handleInstallMissingEngines}
        onOpenSettings={() => setSettingsOpen(true)}
      />

      <SettingsDrawer
        strings={strings}
        locale={locale}
        onChangeLocale={setLocale}
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        theme={theme}
        onChangeTheme={setTheme}
        boilIntensity={boilIntensity}
        onChangeBoilIntensity={handleChangeBoilIntensity}
        idleGesturesEnabled={idleGesturesEnabled}
        onToggleIdleGestures={handleToggleIdleGestures}
        autoIntroEnabled={autoIntroEnabled}
        onToggleAutoIntro={handleToggleAutoIntro}
        onReplayIntro={() => setShowIntro(true)}
        destinationDir={destinationDir}
        onPickFolder={handlePickFolder}
        concurrency={concurrency}
        onChangeConcurrency={handleChangeConcurrency}
        historyEnabled={historyEnabled}
        onToggleHistoryEnabled={handleToggleHistoryEnabled}
        policyStatus={policyStatus}
        engines={engines}
        engineState={engineState}
        installingEngines={installingEngines}
        engineInstallProgress={engineInstallProgress}
        onInstallMissingEngines={handleInstallMissingEngines}
        onRecheckEngines={refreshEngines}
      />
    </div>
  );
}

export default App;
