import { useMemo, useState } from "react";
import type { AppStrings } from "../i18n";
import type { EngineStatus } from "../types/raven";

interface SupportedSitesPanelProps {
  strings: AppStrings;
  engines: EngineStatus | null;
  installingEngines: boolean;
  onInstallMissingEngines: () => void;
  onOpenSettings: () => void;
}

const DIRECT_EXTENSIONS = [
  ".mp4",
  ".webm",
  ".mkv",
  ".mov",
  ".m4v",
  ".mp3",
  ".wav",
  ".m4a",
  ".ogg",
  ".flac",
  ".gif",
  ".jpg",
  ".jpeg",
  ".png",
  ".webp",
] as const;

export function SupportedSitesPanel({
  strings,
  engines,
  installingEngines,
  onInstallMissingEngines,
  onOpenSettings,
}: SupportedSitesPanelProps) {
  const [query, setQuery] = useState("");
  const normalized = query.trim().toLowerCase();
  const copy = strings.supported;
  const hasMissingCore =
    !engines?.ytDlp.available ||
    !engines?.ffmpeg.available ||
    !engines?.ffprobe.available ||
    !engines?.deno.available;

  const filteredPrimary = useMemo(() => {
    if (!normalized) return copy.primarySites;
    return copy.primarySites.filter((item) =>
      `${item.name} ${item.domains} ${item.engine} ${item.formats} ${item.notes}`
        .toLowerCase()
        .includes(normalized)
    );
  }, [copy.primarySites, normalized]);

  const filteredExtra = useMemo(() => {
    if (!normalized) return copy.extraCategories;
    return copy.extraCategories.filter((item) =>
      `${item.name} ${item.domains} ${item.engine} ${item.notes}`
        .toLowerCase()
        .includes(normalized)
    );
  }, [copy.extraCategories, normalized]);

  const filteredExtensions = useMemo(() => {
    if (!normalized) return [...DIRECT_EXTENSIONS];
    return DIRECT_EXTENSIONS.filter(
      (ext) => ext.includes(normalized) || "http https direto direct".includes(normalized)
    );
  }, [normalized]);

  const filteredFormats = useMemo(() => {
    if (!normalized) return copy.exportFormats;
    return copy.exportFormats.filter((item) =>
      `${item.format} ${item.badge} ${item.engine} ${item.notes}`
        .toLowerCase()
        .includes(normalized)
    );
  }, [copy.exportFormats, normalized]);

  const nothingMatched =
    normalized.length > 0 &&
    filteredPrimary.length === 0 &&
    filteredExtra.length === 0 &&
    filteredExtensions.length === 0 &&
    filteredFormats.length === 0;

  return (
    <div className="supported-panel">
      <section className="ink-card" aria-labelledby="supported-heading">
        <div className="supported-header">
          <div>
            <h2 id="supported-heading" className="supported-title">
              {copy.title}
            </h2>
            <p className="supported-subtitle">{copy.subtitle}</p>
          </div>
          <div className="preview-actions">
            {hasMissingCore && (
              <button
                type="button"
                className="btn btn-primary"
                onClick={onInstallMissingEngines}
                disabled={installingEngines}
              >
                <span className="btn-label">
                  {installingEngines
                    ? strings.settings.installingEngines
                    : strings.settings.installMissing}
                </span>
              </button>
            )}
            <button type="button" className="btn btn-subtle" onClick={onOpenSettings}>
              <span className="btn-label">{copy.openSettings}</span>
            </button>
          </div>
        </div>

        <div className="supported-divider" aria-hidden="true" />

        <div className="supported-search-row">
          <div className="url-input-frame">
            <input
              type="search"
              className="url-input"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={copy.searchPlaceholder}
              aria-label={copy.searchPlaceholder}
            />
          </div>
          {query && (
            <button type="button" className="btn btn-subtle" onClick={() => setQuery("")}>
              <span className="btn-label">{copy.clearSearch}</span>
            </button>
          )}
        </div>

        <div className="supported-engine-strip" style={{ marginTop: 12 }} aria-label={copy.enginesLabel}>
          <span className="badge badge-solid meta-mono">
            {copy.engineDirect}: {copy.engineReady}
          </span>
          <span className={`badge meta-mono ${engines?.ytDlp.available ? "badge-solid" : ""}`}>
            yt-dlp: {engines?.ytDlp.available ? copy.engineReady : copy.engineMissing}
          </span>
          <span className={`badge meta-mono ${engines?.ffmpeg.available ? "badge-solid" : ""}`}>
            FFmpeg: {engines?.ffmpeg.available ? copy.engineReady : copy.engineMissing}
          </span>
          <span className={`badge meta-mono ${engines?.ffprobe.available ? "badge-solid" : ""}`}>
            FFprobe: {engines?.ffprobe.available ? copy.engineReady : copy.engineMissing}
          </span>
          <span className={`badge meta-mono ${engines?.deno.available ? "badge-solid" : ""}`}>
            Deno: {engines?.deno.available ? copy.engineReady : copy.engineMissing}
          </span>
          <span className={`badge meta-mono ${engines?.galleryDl.available ? "badge-solid" : ""}`}>
            gallery-dl: {engines?.galleryDl.available ? copy.engineReady : copy.engineOptional}
          </span>
        </div>
      </section>

      {nothingMatched && (
        <section className="ink-card hero-stage" role="status">
          <p className="empty-body">{copy.emptySearch}</p>
        </section>
      )}

      {filteredPrimary.length > 0 && (
        <section className="ink-card" aria-labelledby="supported-primary-h">
          <h3 id="supported-primary-h" className="supported-section-title">
            {copy.primaryTitle}
          </h3>
          <p className="supported-section-desc">{copy.primaryDesc}</p>
          <ul className="supported-list">
            {filteredPrimary.map((site) => (
              <li key={site.name} className="supported-row">
                <div className="supported-row-top">
                  <span className="supported-row-name">{site.name}</span>
                  <span className="badge meta-mono">{site.engine}</span>
                </div>
                <span className="supported-row-domains">{site.domains}</span>
                <p className="supported-row-notes">{site.notes}</p>
                <span className="supported-row-domains">{site.formats}</span>
              </li>
            ))}
          </ul>
        </section>
      )}

      {filteredExtra.length > 0 && (
        <section className="ink-card" aria-labelledby="supported-extra-h">
          <h3 id="supported-extra-h" className="supported-section-title">
            {copy.extraTitle}
          </h3>
          <p className="supported-section-desc">{copy.extraDesc}</p>
          <ul className="supported-list">
            {filteredExtra.map((cat) => (
              <li key={cat.name} className="supported-row">
                <div className="supported-row-top">
                  <span className="supported-row-name">{cat.name}</span>
                  <span className="badge meta-mono">{cat.engine}</span>
                </div>
                <span className="supported-row-domains">{cat.domains}</span>
                <p className="supported-row-notes">{cat.notes}</p>
              </li>
            ))}
          </ul>
        </section>
      )}

      {filteredFormats.length > 0 && (
        <section className="ink-card" aria-labelledby="supported-formats-h">
          <h3 id="supported-formats-h" className="supported-section-title">
            {copy.formatsTitle}
          </h3>
          <p className="supported-section-desc">{copy.formatsDesc}</p>
          <div className="supported-format-grid">
            {filteredFormats.map((fmt) => (
              <article key={fmt.format} className="supported-format-card">
                <div className="supported-row-top">
                  <span className="supported-row-name meta-mono">{fmt.format}</span>
                  <span className="badge">{fmt.badge}</span>
                </div>
                <span className="supported-row-domains">{fmt.engine}</span>
                <p className="supported-row-notes">{fmt.notes}</p>
              </article>
            ))}
          </div>
        </section>
      )}

      {filteredExtensions.length > 0 && (
        <section className="ink-card" aria-labelledby="supported-direct-h">
          <h3 id="supported-direct-h" className="supported-section-title">
            {copy.directTitle}
          </h3>
          <p className="supported-section-desc">{copy.directDesc}</p>
          <div className="supported-ext-list">
            {filteredExtensions.map((ext) => (
              <span key={ext} className="supported-ext-chip">
                {ext}
              </span>
            ))}
          </div>
        </section>
      )}

      {!normalized && (
        <section className="ink-card" aria-labelledby="supported-limits-h">
          <h3 id="supported-limits-h" className="supported-section-title">
            {copy.limitsTitle}
          </h3>
          <ul className="supported-list" style={{ gridTemplateColumns: "1fr" }}>
            {copy.limitsItems.map((line) => (
              <li key={line} className="supported-row">
                <p className="supported-row-notes" style={{ color: "var(--ink)" }}>
                  {line}
                </p>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
