import { useEffect, useState } from "react";
import ravenAngryDark from "../assets/raven/raven-angry-dark.png";
import ravenAngryLight from "../assets/raven/raven-angry-light.png";
import ravenDisgustDark from "../assets/raven/raven-disgust-dark.png";
import ravenDisgustLight from "../assets/raven/raven-disgust-light.png";
import ravenFlyingDark from "../assets/raven/raven-flying-dark.png";
import ravenFlyingLight from "../assets/raven/raven-flying-light.png";
import ravenPeckingDark from "../assets/raven/raven-pecking-dark.png";
import ravenPeckingLight from "../assets/raven/raven-pecking-light.png";
import ravenPerchedDark from "../assets/raven/raven-perched-dark.png";
import ravenPerchedLight from "../assets/raven/raven-perched-light.png";
import ravenRefuseDark from "../assets/raven/raven-refuse-dark.png";
import ravenRefuseLight from "../assets/raven/raven-refuse-light.png";

export type RavenPose =
  | "perched"
  | "flying"
  | "pecking"
  | "disgust"
  | "angry"
  | "refuse";

type IdleGesture = "none" | "blink" | "tilt-left" | "tilt-right" | "peck";

interface RavenMascotProps {
  pose?: RavenPose;
  size?: number;
  className?: string;
  decorative?: boolean;
  enableIdle?: boolean;
  idlePaused?: boolean;
}

const POSE_ASSETS: Record<RavenPose, { light: string; dark: string; alt: string }> = {
  perched: {
    light: ravenPerchedLight,
    dark: ravenPerchedDark,
    alt: "Ilustração em nanquim do corvo Raven pousado",
  },
  flying: {
    light: ravenFlyingLight,
    dark: ravenFlyingDark,
    alt: "Ilustração em nanquim do corvo Raven em voo",
  },
  pecking: {
    light: ravenPeckingLight,
    dark: ravenPeckingDark,
    alt: "Ilustração em nanquim do corvo Raven bicando",
  },
  disgust: {
    light: ravenDisgustLight,
    dark: ravenDisgustDark,
    alt: "Ilustração em nanquim do corvo Raven recuando com nojo",
  },
  angry: {
    light: ravenAngryLight,
    dark: ravenAngryDark,
    alt: "Ilustração em nanquim do corvo Raven indignado com penas arrepiadas",
  },
  refuse: {
    light: ravenRefuseLight,
    dark: ravenRefuseDark,
    alt: "Ilustração em nanquim do corvo Raven virado de costas recusando",
  },
};

function randomBetween(minMs: number, maxMs: number): number {
  return Math.round(minMs + Math.random() * (maxMs - minMs));
}

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

export function RavenMascot({
  pose = "perched",
  size = 76,
  className = "",
  decorative = true,
  enableIdle = false,
  idlePaused = false,
}: RavenMascotProps) {
  const [gesture, setGesture] = useState<IdleGesture>("none");
  const [reducedMotion, setReducedMotion] = useState<boolean>(() => prefersReducedMotion());

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
      return;
    }
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onChange = (e: MediaQueryListEvent) => setReducedMotion(e.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    if (!enableIdle || idlePaused || pose !== "perched" || reducedMotion) {
      setGesture("none");
      return;
    }

    let waitTimer: number | null = null;
    let resetTimer: number | null = null;
    let lastGesture: IdleGesture = "none";
    let cancelled = false;

    const pickNextGesture = (): { kind: IdleGesture; duration: number; delay: number } => {
      const roll = Math.random();
      if (roll < 0.5 && lastGesture !== "blink") {
        return { kind: "blink", duration: randomBetween(130, 175), delay: randomBetween(3400, 6800) };
      }
      if (roll < 0.8) {
        const tilt: IdleGesture =
          lastGesture === "tilt-left"
            ? "tilt-right"
            : lastGesture === "tilt-right"
              ? "tilt-left"
              : Math.random() < 0.5
                ? "tilt-left"
                : "tilt-right";
        return { kind: tilt, duration: randomBetween(750, 1050), delay: randomBetween(4500, 8500) };
      }
      return { kind: "peck", duration: randomBetween(520, 720), delay: randomBetween(5500, 10000) };
    };

    const scheduleNext = (initial = false) => {
      if (cancelled) return;
      const next = pickNextGesture();
      const delay = initial ? randomBetween(1800, 3400) : next.delay;

      waitTimer = window.setTimeout(() => {
        if (cancelled || document.hidden) {
          scheduleNext(false);
          return;
        }
        lastGesture = next.kind;
        setGesture(next.kind);

        resetTimer = window.setTimeout(() => {
          if (!cancelled) {
            setGesture("none");
            scheduleNext(false);
          }
        }, next.duration);
      }, delay);
    };

    const onVisibilityChange = () => {
      if (document.hidden) setGesture("none");
    };

    document.addEventListener("visibilitychange", onVisibilityChange);
    scheduleNext(true);

    return () => {
      cancelled = true;
      document.removeEventListener("visibilitychange", onVisibilityChange);
      if (waitTimer !== null) window.clearTimeout(waitTimer);
      if (resetTimer !== null) window.clearTimeout(resetTimer);
    };
  }, [enableIdle, idlePaused, pose, reducedMotion]);

  const activePose: RavenPose = gesture === "peck" && pose === "perched" ? "pecking" : pose;
  const asset = POSE_ASSETS[activePose];

  const gestureClass =
    gesture === "tilt-left"
      ? "raven-gesture-tilt-left"
      : gesture === "tilt-right"
        ? "raven-gesture-tilt-right"
        : gesture === "peck"
          ? "raven-gesture-peck"
          : "";

  return (
    <span className={`raven-art-frame ${className}`.trim()} style={{ width: size, height: size }}>
      <span
        className={`raven-gesture-layer ${gestureClass}`.trim()}
        style={{ width: size, height: size }}
      >
        <img
          src={asset.light}
          alt={decorative ? "" : asset.alt}
          aria-hidden={decorative ? "true" : undefined}
          width={size}
          height={size}
          className="raven-art-img raven-art-light"
          draggable={false}
        />
        <img
          src={asset.dark}
          alt={decorative ? "" : asset.alt}
          aria-hidden={decorative ? "true" : undefined}
          width={size}
          height={size}
          className="raven-art-img raven-art-dark"
          draggable={false}
        />
        {activePose === "perched" && enableIdle && (
          <span
            aria-hidden="true"
            className={`raven-eyelid-blink ${gesture === "blink" ? "is-blinking" : ""}`}
          />
        )}
      </span>
    </span>
  );
}
