import { Clapperboard, Gamepad2, Mouse, Plus, Volume2, type LucideIcon } from "lucide-react";
import { useState } from "react";
import { PageTitle } from "../components/AppShell";
import { Button, Panel, Toggle } from "../components/ui";
import type { Pillar, Scene } from "../lib/types";
import { useStore } from "../state/store";

const PILLARS: { id: Pillar; Icon: LucideIcon; description: string }[] = [
  { id: "Sound", Icon: Volume2, description: "Levels, mutes, EQ, and spatial" },
  { id: "Clips", Icon: Clapperboard, description: "Replay buffer, length, and encoder" },
  { id: "Devices", Icon: Mouse, description: "DPI, polling rate, sidetone, and lighting" },
];
export function Scenes() {
  const store = useStore();
  const [selectedId, setSelectedId] = useState(store.scenes.active ?? store.scenes.scenes[0]?.id ?? "");
  const selected = store.scenes.scenes.find((scene) => scene.id === selectedId) ?? store.scenes.scenes[0];
  const [naming, setNaming] = useState<string | null>(null);
  const create = () => { const name = naming?.trim(); if (name) store.createScene(name); setNaming(null); };
  return <><PageTitle right={<div className="flex items-center gap-4"><span className="flex items-center gap-2 text-xs text-fg-muted">Scenes <Toggle checked={store.scenes.enabled} onChange={(value) => store.toggleScenes(value)} label="Scenes on" /></span>{naming === null ? <Button variant="accent" className="h-9 px-3" onClick={() => setNaming("")}><Plus size={15} />New scene</Button> : <form className="flex items-center gap-2" onSubmit={(event) => { event.preventDefault(); create(); }}><input autoFocus value={naming} onChange={(event) => setNaming(event.target.value)} onKeyDown={(event) => { if (event.key === "Escape") setNaming(null); }} placeholder="Scene name" aria-label="New scene name" className="h-9 w-48 rounded-lg border border-accent-line bg-input px-3 text-[13px] text-fg outline-none" /><Button variant="accent" className="h-9 px-3" type="submit" disabled={!naming.trim()}>Create</Button></form>}</div>}>Scenes</PageTitle>
  {!store.scenes.enabled && <p className="-mt-2 mb-4 text-xs text-fg-muted">Scenes are off, so switching one only marks it active. Turn scenes on to apply their saved settings and to switch automatically when a bound game starts.</p>}<div className="grid grid-cols-[320px_minmax(0,1fr)] gap-5">
    <Panel className="overflow-hidden">{store.scenes.scenes.map((scene) => { const active = scene.id === selected?.id; const pillars = scene.overrides.join(", ") || "No overrides"; return <button key={scene.id} type="button" onClick={() => setSelectedId(scene.id)} aria-pressed={active} className={`flex w-full items-start gap-3 border-b border-white/6 p-4 text-left focus-visible:ring-2 focus-visible:ring-accent ${active ? "bg-accent-soft" : "hover:bg-white/4"}`}><span className={`grid size-9 place-items-center rounded-lg ${active ? "bg-accent-soft text-accent" : "bg-white/5 text-fg-muted"}`}><Gamepad2 size={17} /></span><span className="min-w-0"><span className="block font-medium">{scene.name}</span><span className="block truncate text-xs text-fg-muted">{scene.id === "desktop" ? "When no game is running" : pillars}</span></span></button>; })}</Panel>
    {selected && <SceneDetail scene={selected} />}
  </div></>;
}
function SceneDetail({ scene }: { scene: Scene }) {
  const store = useStore();
  const games = scene.autoGames.map((id) => store.games.find((game) => game.id === id)?.name ?? id);
  const activation = games.length
    ? `Automatically applies for ${games.join(", ")}`
    : scene.id === "desktop"
      ? "Applies when no game is running"
      : "Manual scene";
  const saved = (pillar: Pillar) => scene.snapshots?.[pillar] !== undefined;
  const status = (pillar: Pillar) =>
    saved(pillar)
      ? "Saved settings apply with this scene."
      : pillar === "Sound" && scene.gamePresetId
        ? "Only the game preset applies. Save current settings to include levels and EQ."
        : "Nothing saved yet, so this stays as it is. Save current settings to include it.";
  const toggle = (pillar: Pillar, include: boolean) => store.updateScene(scene.id, { overrides: include ? [...scene.overrides, pillar] : scene.overrides.filter((item) => item !== pillar) });
  return <Panel className="overflow-hidden"><div className="panel-head"><div><h2 className="m-0 text-lg font-semibold">{scene.name}</h2><p className="m-0 text-xs text-fg-muted">{activation}</p></div><div className="flex gap-2">{!scene.builtin && <button type="button" onClick={() => store.deleteScene(scene.id)} className="rounded-lg border border-white/10 px-3 py-2 text-xs text-fg-muted hover:border-danger/50 hover:text-danger focus-visible:ring-2 focus-visible:ring-accent">Delete</button>}<button type="button" disabled={!scene.overrides.length} onClick={() => store.captureScene(scene.id)} title="Save the current settings of the included pillars into this scene" className="rounded-lg border border-white/10 px-3 py-2 text-xs text-fg-muted hover:text-fg focus-visible:ring-2 focus-visible:ring-accent disabled:opacity-40">Save current settings</button><button type="button" aria-pressed={store.scenes.active === scene.id} onClick={() => store.setActiveScene(scene.id)} className="rounded-lg border border-accent-line bg-accent-soft px-3 py-2 text-xs text-accent focus-visible:ring-2 focus-visible:ring-accent">{store.scenes.active === scene.id ? "Active" : "Set active"}</button></div></div>
    {scene.id !== "desktop" && <div className="border-b border-white/6 p-5"><SceneSelect label="Switch to this scene when playing" value={scene.autoGames[0] ?? ""} onChange={(value) => store.updateScene(scene.id, { autoGames: value ? [value] : [] })} options={[{ value: "", label: "Only when I pick it" }, ...store.games.map((game) => ({ value: game.id, label: game.name }))]} /></div>}
    <div>{PILLARS.map(({ id, Icon, description }) => { const included = scene.overrides.includes(id); return <div key={id} className={`grid grid-cols-[200px_1fr] gap-6 border-b border-white/6 p-5 transition-opacity ${included ? "" : "opacity-45"}`}><div className="flex items-start gap-3"><span className="grid size-9 place-items-center rounded-lg bg-white/5 text-fg-muted"><Icon size={17} /></span><span className="flex-1"><span className="block font-medium">{id}</span><span className="text-xs text-fg-muted">{description}</span></span><Toggle checked={included} onChange={(value) => toggle(id, value)} label={`Include ${id}`} /></div><div className="flex flex-col gap-3">{id === "Sound" && <SceneSelect label="Game preset" value={scene.gamePresetId ?? ""} onChange={(value) => store.updateScene(scene.id, { gamePresetId: value || null })} options={[{ value: "", label: "No game preset" }, ...store.gamePresets.map((preset) => ({ value: preset.id, label: preset.name }))]} />}{included && <p className={`m-0 text-xs ${saved(id) ? "text-fg-muted" : "text-fg-subtle"}`}>{status(id)}</p>}</div></div>; })}</div>
  </Panel>;
}
function SceneSelect({ label, value, options, onChange }: { label: string; value: string; options: { value: string; label: string }[]; onChange: (value: string) => void }) { return <label className="flex max-w-xs flex-col gap-1.5 text-[10px] uppercase tracking-wider text-fg-subtle">{label}<select value={value} onChange={(event) => onChange(event.target.value)} className="h-9 rounded-lg border border-white/10 bg-input pr-7 pl-2.5 text-xs normal-case tracking-normal text-fg">{options.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}</select></label>; }
