import type { AppStrings } from "../i18n";
import { formatBytes, formatDuration } from "../services/ravenBridge";
import type { QueueJobSnapshot } from "../types/raven";

interface QueuePanelProps {
  strings: AppStrings;
  jobs: QueueJobSnapshot[];
  onCancel: (jobId: string) => void;
  onRetry: (jobId: string) => void;
  onRemove: (jobId: string) => void;
  onOpenFolder: (path: string) => void;
}

export function QueuePanel({
  strings,
  jobs,
  onCancel,
  onRetry,
  onRemove,
  onOpenFolder,
}: QueuePanelProps) {
  if (jobs.length === 0) return null;

  const activeCount = jobs.filter(
    (j) =>
      j.state === "downloading" ||
      j.state === "converting" ||
      j.state === "analyzing" ||
      j.state === "queued"
  ).length;

  return (
    <section className="queue-section" aria-label={strings.queue.title}>
      <div className="nest-header" style={{ marginBottom: 12 }}>
        <h2 className="nest-title">
          {strings.queue.title} ({jobs.length})
        </h2>
        {activeCount > 0 && (
          <span className="badge meta-mono">
            {activeCount} {strings.queue.activeBadge}
          </span>
        )}
      </div>

      <div className="queue-list">
        {jobs.map((job) => {
          const isActive =
            job.state === "queued" ||
            job.state === "analyzing" ||
            job.state === "downloading" ||
            job.state === "converting";
          const canRetry = job.state === "failed" || job.state === "cancelled";
          const hasKnownPct = job.percent !== null && Number.isFinite(job.percent);
          const pct = hasKnownPct
            ? Math.min(100, Math.max(0, Math.round(job.percent as number)))
            : null;

          return (
            <article key={job.id} className="ink-card queue-card">
              <div className="progress-header">
                <div className="queue-card-title-group">
                  <strong className="queue-card-title">{job.title}</strong>
                  <div className="preview-header-line">
                    <span className="badge">{strings.platforms[job.platform]}</span>
                    <span className="badge meta-mono">
                      {job.exportFormat.toUpperCase()}
                    </span>
                    <span className="badge meta-mono">
                      {strings.qualities[job.quality]}
                    </span>
                    {job.retries > 0 && (
                      <span className="badge meta-mono">
                        {strings.queue.retriesLabel} #{job.retries + 1}
                      </span>
                    )}
                  </div>
                </div>

                <div className="preview-actions">
                  {job.outputPath && !isActive && (
                    <button
                      type="button"
                      className="btn"
                      onClick={() => onOpenFolder(job.outputPath as string)}
                    >
                      <span className="btn-label">{strings.queue.openFolder}</span>
                    </button>
                  )}
                  {isActive && (
                    <button
                      type="button"
                      className="btn"
                      onClick={() => onCancel(job.id)}
                    >
                      <span className="btn-label">{strings.queue.cancel}</span>
                    </button>
                  )}
                  {canRetry && (
                    <button
                      type="button"
                      className="btn"
                      onClick={() => onRetry(job.id)}
                    >
                      <span className="btn-label">{strings.queue.retry}</span>
                    </button>
                  )}
                  {!isActive && (
                    <button
                      type="button"
                      className="btn btn-subtle"
                      onClick={() => onRemove(job.id)}
                    >
                      <span className="btn-label">{strings.queue.remove}</span>
                    </button>
                  )}
                </div>
              </div>

              <div className="queue-status-line" role="status" aria-live="polite">
                <span>{strings.states[job.state]}</span>
                {pct !== null && <span className="meta-mono"> — {pct}%</span>}
              </div>

              <div
                className="progress-track"
                role="progressbar"
                aria-valuenow={pct ?? undefined}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-label={job.title}
              >
                <div
                  className={`progress-fill ${
                    pct === null && isActive ? "progress-fill-indeterminate" : ""
                  }`}
                  style={pct !== null ? { width: `${pct}%` } : undefined}
                />
              </div>

              <div className="progress-stats">
                <span>
                  {formatBytes(job.downloadedBytes)}
                  {job.totalBytes ? ` / ${formatBytes(job.totalBytes)}` : ""}
                </span>
                {job.speedBytesPerSec !== null && (
                  <span>
                    {strings.queue.speed}: {formatBytes(job.speedBytesPerSec)}/s
                  </span>
                )}
                {job.etaSeconds !== null && (
                  <span>
                    {strings.queue.eta}: {formatDuration(job.etaSeconds)}
                  </span>
                )}
              </div>

              {job.outputPath && !job.error && (
                <div className="alert" role="status" style={{ marginTop: 10 }}>
                  <span className="alert-icon" aria-hidden="true">✓</span>
                  <div className="alert-body">
                    <span className="alert-title">{strings.queue.completedTitle}</span>
                    <span>
                      {strings.queue.savedTo}{" "}
                      <span className="meta-mono">{job.outputPath}</span>
                    </span>
                  </div>
                </div>
              )}

              {job.warnings.map((w, idx) => (
                <div key={idx} className="alert" role="status" style={{ marginTop: 8 }}>
                  <span className="alert-icon" aria-hidden="true">!</span>
                  <div className="alert-body">
                    <span className="alert-title">{strings.queue.warningTitle}</span>
                    <span>{w}</span>
                  </div>
                </div>
              ))}

              {job.error && (
                <div className="alert" role="alert" style={{ marginTop: 10 }}>
                  <span className="alert-icon" aria-hidden="true">×</span>
                  <div className="alert-body">
                    <span className="alert-title">{strings.queue.errorTitle}</span>
                    <span>{job.error}</span>
                  </div>
                </div>
              )}
            </article>
          );
        })}
      </div>
    </section>
  );
}
