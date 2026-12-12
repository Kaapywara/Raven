import { useEffect, useRef, useState } from "react";
import type { AppStrings, Locale } from "../i18n";
import {
  installDeno,
  installFfmpeg,
  isTauriRuntime,
  rollbackYtDlp,
  updateYtDlp,
} from "../services/ravenBridge";
import type {
  EngineInstallProgress,
  EngineStatus,
  PolicyStatus,
} from "../types/raven";
import type { BoilIntensity } from "./BoilingFilterDefs";

export type ThemeChoice = "system" | "light" | "dark";
export type EngineCheckState = "checking" | "ready" | "error";

interface SettingsDrawerProps {
  strings: AppStrings;
  locale: Locale;
  onChangeLocale: (next: Locale) => void;
  open: boolean;
  onClose: () => void;
  theme: ThemeChoice;
  onChangeTheme: (next: ThemeChoice) => void;
  boilIntensity: BoilIntensity;
  onChangeBoilIntensity: (next: BoilIntensity) => void;
  idleGesturesEnabled: boolean;
  onToggleIdleGestures: () => void;
  autoIntroEnabled: boolean;
  onToggleAutoIntro: () => void;
  onReplayIntro: () => void;
  destinationDir: string;
  onPickFolder: () => void;
  concurrency: number;
  onChangeConcurrency: (next: number) => void;
  historyEnabled: boolean;
  onToggleHistoryEnabled: () => void;
  policyStatus: PolicyStatus | null;
  engines: EngineStatus | null;
  engineState: EngineCheckState;
  installingEngines: boolean;
  engineInstallProgress: EngineInstallProgress | null;
  onInstallMissingEngines: () => Promise<void>;
  onRecheckEngines: () => void;
}

export function SettingsDrawer({
  strings,
  locale,
  onChangeLocale,
  open,
  onClose,
  theme,
  onChangeTheme,
  boilIntensity,
  onChangeBoilIntensity,
  idleGesturesEnabled,
  onToggleIdleGestures,
  autoIntroEnabled,
  onToggleAutoIntro,
  onReplayIntro,
  destinationDir,
  onPickFolder,
  concurrency,
  onChangeConcurrency,
  historyEnabled,
  onToggleHistoryEnabled,
  policyStatus,
  engines,
  engineState,
  installingEngines,
  engineInstallProgress,
  onInstallMissingEngines,
  onRecheckEngines,
}: SettingsDrawerProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [updatingEngine, setUpdatingEngine] = useState(false);
  const [engineFeedback, setEngineFeedback] = useState<string | null>(null);
  const [rollbackAvailable, setRollbackAvailable] = useState(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open && !dialog.open) {
      if (typeof dialog.showModal === "function") {
        dialog.showModal();
      } else {
        dialog.setAttribute("open", "");
      }
    } else if (!open && dialog.open) {
      if (typeof dialog.close === "function") {
        dialog.close();
      } else {
        dialog.removeAttribute("open");
      }
    }
  }, [open]);

  const handleUpdateYtDlp = async () => {
    setUpdatingEngine(true);
    setEngineFeedback(null);
    try {
      const res = await updateYtDlp();
      setRollbackAvailable(res.rollbackAvailable);
      setEngineFeedback(`yt-dlp ${res.version} (SHA-256 ok)`);
      onRecheckEngines();
    } catch (err) {
      setEngineFeedback(err instanceof Error ? err.message : String(err));
    } finally {
      setUpdatingEngine(false);
    }
  };

  const handleInstallFfmpeg = async () => {
    setUpdatingEngine(true);
    setEngineFeedback(null);
    try {
      const res = await installFfmpeg();
      setEngineFeedback(`FFmpeg + FFprobe (${res.version}) SHA-256 ok`);
      onRecheckEngines();
    } catch (err) {
      setEngineFeedback(err instanceof Error ? err.message : String(err));
    } finally {
      setUpdatingEngine(false);
    }
  };

  const handleInstallDeno = async () => {
    setUpdatingEngine(true);
    setEngineFeedback(null);
    try {
      const res = await installDeno();
      setEngineFeedback(`Deno (${res.version}) SHA-256 ok`);
      onRecheckEngines();
    } catch (err) {
      setEngineFeedback(err instanceof Error ? err.message : String(err));
    } finally {
      setUpdatingEngine(false);
    }
  };

  const handleRollbackYtDlp = async () => {
    setUpdatingEngine(true);
    setEngineFeedback(null);
    try {
      const ver = await rollbackYtDlp();
      setEngineFeedback(`Rollback yt-dlp → ${ver}`);
      onRecheckEngines();
    } catch (err) {
      setEngineFeedback(err instanceof Error ? err.message : String(err));
    } finally {
      setUpdatingEngine(false);
    }
  };

  const busy = updatingEngine || installingEngines;
  const hasMissingCore =
    !engines?.ytDlp.available ||
    !engines?.ffmpeg.available ||
    !engines?.ffprobe.available ||
    !engines?.deno.available;

  const engineRows = [
    { name: "yt-dlp", info: engines?.ytDlp, tag: null },
    { name: "FFmpeg", info: engines?.ffmpeg, tag: null },
    { name: "FFprobe", info: engines?.ffprobe, tag: null },
    { name: "Deno", info: engines?.deno, tag: strings.settings.denoHint },
    { name: "gallery-dl", info: engines?.galleryDl, tag: strings.settings.optionalFallback },
  ];

  return (
    <dialog
      ref={dialogRef}
      className="settings-dialog"
      aria-labelledby="raven-settings-title"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onClick={(e) => {
        if (e.target === dialogRef.current) {
          onClose();
        }
      }}
    >
      <div className="settings-inner">
        <div className="settings-header">
          <h2 id="raven-settings-title">
            {strings.settings.title}
          </h2>
          <button type="button" className="btn btn-subtle" onClick={onClose}>
            <span className="btn-label">{strings.settings.close}</span>
          </button>
        </div>

        {/* Appearance & Language */}
        <section className="settings-group" aria-labelledby="settings-appearance-h">
          <h3 id="settings-appearance-h" className="settings-group-title">
            {strings.settings.appearanceGroup}
          </h3>
          <div className="segmented-control" role="group" aria-label={strings.settings.appearanceGroup}>
            {(
              [
                ["system", strings.settings.themeSystem],
                ["light", strings.settings.themeLight],
                ["dark", strings.settings.themeDark],
              ] as const
            ).map(([value, label]) => (
              <button
                key={value}
                type="button"
                className="segmented-btn"
                aria-pressed={theme === value}
                onClick={() => onChangeTheme(value)}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="setting-row-text" style={{ marginTop: 4 }}>
            <span id="setting-lang-label" className="setting-row-title">
              {strings.settings.languageLabel}
            </span>
          </div>
          <div
            className="segmented-control segmented-2"
            role="group"
            aria-labelledby="setting-lang-label"
          >
            <button
              type="button"
              className="segmented-btn"
              aria-pressed={locale === "pt-BR"}
              onClick={() => onChangeLocale("pt-BR")}
            >
              Português (BR)
            </button>
            <button
              type="button"
              className="segmented-btn"
              aria-pressed={locale === "en-US"}
              onClick={() => onChangeLocale("en-US")}
            >
              English
            </button>
          </div>
        </section>

        {/* Global Line Boil Intensity (4 levels) & Mascot Motion */}
        <section className="settings-group" aria-labelledby="settings-motion-h">
          <h3 id="settings-motion-h" className="settings-group-title">
            {strings.settings.motionGroup}
          </h3>

          <div className="setting-row-text">
            <span id="setting-boil-label" className="setting-row-title">
              {strings.settings.boilingTitle}
            </span>
            <span className="setting-row-desc">{strings.settings.boilingDesc}</span>
          </div>
          <div
            className="segmented-control segmented-4"
            role="group"
            aria-labelledby="setting-boil-label"
          >
            {(
              [
                ["off", strings.settings.boilOff],
                ["subtle", strings.settings.boilSubtle],
                ["balanced", strings.settings.boilBalanced],
                ["expressive", strings.settings.boilExpressive],
              ] as const
            ).map(([value, label]) => (
              <button
                key={value}
                type="button"
                className="segmented-btn"
                aria-pressed={boilIntensity === value}
                onClick={() => onChangeBoilIntensity(value)}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="setting-row">
            <div className="setting-row-text">
              <span id="setting-idle-label" className="setting-row-title">
                {strings.settings.idleTitle}
              </span>
              <span className="setting-row-desc">{strings.settings.idleDesc}</span>
            </div>
            <button
              type="button"
              className="btn"
              aria-labelledby="setting-idle-label"
              aria-pressed={idleGesturesEnabled}
              onClick={onToggleIdleGestures}
            >
              <span className="btn-label">
                {idleGesturesEnabled ? strings.settings.on : strings.settings.off}
              </span>
            </button>
          </div>

          <div className="setting-row">
            <div className="setting-row-text">
              <span id="setting-intro-label" className="setting-row-title">
                {strings.settings.introAutoTitle}
              </span>
              <span className="setting-row-desc">{strings.settings.introAutoDesc}</span>
            </div>
            <button
              type="button"
              className="btn"
              aria-labelledby="setting-intro-label"
              aria-pressed={autoIntroEnabled}
              onClick={onToggleAutoIntro}
            >
              <span className="btn-label">
                {autoIntroEnabled ? strings.settings.on : strings.settings.off}
              </span>
            </button>
          </div>

          <div>
            <button
              type="button"
              className="btn"
              onClick={() => {
                onClose();
                onReplayIntro();
              }}
            >
              <span className="btn-label">{strings.settings.replayIntro}</span>
            </button>
          </div>
        </section>

        {/* Downloads, Concurrency & History */}
        <section className="settings-group" aria-labelledby="settings-downloads-h">
          <h3 id="settings-downloads-h" className="settings-group-title">
            {strings.settings.downloadsGroup}
          </h3>
          <div className="destination-path" title={destinationDir}>
            {destinationDir}
          </div>
          <div>
            <button type="button" className="btn" onClick={onPickFolder}>
              <span className="btn-label">{strings.preview.chooseFolder}</span>
            </button>
          </div>

          <div className="setting-row-text" style={{ marginTop: 4 }}>
            <span id="setting-concurrency-label" className="setting-row-title">
              {strings.settings.concurrencyTitle}
            </span>
            <span className="setting-row-desc">{strings.settings.concurrencyDesc}</span>
          </div>
          <div
            className="segmented-control segmented-4"
            role="group"
            aria-labelledby="setting-concurrency-label"
          >
            {[1, 2, 3, 4].map((n) => (
              <button
                key={n}
                type="button"
                className="segmented-btn meta-mono"
                aria-pressed={concurrency === n}
                onClick={() => onChangeConcurrency(n)}
              >
                {n}
              </button>
            ))}
          </div>

          <div className="setting-row" style={{ marginTop: 4 }}>
            <div className="setting-row-text">
              <span id="setting-history-label" className="setting-row-title">
                {strings.settings.historyEnabledTitle}
              </span>
              <span className="setting-row-desc">{strings.settings.historyEnabledDesc}</span>
            </div>
            <button
              type="button"
              className="btn"
              aria-labelledby="setting-history-label"
              aria-pressed={historyEnabled}
              onClick={onToggleHistoryEnabled}
            >
              <span className="btn-label">
                {historyEnabled ? strings.settings.on : strings.settings.off}
              </span>
            </button>
          </div>
        </section>

        {/* Raven Content Policy (clean non-wrapping stacked card) */}
        <section className="settings-group" aria-labelledby="settings-policy-h">
          <h3 id="settings-policy-h" className="settings-group-title">
            {strings.settings.policyGroup}
          </h3>
          {policyStatus && (
            <div className="engine-item policy-status-card">
              <span className="engine-item-name">
                {policyStatus.signatureVerified ? "✓ " : ""}
                {strings.settings.policyVerified}
              </span>
              <span className="meta-mono field-hint">
                seq #{policyStatus.seq} · {policyStatus.rulesCount} regras · {policyStatus.refreshIntervalHours}h
              </span>
            </div>
          )}
          <p className="field-hint">{strings.settings.policyRefreshNote}</p>
        </section>

        {/* Local Engines & Verified yt-dlp Updater */}
        <section className="settings-group" aria-labelledby="settings-engines-h">
          <h3 id="settings-engines-h" className="settings-group-title">
            {strings.settings.enginesGroup}
          </h3>
          <ul className="engine-list">
            {engineRows.map(({ name, info, tag }) => {
              const statusLabel =
                engineState === "checking"
                  ? strings.engines.checking
                  : engineState === "error"
                    ? strings.engines.failed
                    : info?.available
                      ? info.version ?? strings.engines.available
                      : strings.engines.missing;
              return (
                <li key={name} className="engine-item">
                  <span className="engine-item-name">
                    {name}
                    {tag ? ` (${tag})` : ""}
                  </span>
                  <span>{statusLabel}</span>
                </li>
              );
            })}
          </ul>
          {!isTauriRuntime() && (
            <p className="field-hint">{strings.engines.webPreviewSummary}</p>
          )}
          {busy && engineInstallProgress && (
            <div role="status" aria-live="polite" style={{ display: "flex", flexDirection: "column", gap: 6 }}>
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
          {engineFeedback && (
            <p className="field-hint meta-mono" role="status">
              {engineFeedback}
            </p>
          )}
          <div className="preview-actions">
            {hasMissingCore && (
              <button
                type="button"
                className="btn btn-primary"
                onClick={onInstallMissingEngines}
                disabled={busy}
              >
                <span className="btn-label">
                  {busy ? strings.settings.installingEngines : strings.settings.installMissing}
                </span>
              </button>
            )}
            <button type="button" className="btn" onClick={onRecheckEngines} disabled={busy}>
              <span className="btn-label">{strings.settings.recheck}</span>
            </button>
            <button
              type="button"
              className="btn"
              onClick={handleUpdateYtDlp}
              disabled={busy}
            >
              <span className="btn-label">
                {busy ? strings.settings.updatingYtDlp : strings.settings.updateYtDlp}
              </span>
            </button>
            <button
              type="button"
              className="btn"
              onClick={handleInstallFfmpeg}
              disabled={busy}
            >
              <span className="btn-label">{strings.settings.installFfmpeg}</span>
            </button>
            <button
              type="button"
              className="btn"
              onClick={handleInstallDeno}
              disabled={busy}
            >
              <span className="btn-label">{strings.settings.installDeno}</span>
            </button>
            {rollbackAvailable && (
              <button
                type="button"
                className="btn btn-subtle"
                onClick={handleRollbackYtDlp}
                disabled={busy}
              >
                <span className="btn-label">{strings.settings.rollbackYtDlp}</span>
              </button>
            )}
          </div>
        </section>

        {/* About */}
        <section className="settings-group" aria-labelledby="settings-about-h">
          <h3 id="settings-about-h" className="settings-group-title">
            {strings.settings.aboutGroup}
          </h3>
          <p className="field-hint">
            {strings.appName} {strings.version} — {strings.settings.aboutText}
          </p>
        </section>
      </div>
    </dialog>
  );
}
