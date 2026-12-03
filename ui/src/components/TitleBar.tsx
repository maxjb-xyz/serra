import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Ban, Check, ChevronDown, Gamepad2, Minus, Square, X } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useStore } from "../state/store";

export const NO_GAME = "No game";

function shellWindow(action: "minimize" | "toggleMaximize" | "close") {
  if (!isTauri()) return;
  void getCurrentWindow()[action]().catch((error) => console.error(`[serra] window ${action} failed`, error));
}

export function TitleBar() {
  const store = useStore();
  const activeScene = store.scenes.scenes.find((scene) => scene.id === store.scenes.active);
  const active = activeScene?.name ?? NO_GAME;
  const select = (name: string) => {
    if (name === NO_GAME) store.setActiveScene(null);
    else store.setActiveScene(store.scenes.scenes.find((scene) => scene.name === name)?.id ?? null);
  };

  return (
    <header data-tauri-drag-region className="drag-region relative z-20 grid h-[52px] shrink-0 grid-cols-[1fr_auto_1fr] items-center gap-4 border-b border-white/7 bg-black/70 pr-2 pl-5 backdrop-blur-md">
      <div className="flex items-center gap-2.5" data-tauri-drag-region>
        <svg width="20" height="20" viewBox="0 0 22 22" aria-hidden="true">
          <path d="M2 16 L7 7 L11 12 L15 5 L20 16" fill="none" stroke="var(--accent)" strokeWidth="2" strokeLinejoin="round" strokeLinecap="round" />
        </svg>
        <span className="text-[13px] font-semibold tracking-[.3em]">SERRA</span>
      </div>
      <SceneSwitcher scenes={store.scenes.scenes.map((scene) => scene.name)} active={active} onSelect={select} enabled={store.scenes.enabled} onToggle={() => store.toggleScenes(!store.scenes.enabled)} />
      <div className="no-drag flex justify-end gap-0.5">
        <WinBtn label="Minimize" onClick={() => shellWindow("minimize")}><Minus size={14} /></WinBtn>
        <WinBtn label="Maximize" onClick={() => shellWindow("toggleMaximize")}><Square size={12} /></WinBtn>
        <WinBtn label="Close" onClick={() => shellWindow("close")}><X size={14} /></WinBtn>
      </div>
    </header>
  );
}

function WinBtn({ label, onClick, children }: { label: string; onClick: () => void; children: ReactNode }) {
  return <button type="button" aria-label={label} onClick={onClick} className="grid h-9 w-11 place-items-center rounded-lg text-fg-muted hover:bg-white/6 focus-visible:ring-2 focus-visible:ring-accent">{children}</button>;
}

function SceneSwitcher({ scenes, active, onSelect, enabled, onToggle }: { scenes: string[]; active: string; onSelect: (scene: string) => void; enabled: boolean; onToggle: () => void }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const onDoc = (event: MouseEvent) => { if (!box.current?.contains(event.target as Node)) setOpen(false); };
    const onKey = (event: KeyboardEvent) => { if (event.key === "Escape") setOpen(false); };
    document.addEventListener("mousedown", onDoc);
    document.addEventListener("keydown", onKey);
    return () => { document.removeEventListener("mousedown", onDoc); document.removeEventListener("keydown", onKey); };
  }, [open]);
  const all = [...scenes.filter((scene) => scene !== NO_GAME), NO_GAME];
  const SceneIcon = ({ scene, size }: { scene: string; size: number }) => scene === NO_GAME ? <Ban size={size} /> : <Gamepad2 size={size} />;
  return (
    <div ref={box} className="no-drag relative">
      <button type="button" aria-haspopup="listbox" aria-expanded={open} onClick={() => setOpen(!open)} className="flex h-[34px] items-center gap-2.5 rounded-[9px] border border-white/10 bg-white/3 pr-2.5 pl-2 hover:bg-white/6 focus-visible:ring-2 focus-visible:ring-accent">
        <span className={`grid size-[22px] place-items-center rounded-md ${active === NO_GAME ? "bg-white/6 text-fg-muted" : "bg-accent-soft text-accent"}`}><SceneIcon scene={active} size={14} /></span>
        <span className={`text-[13px] font-medium ${enabled ? "" : "text-fg-muted"}`}>{active}</span>{!enabled && <span className="font-mono text-[10px] tracking-wider text-fg-subtle uppercase">off</span>}<ChevronDown size={14} className="text-fg-muted" />
      </button>
      {open && <div role="listbox" aria-label="Game scene" className="absolute top-[42px] left-1/2 w-[260px] -translate-x-1/2 rounded-xl border border-white/10 bg-popover p-1.5 shadow-[0_20px_50px_rgba(0,0,0,.7)]">
        {all.map((scene) => {
          const selected = scene === active;
          return <button key={scene} type="button" role="option" aria-selected={selected} onClick={() => { onSelect(scene); setOpen(false); }} className={`flex h-10 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] hover:bg-white/5 focus-visible:ring-2 focus-visible:ring-accent ${selected ? "bg-accent-soft" : ""}`}>
            <span className={scene === NO_GAME ? "text-fg-muted" : "text-accent"}><SceneIcon scene={scene} size={16} /></span><span className="flex-1">{scene}</span>{selected && <Check size={14} className="text-accent" />}
          </button>;
        })}
        <div className="mt-1 flex items-center gap-2 border-t border-white/8 px-2.5 pt-2 pb-1 text-xs text-fg-muted"><span className="flex-1">{enabled ? "Scenes apply their saved settings" : "Scenes are off: picking one only marks it"}</span><button type="button" onClick={onToggle} className="rounded-md border border-white/10 px-2 py-1 font-mono text-[11px] text-fg hover:border-accent-line focus-visible:ring-2 focus-visible:ring-accent">{enabled ? "[turn off]" : "[turn on]"}</button></div>
      </div>}
    </div>
  );
}
