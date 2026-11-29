import { Check, Layers, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { Link } from "react-router";
import { GENERAL_PRESETS } from "../lib/types";
import { useStore } from "../state/store";
import { motionSpec } from "../theme/tokens";
import { Segmented, cx } from "./ui";

const rise = {
  initial: { opacity: 0, y: motionSpec.rise.y },
  animate: { opacity: 1, y: 0 },
  exit: { opacity: 0, y: motionSpec.rise.y },
  transition: motionSpec.rise,
};

/** Factory general presets; the applied one is shown in accent. */
export function GeneralPresetPicker({ size = "md" }: { size?: "sm" | "md" }) {
  const s = useStore();
  const applied = s.mixer.appliedPreset?.kind === "General" ? s.mixer.appliedPreset.preset : null;
  return <Segmented label="General preset" size={size} value={applied} options={GENERAL_PRESETS} onChange={s.applyGeneralPreset} />;
}

/** Chip for the detected game's per-game preset. Dismissible and switchable. */
export function GamePresetChip() {
  const s = useStore();
  const ag = s.activeGame;
  const visible = !!ag && s.ui.chipDismissedFor !== ag.game.id;
  const forGame = ag ? s.gamePresets.filter((p) => p.gameId === ag.game.id) : [];
  const appliedId = s.mixer.appliedPreset?.kind === "Game" ? s.mixer.appliedPreset.presetId : null;
  const current = ag?.preset ?? null;
  const isApplied = !!current && current.id === appliedId;
  const suggestion = forGame.find((p) => p.source === "Factory") ?? forGame[0];

  return (
    <AnimatePresence initial={false}>
      {visible && ag && (
        <motion.div
          key={ag.game.id}
          {...rise}
          role="status"
          className={cx(
            "flex h-8 items-center gap-2 rounded-full border pr-1 pl-3 text-xs",
            isApplied ? "border-accent/40 bg-accent/[0.06]" : "border-border/60 bg-surface",
          )}
        >
          <span className={cx("size-1.5 rounded-full", isApplied ? "bg-accent" : "bg-muted")} aria-hidden />
          <span className="font-medium">{ag.game.name}</span>
          <span className="text-muted">·</span>
          {forGame.length === 0 ? (
            <span className="text-muted">No preset for this game</span>
          ) : (
            <>
              <label className="sr-only" htmlFor="game-preset-chip">
                Per-game preset
              </label>
              <select
                id="game-preset-chip"
                value={isApplied ? current!.id : ""}
                onChange={(e) => e.target.value && s.applyGamePreset(e.target.value)}
                className={cx(
                  "h-6 cursor-pointer appearance-none rounded bg-transparent px-1 text-xs outline-none hover:bg-surface-2 focus-visible:bg-surface-2",
                  isApplied ? "text-accent" : "text-muted",
                )}
              >
                {!isApplied && <option value="">Preset not applied</option>}
                {forGame.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                    {p.source === "User" ? " (yours)" : ""}
                  </option>
                ))}
              </select>
              {isApplied ? (
                <span className="flex items-center gap-1 font-mono text-[10px] text-accent/80 uppercase">
                  <Check className="size-3" />
                  {ag.autoApplied ? "auto" : "applied"}
                </span>
              ) : (
                suggestion && (
                  <button
                    type="button"
                    onClick={() => s.applyGamePreset(suggestion.id)}
                    className="h-6 rounded-full border border-accent/40 px-2 text-2xs font-medium text-accent transition-colors duration-100 hover:bg-accent/10"
                  >
                    Apply {suggestion.name}
                  </button>
                )
              )}
            </>
          )}
          <button
            type="button"
            aria-label="Dismiss game preset chip"
            onClick={s.dismissGameChip}
            className="ml-0.5 flex size-6 items-center justify-center rounded-full text-muted transition-colors duration-100 hover:bg-surface-2 hover:text-text"
          >
            <X className="size-3" />
          </button>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

/** Secondary status for an enabled Scene. Never required to read the page. */
export function SceneBadge() {
  const s = useStore();
  const active = s.scenes.enabled ? s.scenes.scenes.find((x) => x.id === s.scenes.active) : undefined;
  return (
    <AnimatePresence initial={false}>
      {active && (
        <motion.div key="scene" {...rise}>
          <Link
            to="/scenes"
            title={`Scene overrides: ${active.overrides.join(", ") || "nothing"}`}
            className="flex h-6 items-center gap-1.5 rounded-md border border-border/60 px-2 text-2xs text-muted transition-colors duration-100 hover:border-muted/50 hover:text-text"
          >
            <Layers className="size-3" />
            Scene
            <span className="text-text">{active.name}</span>
          </Link>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
