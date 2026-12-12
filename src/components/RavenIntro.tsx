import { useEffect, useRef, useState } from "react";
import type { AppStrings } from "../i18n";
import { RavenMascot, type RavenPose } from "./RavenMascot";

interface RavenIntroProps {
  strings: AppStrings;
  onComplete: () => void;
}

export function RavenIntro({ strings, onComplete }: RavenIntroProps) {
  const [pose, setPose] = useState<RavenPose>("flying");
  const dialogRef = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const prefersReduced =
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    if (prefersReduced) {
      onComplete();
      return;
    }

    const dialog = dialogRef.current;
    if (dialog && !dialog.open) {
      if (typeof dialog.showModal === "function") {
        dialog.showModal();
      } else {
        dialog.setAttribute("open", "");
      }
    }

    const timers = [
      window.setTimeout(() => setPose("perched"), 1300),
      window.setTimeout(() => setPose("pecking"), 1650),
      window.setTimeout(() => setPose("perched"), 1950),
      window.setTimeout(() => setPose("pecking"), 2150),
      window.setTimeout(() => setPose("perched"), 2480),
      window.setTimeout(onComplete, 2900),
    ];

    return () => {
      timers.forEach((id) => window.clearTimeout(id));
      if (dialog?.open && typeof dialog.close === "function") {
        dialog.close();
      }
    };
  }, [onComplete]);

  return (
    <dialog
      ref={dialogRef}
      className="intro-dialog"
      aria-label={strings.intro.ariaLabel}
      onCancel={(e) => {
        e.preventDefault();
        onComplete();
      }}
    >
      <div className="intro-content">
        <div className="intro-stage">
          <div className="raven-intro-bird">
            <div className="boil-ink">
              <RavenMascot pose={pose} size={224} />
            </div>
          </div>

          <div className="intro-wordmark-wrap">
            <svg
              className="intro-crumb-svg raven-intro-crumb"
              viewBox="0 0 28 20"
              aria-hidden="true"
            >
              <path
                d="M6 15 C4 10, 9 5, 16 6 C22 7, 24 12, 20 16 C15 18, 8 18, 6 15 Z"
                fill="var(--ink)"
              />
            </svg>

            <svg
              className="intro-splat-svg raven-intro-splat"
              viewBox="0 0 60 40"
              aria-hidden="true"
            >
              <circle cx="14" cy="24" r="3.6" fill="var(--ink)" />
              <circle cx="28" cy="14" r="2.8" fill="var(--ink)" />
              <circle cx="42" cy="20" r="2.2" fill="var(--ink)" />
              <path d="M22 28 L16 14 L26 22 Z" fill="var(--ink)" />
            </svg>

            <div className="raven-intro-wordmark">
              <p className="intro-wordmark">{strings.appName}</p>
            </div>
          </div>
        </div>

        <button type="button" className="btn btn-subtle" onClick={onComplete}>
          <span className="btn-label">{strings.intro.skip}</span>
        </button>
      </div>
    </dialog>
  );
}
