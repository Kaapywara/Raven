import type { AppStrings } from "../i18n";
import { RavenMascot } from "./RavenMascot";

export type BlockedReactionKind = "disgust" | "angry" | "refuse";

const MOTION_CLASS: Record<BlockedReactionKind, string> = {
  disgust: "raven-reaction-disgust",
  angry: "raven-reaction-angry",
  refuse: "raven-reaction-refuse",
};

export function pickRandomBlockedReaction(): BlockedReactionKind {
  const kinds: BlockedReactionKind[] = ["disgust", "angry", "refuse"];
  return kinds[Math.floor(Math.random() * kinds.length)];
}

interface ContentBlockedCardProps {
  strings: AppStrings;
  reaction: BlockedReactionKind;
  animationsEnabled: boolean;
  onDismiss: () => void;
}

export function ContentBlockedCard({
  strings,
  reaction,
  animationsEnabled,
  onDismiss,
}: ContentBlockedCardProps) {
  const quote = strings.contentPolicy.reactions[reaction];

  return (
    <section
      className="ink-card hero-stage"
      role="alert"
      aria-live="assertive"
      aria-label={strings.contentPolicy.blockedSubtitle}
    >
      <div className={animationsEnabled ? MOTION_CLASS[reaction] : ""}>
        <div className="boil-ink">
          <RavenMascot pose={reaction} size={184} decorative={false} />
        </div>
      </div>

      <h2 className="empty-title blocked-quote">“{quote}”</h2>
      <p className="empty-body">{strings.contentPolicy.blockedSubtitle}</p>

      <div>
        <button type="button" className="btn btn-subtle" onClick={onDismiss}>
          <span className="btn-label">{strings.contentPolicy.dismiss}</span>
        </button>
      </div>
    </section>
  );
}
