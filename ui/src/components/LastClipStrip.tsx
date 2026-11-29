import { Circle, Download, FolderOpen, Play } from "lucide-react";
import { AnimatePresence, motion, useAnimate } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import * as api from "../lib/api";
import { timeAgo, timecode } from "../lib/format";
import type { Clip, ExportFormat } from "../lib/types";
import { useReduceMotion } from "../lib/useReduceMotion";
import { useStore } from "../state/store";
import { motionSpec } from "../theme/tokens";
import { ClipThumb } from "./ClipThumb";
import { Button, Card, CardHeader, IconButton, Kbd, cx } from "./ui";

/** One-shot flash on clip save, then stillness. */
export function useClipFlash<T extends HTMLElement>() {
  const { ui } = useStore();
  const reduce = useReduceMotion();
  const [scope, animate] = useAnimate<T>();
  const first = useRef(ui.clipFlashEpoch);
  useEffect(() => {
    if (ui.clipFlashEpoch === first.current || reduce || !scope.current) return;
    const ctl = animate(scope.current, { opacity: [0.55, 0] }, { duration: 0.6, ease: [0.16, 1, 0.3, 1] });
    return () => ctl.stop();
  }, [ui.clipFlashEpoch]);
  return scope;
}

export function ClipActions({ clip, compact }: { clip: Clip; compact?: boolean }) {
  const [status, setStatus] = useState<string | null>(null);
  const doExport = async (f: ExportFormat) => {
    setStatus(`Exporting ${f.toLowerCase()}…`);
    const path = await api.exportClip(clip.id, f);
    setStatus(`Saved ${path.split("\\").pop()}`);
    setTimeout(() => setStatus(null), 2400);
  };
  return (
    <div className="flex items-center gap-1">
      <Button size="sm" onClick={() => api.openClip(clip.id)}>
        <Play className="size-3" /> Open
      </Button>
      <Button size="sm" onClick={() => doExport("Mp4")} title="Export as MP4">
        <Download className="size-3" /> MP4
      </Button>
      {!compact && (
        <Button size="sm" onClick={() => doExport("Webm")} title="Export as WebM">
          WebM
        </Button>
      )}
      <IconButton label="Show in folder" onClick={() => api.openClip(clip.id, true)} className="size-6">
        <FolderOpen className="size-3" />
      </IconButton>
      <span aria-live="polite" className="ml-1 truncate text-2xs text-muted">
        {status}
      </span>
    </div>
  );
}

export function LastClipStrip() {
  const s = useStore();
  const flash = useClipFlash<HTMLDivElement>();
  const reduce = useReduceMotion();
  const last = s.clips[0];
  const recent = s.clips.slice(0, 4);
  const b = s.buffer;

  return (
    <Card className="relative overflow-hidden">
      <div ref={flash} aria-hidden className="pointer-events-none absolute inset-0 bg-clip/15 opacity-0" />
      <CardHeader
        title="Last clip"
        actions={
          <>
            <span className="flex items-center gap-1.5 text-2xs text-muted" title={b.armed ? "Replay buffer armed" : "Replay buffer off"}>
              <Circle className={cx("size-2", b.armed ? "fill-clip text-clip" : "text-muted")} />
              <span className="font-mono tabular">
                {b.armed ? `${String(b.filledSecs).padStart(2, "0")}/${b.lengthSecs}s` : "buffer off"}
              </span>
            </span>
            <Button size="sm" variant="clip" disabled={!b.armed} onClick={() => s.saveClip("Hotkey")}>
              Save clip <Kbd className="h-4 border-clip/30 bg-transparent px-1 text-[10px] text-clip/80">{b.hotkey}</Kbd>
            </Button>
          </>
        }
      />
      <div className="flex items-center gap-4 p-3.5">
        {last ? (
          <>
            <motion.div
              key={last.id}
              className="w-32 shrink-0"
              initial={reduce || s.ui.lastSavedClipId !== last.id ? false : { opacity: 0, x: -14 }}
              animate={{ opacity: 1, x: 0 }}
              transition={motionSpec.apply}
            >
              <ClipThumb seed={last.thumbSeed} label={`Thumbnail: ${last.title}`} />
            </motion.div>
            <div className="min-w-0 flex-1 space-y-1">
              <div className="flex items-baseline gap-2">
                <span className="truncate text-sm font-medium">{last.title}</span>
                <span className="font-mono text-xs text-clip tabular">{timecode(last.durationMs)}</span>
              </div>
              <div className="truncate text-2xs text-muted">
                {[last.game ?? "Desktop", timeAgo(last.createdAt), last.trigger === "AudioPeak" ? "auto · audio peak" : null]
                  .filter(Boolean)
                  .join(" · ")}
              </div>
              <div className="pt-1.5">
                <ClipActions clip={last} compact />
              </div>
            </div>
          </>
        ) : (
          <div className="flex-1 text-xs text-muted">No clips yet. Press {b.hotkey} to save the last {b.lengthSecs}s.</div>
        )}

        <div className="hidden shrink-0 items-center gap-1.5 border-l border-border/60 pl-4 xl:flex">
          <ul className="flex gap-1.5" aria-label="Recent clips">
            <AnimatePresence initial={false} mode="popLayout">
              {recent.slice(1).map((c) => (
                <motion.li
                  key={c.id}
                  layout={!reduce}
                  initial={reduce ? false : { opacity: 0, x: -14 }}
                  animate={{ opacity: 1, x: 0 }}
                  exit={{ opacity: 0 }}
                  transition={motionSpec.apply}
                >
                  <Link to="/clips" title={c.title}>
                    <ClipThumb seed={c.thumbSeed} className="w-16 transition-colors duration-100 hover:border-muted/60" />
                  </Link>
                </motion.li>
              ))}
            </AnimatePresence>
          </ul>
          <Link to="/clips" className="px-1 text-2xs text-muted hover:text-text">
            All {s.clips.length}
          </Link>
        </div>
      </div>
    </Card>
  );
}
