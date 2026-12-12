import { useState, type FormEvent } from "react";
import type { AppStrings } from "../i18n";

interface UrlBarProps {
  strings: AppStrings;
  url: string;
  onChangeUrl: (next: string) => void;
  onAnalyze: (targetUrl: string) => void;
  onAnalyzePlaylist: (targetUrl: string) => void;
  onEnqueueBatch: (urls: string[]) => void;
  onTypingStateChange?: (typing: boolean) => void;
  analyzing: boolean;
  disabled?: boolean;
  errorMessage?: string | null;
}

const DIRECT_SAMPLE_URL =
  "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4";
const PINTEREST_SAMPLE_URL = "https://pin.it/xfxYDj93E";
const PLAYLIST_SAMPLE_URL = "https://www.youtube.com/playlist?list=PLraven-sample";
const SYNTHETIC_BLOCKED_URL = "https://blocked.raven.invalid/sample.mp4";

function splitLines(raw: string): string[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

function looksLikePlaylist(raw: string): boolean {
  const lower = raw.trim().toLowerCase();
  return lower.includes("list=") || lower.includes("/playlist");
}

export function UrlBar({
  strings,
  url,
  onChangeUrl,
  onAnalyze,
  onAnalyzePlaylist,
  onEnqueueBatch,
  onTypingStateChange,
  analyzing,
  disabled = false,
  errorMessage = null,
}: UrlBarProps) {
  const [pasteNotice, setPasteNotice] = useState<string | null>(null);

  const lines = splitLines(url);
  const isBatch = lines.length > 1;
  const isPlaylistHint = !isBatch && lines.length === 1 && looksLikePlaylist(lines[0]);

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    if (lines.length === 0 || analyzing || disabled) return;
    setPasteNotice(null);
    if (isBatch) {
      onEnqueueBatch(lines);
    } else if (isPlaylistHint) {
      onAnalyzePlaylist(lines[0]);
    } else {
      onAnalyze(lines[0]);
    }
  };

  const handleExplicitPaste = async () => {
    setPasteNotice(null);
    try {
      if (!navigator.clipboard?.readText) {
        setPasteNotice(strings.urlBar.clipboardUnsupported);
        return;
      }
      const text = (await navigator.clipboard.readText()).trim();
      if (text) {
        onChangeUrl(text);
      }
    } catch {
      setPasteNotice(strings.urlBar.clipboardUnsupported);
    }
  };

  const describedBy = [
    "raven-url-hint",
    pasteNotice ? "raven-paste-notice" : null,
    errorMessage ? "raven-url-error" : null,
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <section className="ink-card" aria-label={strings.urlBar.label}>
      <form className="url-form" onSubmit={handleSubmit} noValidate>
        <div className="field-header">
          <label htmlFor="raven-url-input" className="field-label">
            {strings.urlBar.label}
          </label>
          <p id="raven-url-hint" className="field-hint">
            {strings.urlBar.hint}
          </p>
        </div>

        <div className="url-controls">
          <div className="url-input-frame">
            <textarea
              id="raven-url-input"
              rows={isBatch ? Math.min(4, lines.length) : 1}
              className="url-input url-textarea"
              value={url}
              onChange={(e) => onChangeUrl(e.target.value)}
              onFocus={() => onTypingStateChange?.(true)}
              onBlur={() => onTypingStateChange?.(false)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey && !isBatch) {
                  e.preventDefault();
                  if (lines.length === 1 && !analyzing && !disabled) {
                    if (isPlaylistHint) onAnalyzePlaylist(lines[0]);
                    else onAnalyze(lines[0]);
                  }
                }
              }}
              placeholder={strings.urlBar.placeholder}
              autoComplete="off"
              spellCheck={false}
              disabled={analyzing || disabled}
              aria-invalid={errorMessage ? "true" : undefined}
              aria-describedby={describedBy}
            />
          </div>
          <button
            type="button"
            className="btn"
            onClick={handleExplicitPaste}
            disabled={analyzing || disabled}
          >
            <span className="btn-label">{strings.urlBar.paste}</span>
          </button>
          <button
            type="submit"
            className="btn btn-primary"
            disabled={lines.length === 0 || analyzing || disabled}
          >
            <span className="btn-label">
              {analyzing
                ? strings.urlBar.analyzing
                : isBatch
                  ? strings.urlBar.addBatch(lines.length)
                  : isPlaylistHint
                    ? strings.urlBar.analyzePlaylist
                    : strings.urlBar.analyze}
            </span>
          </button>
        </div>

        {pasteNotice && (
          <div id="raven-paste-notice" className="alert" role="status">
            <span className="alert-icon" aria-hidden="true">!</span>
            <div className="alert-body">
              <span className="alert-title">{strings.queue.warningTitle}</span>
              <span>{pasteNotice}</span>
            </div>
          </div>
        )}

        {errorMessage && (
          <div id="raven-url-error" className="alert" role="alert">
            <span className="alert-icon" aria-hidden="true">×</span>
            <div className="alert-body">
              <span className="alert-title">{strings.queue.errorTitle}</span>
              <span>{errorMessage}</span>
            </div>
          </div>
        )}

        <details className="try-details">
          <summary className="try-summary">{strings.urlBar.tryLabel}</summary>
          <div className="try-chips">
            <button
              type="button"
              className="btn btn-subtle"
              onClick={() => onChangeUrl(DIRECT_SAMPLE_URL)}
              disabled={analyzing || disabled}
            >
              <span className="btn-label">{strings.urlBar.fixtureDirect}</span>
            </button>
            <button
              type="button"
              className="btn btn-subtle"
              onClick={() => onChangeUrl(PINTEREST_SAMPLE_URL)}
              disabled={analyzing || disabled}
            >
              <span className="btn-label">{strings.urlBar.fixturePinterest}</span>
            </button>
            <button
              type="button"
              className="btn btn-subtle"
              onClick={() => onChangeUrl(PLAYLIST_SAMPLE_URL)}
              disabled={analyzing || disabled}
            >
              <span className="btn-label">{strings.urlBar.fixturePlaylist}</span>
            </button>
            <button
              type="button"
              className="btn btn-subtle"
              onClick={() => onChangeUrl(SYNTHETIC_BLOCKED_URL)}
              disabled={analyzing || disabled}
            >
              <span className="btn-label">{strings.urlBar.fixtureBlockedPolicy}</span>
            </button>
          </div>
        </details>
      </form>
    </section>
  );
}
