import type { AppStrings } from "../i18n";
import { isTauriRuntime } from "../services/ravenBridge";
import type { EngineStatus } from "../types/raven";
import type { EngineCheckState } from "./SettingsDrawer";

interface EngineStatusBarProps {
  strings: AppStrings;
  engines: EngineStatus | null;
  engineState: EngineCheckState;
  onOpenSettings: () => void;
}

export function EngineStatusBar({
  strings,
  engines,
  engineState,
  onOpenSettings,
}: EngineStatusBarProps) {
  const allReady =
    Boolean(engines?.ytDlp.available) &&
    Boolean(engines?.ffmpeg.available) &&
    Boolean(engines?.ffprobe.available);

  const summary = !isTauriRuntime()
    ? strings.engines.webPreviewSummary
    : engineState === "checking"
      ? strings.engines.checking
      : engineState === "error"
        ? strings.engines.failed
        : allReady
          ? strings.engines.allReadySummary
          : strings.engines.partialSummary;

  return (
    <footer className="engine-bar" aria-label={strings.settings.enginesGroup}>
      <span>{summary}</span>
      <button type="button" className="btn btn-subtle" onClick={onOpenSettings}>
        <span className="btn-label">{strings.settings.enginesGroup}</span>
      </button>
    </footer>
  );
}
