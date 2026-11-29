import { Download, FolderOpen, Save, Scissors } from "lucide-react";
import { useState } from "react";
import { PageTitle } from "../components/AppShell";
import { AsciiThumb } from "../components/AsciiThumb";
import { Button, IconButton, Kbd, Panel, Segmented, Toggle } from "../components/ui";
import * as api from "../lib/api";
import { bytes, timeAgo, timecode } from "../lib/format";
import { useStore } from "../state/store";

const LENGTHS = ["30 s", "60 s", "2 min"] as const;
export function Clips() {
  const store = useStore();
  const [game, setGame] = useState("All games");
  const games = Array.from(new Set(store.clips.map((clip) => clip.game ?? "Unknown game")));
  const shown = game === "All games" ? store.clips : store.clips.filter((clip) => (clip.game ?? "Unknown game") === game);
  const used = store.clips.reduce((sum, clip) => sum + clip.sizeBytes, 0);
  const length = store.buffer.lengthSecs === 30 ? "30 s" : store.buffer.lengthSecs === 120 ? "2 min" : "60 s";
  return <>
    <PageTitle right={<Button variant="clip" className="h-9 px-3" onClick={() => store.saveClip("Manual")}><Save size={15} />Save clip <Kbd>{store.buffer.hotkey}</Kbd></Button>}>Clips</PageTitle>
    <Panel className="p-5"><div className="grid grid-cols-[minmax(280px,1fr)_auto_auto_auto] items-center gap-6">
      <div className="flex items-center gap-3"><Toggle checked={store.buffer.armed} onChange={(armed) => store.setBuffer({ armed })} label="Replay buffer" tone="clip" /><div><div className="font-medium">Replay buffer</div><div className="text-xs text-fg-muted">{store.buffer.armed ? `Recording the last ${store.buffer.lengthSecs} s` : "Recording is off"} · {bytes(used)} used</div></div></div>
      <Field label="Length"><Segmented options={LENGTHS} value={length} onChange={(value) => store.setBuffer({ lengthSecs: value === "30 s" ? 30 : value === "2 min" ? 120 : 60 })} label="Replay length" /></Field>
      <Field label="Quality"><select disabled aria-label="Clip quality" className="h-9 rounded-lg border border-white/10 bg-input px-3 text-fg-muted"><option>1080p60</option></select></Field>
      <Field label="Audio"><select disabled aria-label="Clip audio" className="h-9 rounded-lg border border-white/10 bg-input px-3 text-fg-muted"><option>Game + Mic</option></select></Field>
    </div></Panel>
    <div className="flex flex-wrap gap-2"><Filter label="All games" count={store.clips.length} active={game === "All games"} onClick={() => setGame("All games")} />{games.map((name) => <Filter key={name} label={name} count={store.clips.filter((clip) => (clip.game ?? "Unknown game") === name).length} active={game === name} onClick={() => setGame(name)} />)}</div>
    <div className="grid grid-cols-4 gap-5">{shown.map((clip, index) => <article key={clip.id} className="group panel overflow-hidden"><button type="button" onClick={() => void api.openClip(clip.id)} aria-label={`Open ${clip.game ?? "Unknown game"} clip`} className="block w-full focus-visible:ring-2 focus-visible:ring-accent"><AsciiThumb seed={clip.thumbSeed} duration={timecode(clip.durationMs)} warm={index % 2 === 0} /></button><div className="flex items-center gap-1 p-3"><div className="min-w-0 flex-1"><div className="truncate font-medium">{clip.game ?? "Unknown game"}</div><div className="text-xs text-fg-muted">{timeAgo(clip.createdAt)}</div></div><IconButton label="Trim clip"><Scissors size={15} /></IconButton><IconButton label="Export clip" onClick={() => void api.exportClip(clip.id, "Mp4")}><Download size={15} /></IconButton><IconButton label="Show in folder" onClick={() => void api.openClip(clip.id, true)}><FolderOpen size={15} /></IconButton></div></article>)}</div>
  </>;
}
function Field({ label, children }: { label: string; children: React.ReactNode }) { return <label className="flex flex-col gap-1.5 text-xs text-fg-muted"><span className="font-mono text-[10px] uppercase tracking-wider">{label}</span>{children}</label>; }
function Filter({ label, count, active, onClick }: { label: string; count: number; active: boolean; onClick: () => void }) { return <button type="button" aria-pressed={active} onClick={onClick} className={`rounded-full border px-3 py-1.5 text-xs focus-visible:ring-2 focus-visible:ring-accent ${active ? "border-accent-line bg-accent-soft text-accent" : "border-white/8 text-fg-muted hover:text-fg"}`}>{label} <span className="font-mono">{count}</span></button>; }
