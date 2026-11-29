import { Circle, FlaskConical, Minus, Square, X } from "lucide-react";
import { useStore } from "../state/store";
import { Kbd, cx } from "./ui";

/**
 * Custom title bar (Tauri `decorations: false`). `data-tauri-drag-region`
 * makes it draggable once the shell exists; window buttons are mocked:
 * minimize/close send Serra to the (mock) tray.
 */
export function TitleBar() {
  const s = useStore();
  const b = s.buffer;
  const winBtn = "no-drag flex h-full w-11 items-center justify-center text-muted transition-colors duration-100 hover:bg-surface-2 hover:text-text";
  return (
    <header data-tauri-drag-region className="drag-region flex h-9 shrink-0 items-center border-b border-border/60 bg-surface pl-3">
      <div className="flex items-center gap-2" data-tauri-drag-region>
        <svg viewBox="0 0 32 32" className="size-4" aria-hidden>
          <path d="M5 23l7-10 4 5 3-4 8 9" className="fill-none stroke-accent" strokeWidth="2.6" strokeLinejoin="round" strokeLinecap="round" />
        </svg>
        <span className="text-xs font-semibold tracking-[0.18em] text-text/90 uppercase">Serra</span>
      </div>

      <div className="flex-1" data-tauri-drag-region />

      <div className="no-drag flex items-center gap-2 pr-2">
        <span className="flex items-center gap-1.5 text-2xs text-muted" title={b.armed ? "Replay buffer armed" : "Replay buffer off"}>
          <Circle className={cx("size-2", b.armed ? "fill-clip text-clip" : "text-muted")} />
          {b.armed ? "Buffer" : "Buffer off"}
          {b.armed && <Kbd className="h-4 px-1 text-[10px]">{b.hotkey}</Kbd>}
        </span>
        <button
          type="button"
          onClick={() => s.setDevPanel(!s.ui.devPanel)}
          aria-pressed={s.ui.devPanel}
          title="Mock controls (`)"
          className={cx(
            "flex h-6 items-center gap-1 rounded-md px-1.5 text-2xs transition-colors duration-100",
            s.ui.devPanel ? "bg-surface-2 text-text" : "text-muted hover:text-text",
          )}
        >
          <FlaskConical className="size-3" /> Mock
        </button>
      </div>

      <div className="flex h-full">
        <button type="button" aria-label="Minimize to tray" className={winBtn} onClick={() => s.setMinimized(true)}>
          <Minus className="size-3.5" />
        </button>
        <button type="button" aria-label="Maximize" className={winBtn}>
          <Square className="size-3" />
        </button>
        <button
          type="button"
          aria-label="Close to tray"
          className={cx(winBtn, "hover:bg-danger/80 hover:text-bg")}
          onClick={() => s.setMinimized(true)}
        >
          <X className="size-3.5" />
        </button>
      </div>
    </header>
  );
}
