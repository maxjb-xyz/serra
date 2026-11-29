import { CHANNELS } from "../lib/types";
import type { Channel } from "../lib/types";
import { useApplyFade } from "../lib/useApplyFade";
import { useStore } from "../state/store";
import { ChannelStrip } from "./ChannelStrip";
import { cx } from "./ui";

export function Mixer({
  variant = "compact",
  selected,
  onSelect,
  className,
}: {
  variant?: "compact" | "full";
  selected?: Channel;
  onSelect?: (c: Channel) => void;
  className?: string;
}) {
  const { ui } = useStore();
  const scope = useApplyFade<HTMLDivElement>(ui.applyEpoch, ui.applyTouchedSound);
  return (
    <div
      ref={scope}
      className={cx(
        "grid grid-cols-5",
        variant === "compact" ? "divide-x divide-border/60" : "gap-1.5 p-1.5",
        className,
      )}
    >
      {CHANNELS.map((c) => (
        <ChannelStrip key={c} channel={c} variant={variant} selected={selected === c} onSelect={() => onSelect?.(c)} />
      ))}
    </div>
  );
}
