import { Headphones, Keyboard, Mouse, Radio, type LucideIcon } from "lucide-react";
import { useState } from "react";
import { PageTitle } from "../components/AppShell";
import { Battery, Panel, Segmented } from "../components/ui";
import type { Device } from "../lib/types";
import { useStore } from "../state/store";

const ICONS: Record<Device["kind"], LucideIcon> = { Mouse, Keyboard, Headset: Headphones, Dac: Radio };
const POLLING = ["500", "1K", "2K", "4K"] as const;
const LIGHTS = ["#3d8bff", "#8b7bff", "#ff4fa3", "#ff6a3d", "#ffc145", "#3ee08a"];
export function Devices() {
  const store = useStore();
  const [selectedId, setSelectedId] = useState(store.devices[0]?.id ?? "");
  const selected = store.devices.find((device) => device.id === selectedId) ?? store.devices[0];
  return <><PageTitle>Devices</PageTitle><div className="grid grid-cols-[300px_minmax(0,1fr)] gap-5">
    <Panel className="overflow-hidden">{store.devices.map((device) => { const Icon = ICONS[device.kind]; const active = device.id === selected?.id; const offline = device.connection === "Disconnected"; return <button type="button" key={device.id} onClick={() => setSelectedId(device.id)} aria-pressed={active} className={`flex w-full items-center gap-3 border-b border-white/6 p-4 text-left focus-visible:ring-2 focus-visible:ring-accent ${active ? "bg-accent-soft" : "hover:bg-white/4"} ${offline ? "opacity-50" : ""}`}><span className={`${offline ? "bg-white/5 text-fg-muted" : "glow-accent bg-accent-soft text-accent"} grid size-10 place-items-center rounded-[10px]`}><Icon size={18} /></span><span className="min-w-0 flex-1"><span className="block truncate font-medium">{device.name}</span><span className="text-xs text-fg-muted">{device.connection}</span></span>{device.connection !== "Wired" && <Battery pct={device.battery} charging={device.charging} />}</button>; })}</Panel>
    {selected && <DeviceDetail device={selected} />}
  </div></>;
}
function DeviceDetail({ device }: { device: Device }) {
  const store = useStore();
  const stages = device.dpiStages ? [...device.dpiStages, ...(!device.dpiStages.includes(6400) ? [6400] : [])].slice(0, 5) : (device.dpi ? [400, 800, 1600, 3200, 6400] : []);
  const polling = device.pollingHz === 500 ? "500" : device.pollingHz === 2000 ? "2K" : device.pollingHz === 4000 ? "4K" : "1K";
  return <Panel className="overflow-hidden"><div className="panel-head"><div><h2 className="m-0 text-lg font-semibold">{device.name}</h2><p className="m-0 text-xs text-fg-muted">{device.vendor} · {device.protocol}</p></div><label className="flex items-center gap-2 text-xs text-fg-muted">Profile<select aria-label="Device profile" className="h-9 rounded-lg border border-white/10 bg-input px-3 text-fg"><option>Default</option></select></label></div><div className="flex flex-col gap-7 p-5">
    {stages.length > 0 && <Section title="DPI stages"><div className="grid grid-cols-5 gap-3">{stages.slice(0, 5).map((dpi) => <button key={dpi} type="button" aria-pressed={dpi === device.dpi} onClick={() => store.updateDevice(device.id, { dpi })} className={`rounded-xl border px-3 py-4 font-mono text-sm focus-visible:ring-2 focus-visible:ring-accent ${dpi === device.dpi ? "glow-accent border-accent-line bg-accent-soft text-accent" : "border-white/8 text-fg-muted"}`}>{dpi}</button>)}</div></Section>}
    {device.pollingHz && <Section title="Polling rate"><Segmented options={POLLING} value={polling} onChange={(value) => store.updateDevice(device.id, { pollingHz: value === "500" ? 500 : value === "2K" ? 2000 : value === "4K" ? 4000 : 1000 })} label="Polling rate" mono /></Section>}
    <Section title="Lighting"><div className="flex items-center gap-3">{LIGHTS.map((color) => <button key={color} type="button" disabled aria-label={`Lighting color ${color}`} className="size-8 rounded-full border border-white/15 opacity-80" style={{ background: color }} />)}<code className="ml-2 font-mono text-xs text-fg-muted">{LIGHTS[0]}</code></div></Section>
    <Section title="Button assignments"><div className="grid grid-cols-3 gap-3">{["Primary click", "Secondary click", "Middle click", "Back", "Forward", "DPI cycle"].map((label, index) => <label key={label} className="flex items-center gap-2 rounded-lg border border-white/7 p-3 text-xs"><span className="font-mono text-fg-subtle">{index + 1}</span><select disabled aria-label={`Assignment for button ${index + 1}`} className="min-w-0 flex-1 bg-transparent text-fg-muted"><option>{label}</option></select></label>)}</div></Section>
  </div></Panel>;
}
function Section({ title, children }: { title: string; children: React.ReactNode }) { return <section><h3 className="mb-3 text-xs font-medium uppercase tracking-wider text-fg-muted">{title}</h3>{children}</section>; }
