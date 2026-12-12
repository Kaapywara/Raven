export type BoilIntensity = "off" | "subtle" | "balanced" | "expressive";

interface BoilingFilterDefsProps {
  intensity: BoilIntensity;
}

const SCALE_PRESETS: Record<
  Exclude<BoilIntensity, "off">,
  { art: number; frame: number }
> = {
  subtle: { art: 0.95, frame: 0.72 },
  balanced: { art: 1.45, frame: 1.15 },
  expressive: { art: 1.95, frame: 1.65 },
};

const SEEDS_ART = [3, 17, 31, 47] as const;
const SEEDS_FRAME = [5, 23, 41, 61] as const;

/**
 * Global 4-frame SVG displacement filter bank running at 10 FPS (within 8–12 FPS)
 * with configurable intensity (subtle / balanced / expressive) and zero layout shift.
 * Applied strictly to artwork, borders, dividers, tracks, and icons — never text.
 */
export function BoilingFilterDefs({ intensity }: BoilingFilterDefsProps) {
  if (intensity === "off") return null;
  const scales = SCALE_PRESETS[intensity];

  return (
    <svg
      aria-hidden="true"
      focusable="false"
      width="0"
      height="0"
      style={{ position: "absolute", width: 0, height: 0, overflow: "hidden" }}
    >
      <defs>
        {SEEDS_ART.map((seed, idx) => (
          <filter
            key={`art-${idx}`}
            id={`raven-boil-art-${idx + 1}`}
            x="-6%"
            y="-6%"
            width="112%"
            height="112%"
          >
            <feTurbulence
              type="fractalNoise"
              baseFrequency={0.02 + idx * 0.0015}
              numOctaves={2}
              seed={seed}
              result="n"
            />
            <feDisplacementMap
              in="SourceGraphic"
              in2="n"
              scale={scales.art}
              xChannelSelector="R"
              yChannelSelector="G"
            />
          </filter>
        ))}

        {SEEDS_FRAME.map((seed, idx) => (
          <filter
            key={`frame-${idx}`}
            id={`raven-boil-frame-${idx + 1}`}
            x="-4%"
            y="-6%"
            width="108%"
            height="112%"
          >
            <feTurbulence
              type="fractalNoise"
              baseFrequency={0.017 + idx * 0.0012}
              numOctaves={2}
              seed={seed}
              result="n"
            />
            <feDisplacementMap
              in="SourceGraphic"
              in2="n"
              scale={scales.frame}
              xChannelSelector="R"
              yChannelSelector="G"
            />
          </filter>
        ))}
      </defs>
    </svg>
  );
}
