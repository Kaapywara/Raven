import type { AppStrings } from "../i18n";
import {
  computeConversionNotices,
  formatBytes,
  formatDuration,
} from "../services/ravenBridge";
import type {
  ExportFormat,
  MediaMetadata,
  QualityPreset,
} from "../types/raven";
import { RavenMascot } from "./RavenMascot";

const ALL_FORMATS: ExportFormat[] = ["mp4", "mkv", "webm", "mp3", "wav", "gif"];

interface MediaPreviewCardProps {
  strings: AppStrings;
  metadata: MediaMetadata;
  selectedFormat: ExportFormat;
  onChangeFormat: (fmt: ExportFormat) => void;
  selectedQuality: QualityPreset;
  onChangeQuality: (q: QualityPreset) => void;
  trimStart: string;
  onChangeTrimStart: (val: string) => void;
  trimEnd: string;
  onChangeTrimEnd: (val: string) => void;
  destinationDir: string;
  onPickFolder: () => void;
  onEnqueue: () => void;
  enqueuing: boolean;
}

export function MediaPreviewCard({
  strings,
  metadata,
  selectedFormat,
  onChangeFormat,
  selectedQuality,
  onChangeQuality,
  trimStart,
  onChangeTrimStart,
  trimEnd,
  onChangeTrimEnd,
  destinationDir,
  onPickFolder,
  onEnqueue,
  enqueuing,
}: MediaPreviewCardProps) {
  const bestFormat = metadata.formats[0];
  const isAudioOnly = selectedFormat === "mp3" || selectedFormat === "wav";
  const notices = computeConversionNotices(metadata, selectedFormat, selectedQuality);

  const parsedStart = trimStart.trim() === "" ? null : Number(trimStart);
  const parsedEnd = trimEnd.trim() === "" ? null : Number(trimEnd);
  const trimInvalid =
    (parsedStart !== null && (!Number.isFinite(parsedStart) || parsedStart < 0)) ||
    (parsedEnd !== null && (!Number.isFinite(parsedEnd) || parsedEnd <= 0)) ||
    (parsedStart !== null && parsedEnd !== null && parsedEnd <= parsedStart);

  return (
    <section className="ink-card" aria-label={metadata.title}>
      <div className="preview-grid">
        <div className="preview-thumb-wrap">
          {metadata.thumbnailUrl ? (
            <img
              src={metadata.thumbnailUrl}
              alt={metadata.title}
              className="preview-thumb"
              referrerPolicy="no-referrer"
            />
          ) : (
            <div className="boil-ink">
              <RavenMascot pose="flying" size={112} />
            </div>
          )}
        </div>

        <div className="preview-meta">
          <div className="preview-header-line">
            <span className="badge badge-solid">
              {strings.platforms[metadata.platform]}
            </span>
            {bestFormat?.resolution && (
              <span className="badge meta-mono">
                {bestFormat.resolution.replace(/x/i, "×")}
              </span>
            )}
            <span className="badge meta-mono">
              {strings.preview.extractor}: {metadata.extractorUsed}
            </span>
          </div>

          <h2 className="preview-title">{metadata.title}</h2>

          <ul className="meta-facts">
            {metadata.uploader && (
              <li>
                {strings.preview.author}: <strong>{metadata.uploader}</strong>
              </li>
            )}
            <li>
              {strings.preview.duration}:{" "}
              <strong className="meta-mono">
                {formatDuration(metadata.durationSeconds)}
              </strong>
            </li>
            <li>
              {strings.preview.estimatedSize}:{" "}
              <strong className="meta-mono">
                {formatBytes(metadata.estimatedBytes)}
              </strong>
            </li>
            <li>
              {strings.preview.formatsCount}:{" "}
              <strong className="meta-mono">{metadata.formats.length}</strong>
            </li>
          </ul>

          {/* Format selector */}
          <div className="option-block">
            <span id="raven-format-label" className="field-label">
              {strings.preview.formatLabel}
            </span>
            <div className="choice-chips" role="group" aria-labelledby="raven-format-label">
              {ALL_FORMATS.map((fmt) => (
                <button
                  key={fmt}
                  type="button"
                  className="segmented-btn"
                  aria-pressed={selectedFormat === fmt}
                  onClick={() => onChangeFormat(fmt)}
                >
                  {strings.formats[fmt]}
                </button>
              ))}
            </div>
          </div>

          {/* Quality selector — strictly offered presets only */}
          {!isAudioOnly && (
            <div className="option-block">
              <span id="raven-quality-label" className="field-label">
                {strings.preview.qualityLabel}
              </span>
              <div className="choice-chips" role="group" aria-labelledby="raven-quality-label">
                {metadata.availableQualities.map((q) => (
                  <button
                    key={q}
                    type="button"
                    className="segmented-btn"
                    aria-pressed={selectedQuality === q}
                    onClick={() => onChangeQuality(q)}
                  >
                    {strings.qualities[q]}
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* Optional trim controls (Start -> End seconds) */}
          <div className="option-block">
            <span className="field-label">{strings.preview.trimLabel}</span>
            <div className="trim-row">
              <label className="trim-field">
                <span className="field-hint">{strings.preview.trimStart}</span>
                <div className="url-input-frame">
                  <input
                    type="number"
                    min="0"
                    step="0.5"
                    className="url-input trim-input meta-mono"
                    value={trimStart}
                    onChange={(e) => onChangeTrimStart(e.target.value)}
                    placeholder="0"
                  />
                </div>
              </label>
              <label className="trim-field">
                <span className="field-hint">{strings.preview.trimEnd}</span>
                <div className="url-input-frame">
                  <input
                    type="number"
                    min="0.5"
                    step="0.5"
                    className="url-input trim-input meta-mono"
                    value={trimEnd}
                    onChange={(e) => onChangeTrimEnd(e.target.value)}
                    placeholder={
                      metadata.durationSeconds
                        ? String(Math.round(metadata.durationSeconds))
                        : ""
                    }
                  />
                </div>
              </label>
            </div>
            {trimInvalid && (
              <p className="field-hint" role="alert">
                {strings.preview.trimInvalid}
              </p>
            )}
          </div>

          {/* Upfront notices */}
          {[...metadata.warnings, ...notices.warnings].map((warn, idx) => (
            <div
              key={idx}
              className="alert"
              role={notices.blocked ? "alert" : "status"}
            >
              <span className="alert-icon" aria-hidden="true">
                {notices.blocked ? "×" : "!"}
              </span>
              <div className="alert-body">
                <span className="alert-title">
                  {notices.blocked
                    ? strings.queue.errorTitle
                    : strings.queue.warningTitle}
                </span>
                <span>{warn}</span>
              </div>
            </div>
          ))}

          <div className="destination-row">
            <span className="field-label">{strings.preview.destinationLabel}:</span>
            <span className="destination-path" title={destinationDir}>
              {destinationDir}
            </span>
            <button type="button" className="btn" onClick={onPickFolder}>
              <span className="btn-label">{strings.preview.chooseFolder}</span>
            </button>
          </div>

          <div className="preview-actions">
            <button
              type="button"
              className="btn btn-primary"
              onClick={onEnqueue}
              disabled={enqueuing || notices.blocked || trimInvalid}
            >
              <span className="btn-label">
                {strings.preview.addToQueue} ({selectedFormat.toUpperCase()})
              </span>
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
