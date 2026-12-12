import { useState } from "react";
import type { AppStrings } from "../i18n";
import { formatDuration } from "../services/ravenBridge";
import type { ExportFormat, PlaylistMetadata } from "../types/raven";

const FORMATS: ExportFormat[] = ["mp4", "mkv", "webm", "mp3", "wav", "gif"];

interface PlaylistCardProps {
  strings: AppStrings;
  playlist: PlaylistMetadata;
  onEnqueueItems: (items: PlaylistMetadata["items"], format: ExportFormat) => void;
  onDismiss: () => void;
}

export function PlaylistCard({
  strings,
  playlist,
  onEnqueueItems,
  onDismiss,
}: PlaylistCardProps) {
  const selectableIds = playlist.items
    .filter((i) => !i.blockedByPolicy)
    .map((i) => i.id);
  const [selected, setSelected] = useState<Set<string>>(() => new Set(selectableIds));
  const [format, setFormat] = useState<ExportFormat>("mp4");

  const toggleId = (id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const chosenItems = playlist.items.filter(
    (i) => !i.blockedByPolicy && selected.has(i.id)
  );

  return (
    <section className="ink-card" aria-label={strings.playlist.title}>
      <div className="progress-header">
        <div>
          <span className="badge badge-solid">{strings.playlist.title}</span>
          <h2 className="preview-title" style={{ marginTop: 8 }}>
            {playlist.title}
          </h2>
        </div>
        <div className="preview-actions">
          <button
            type="button"
            className="btn btn-subtle"
            onClick={() => setSelected(new Set(selectableIds))}
          >
            <span className="btn-label">{strings.playlist.selectAll}</span>
          </button>
          <button
            type="button"
            className="btn btn-subtle"
            onClick={() => setSelected(new Set())}
          >
            <span className="btn-label">{strings.playlist.clearSelection}</span>
          </button>
          <button type="button" className="btn btn-subtle" onClick={onDismiss}>
            <span className="btn-label">{strings.settings.close}</span>
          </button>
        </div>
      </div>

      <ul className="playlist-list">
        {playlist.items.map((item) => (
          <li key={item.id} className="playlist-row">
            <label className="playlist-check-label">
              <input
                type="checkbox"
                checked={!item.blockedByPolicy && selected.has(item.id)}
                disabled={item.blockedByPolicy}
                onChange={() => toggleId(item.id)}
              />
              <span>{item.title}</span>
            </label>
            <div className="preview-header-line">
              {item.blockedByPolicy ? (
                <span className="badge">{strings.playlist.blockedTag}</span>
              ) : (
                <span className="meta-mono field-hint">
                  {formatDuration(item.durationSeconds)}
                </span>
              )}
            </div>
          </li>
        ))}
      </ul>

      <div className="option-block" style={{ marginTop: 12 }}>
        <span className="field-label">{strings.preview.formatLabel}</span>
        <div className="choice-chips">
          {FORMATS.map((fmt) => (
            <button
              key={fmt}
              type="button"
              className="segmented-btn"
              aria-pressed={format === fmt}
              onClick={() => setFormat(fmt)}
            >
              {strings.formats[fmt]}
            </button>
          ))}
        </div>
      </div>

      <div className="preview-actions" style={{ marginTop: 14 }}>
        <button
          type="button"
          className="btn btn-primary"
          disabled={chosenItems.length === 0}
          onClick={() => onEnqueueItems(chosenItems, format)}
        >
          <span className="btn-label">
            {strings.playlist.addSelected(chosenItems.length)} ({format.toUpperCase()})
          </span>
        </button>
      </div>
    </section>
  );
}
