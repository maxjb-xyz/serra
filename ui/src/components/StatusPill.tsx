import { Circle } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { timecode } from "../lib/format";
import { useStore } from "../state/store";
import { motionSpec } from "../theme/tokens";
import { useReduceMotion } from "../lib/useReduceMotion";
import { Kbd } from "./ui";

/**
 * Mock of the optional slim tray pill: buffer state + clip toast.
 * Fade + 4px rise, never modal, never steals focus.
 */
export function StatusPill() {
  const s = useStore();
  const [toast, setToast] = useState(false);
  const first = useRef(s.ui.clipFlashEpoch);
  const reduce = useReduceMotion();

  useEffect(() => {
    if (s.ui.clipFlashEpoch === first.current) return;
    setToast(true);
    const t = setTimeout(() => setToast(false), 2600);
    return () => clearTimeout(t);
  }, [s.ui.clipFlashEpoch]);

  const visible = s.ui.minimized || (toast && s.settings.showTrayPill);
  const clip = s.clips.find((c) => c.id === s.ui.lastSavedClipId);
  const b = s.buffer;

  return (
    <AnimatePresence>
      {visible && (
        <motion.button
          type="button"
          tabIndex={s.ui.minimized ? 0 : -1}
          onClick={() => s.ui.minimized && s.setMinimized(false)}
          initial={{ opacity: 0, y: motionSpec.rise.y }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: motionSpec.rise.y }}
          transition={motionSpec.rise}
          aria-live="polite"
          title={s.ui.minimized ? "Restore Serra" : undefined}
          className="fixed right-4 bottom-4 z-50 flex h-8 items-center gap-2 overflow-hidden rounded-full border border-border/60 bg-surface/95 pr-2 pl-3 text-2xs shadow-[0_8px_24px_-12px_var(--color-bg)] backdrop-blur"
        >
          {toast && !reduce && (
            <motion.span
              key={s.ui.clipFlashEpoch}
              aria-hidden
              className="pointer-events-none absolute inset-0 bg-clip/25"
              initial={{ opacity: 1 }}
              animate={{ opacity: 0 }}
              transition={{ duration: 0.6, ease: motionSpec.apply.ease }}
            />
          )}
          <Circle className={b.armed ? "size-2 fill-clip text-clip" : "size-2 text-muted"} />
          {toast && clip ? (
            <span className="relative">
              <span className="text-clip">Clip saved</span>{" "}
              <span className="font-mono text-muted tabular">{timecode(clip.durationMs)}</span>
            </span>
          ) : (
            <span className="relative text-muted">
              {b.armed ? (
                <>
                  Buffer <span className="font-mono text-text tabular">{b.lengthSecs}s</span>
                </>
              ) : (
                "Buffer off"
              )}
            </span>
          )}
          <Kbd className="relative h-4 px-1 text-[10px]">{b.hotkey}</Kbd>
        </motion.button>
      )}
    </AnimatePresence>
  );
}
