import { Headphones, Keyboard, Mouse, Radio, type LucideIcon } from "lucide-react";
import { useState } from "react";
import { PageTitle } from "../components/AppShell";
import { Battery, DEVICE_ART, EmptyState, Panel, Segmented, Slider, Toggle } from "../components/ui";
import type { Device } from "../lib/types";
import { useStore } from "../state/store";

const ICONS: Record<Device["kind"], LucideIcon> = { Mouse, Keyboard, Headset: Headphones, Dac: Radio };
/** "1000" -> "1K", "8000" -> "8K"; below 1000 Hz shown as-is. */
const protocolLabel = (device: Device) =>
  device.id.startsWith("hidpp:") ? "HID++" : device.id.startsWith("audio:") ? "USB audio" : device.protocol === "OpenRgb" ? "via OpenRGB" : device.protocol.toUpperCase();
const rateLabel = (hz: number) => (hz >= 1000 ? `${hz / 1000}K` : `${hz}`);
export function Devices() {
  const store = useStore();
  const [selectedId, setSelectedId] = useState(store.devices[0]?.id ?? "");
  const selected = store.devices.find((device) => device.id === selectedId) ?? store.devices[0];
  if (!store.devices.length) return <><PageTitle>Devices</PageTitle><Panel><EmptyState art={DEVICE_ART} title="No devices yet" hint="Serra shows Logitech mice (DPI, polling rate, battery), USB headsets with sidetone, and RGB keyboards through OpenRGB. Plug one in and it appears here." /></Panel></>;
  return <><PageTitle>Devices</PageTitle><div className="grid grid-cols-[300px_minmax(0,1fr)] gap-5">
    <Panel className="overflow-hidden">{store.devices.map((device) => { const Icon = ICONS[device.kind]; const active = device.id === selected?.id; const offline = device.connection === "Disconnected"; return <button type="button" key={device.id} onClick={() => setSelectedId(device.id)} aria-pressed={active} className={`flex w-full items-center gap-3 border-b border-white/6 p-4 text-left focus-visible:ring-2 focus-visible:ring-accent ${active ? "bg-accent-soft" : "hover:bg-white/4"} ${offline ? "opacity-50" : ""}`}><span className={`${offline ? "bg-white/5 text-fg-muted" : "glow-accent bg-accent-soft text-accent"} grid size-10 place-items-center rounded-[10px]`}><Icon size={18} /></span><span className="min-w-0 flex-1"><span className="block truncate font-medium">{device.name}</span><span className="text-xs text-fg-muted">{device.connection}</span></span>{device.connection !== "Wired" && <Battery pct={device.battery} charging={device.charging} />}</button>; })}</Panel>
    {selected && <DeviceDetail device={selected} />}
  </div></>;
}
function DeviceDetail({ device }: { device: Device }) {
  const store = useStore();
  const stages = device.dpiStages ?? (device.dpi ? [device.dpi] : []);
  const rates = device.pollingRates ?? (device.pollingHz ? [device.pollingHz] : []);
  const rateOptions = [...rates].sort((a, b) => a - b).map(rateLabel);
  return <Panel className="overflow-hidden"><div className="panel-head"><div><h2 className="m-0 text-lg font-semibold">{device.name}</h2><p className="m-0 text-xs text-fg-muted">{device.vendor} · {protocolLabel(device)}</p></div></div><div className="flex flex-col gap-7 p-5">
    {stages.length > 0 && <Section title="DPI stages"><div className="grid grid-cols-5 gap-3">{stages.slice(0, 5).map((dpi) => <button key={dpi} type="button" aria-pressed={dpi === device.dpi} onClick={() => store.updateDevice(device.id, { dpi })} className={`rounded-xl border px-3 py-4 font-mono text-sm focus-visible:ring-2 focus-visible:ring-accent ${dpi === device.dpi ? "glow-accent border-accent-line bg-accent-soft text-accent" : "border-white/8 text-fg-muted"}`}>{dpi}</button>)}</div></Section>}
    {device.pollingHz !== undefined && rates.length > 1 && <Section title="Polling rate (Hz)"><Segmented options={rateOptions} value={rateLabel(device.pollingHz)} onChange={(value) => { const hz = rates.find((rate) => rateLabel(rate) === value); if (hz) store.updateDevice(device.id, { pollingHz: hz }); }} label="Polling rate" mono /></Section>}
    {device.sidetone !== undefined && <Section title="Sidetone"><p className="mb-3 text-xs text-fg-muted">Hear your own voice in the headset. The headset mixes it in, so there's no delay.</p><Slider value={Math.round(device.sidetone * 100)} onChange={(value) => store.updateDevice(device.id, { sidetone: value / 100 })} color="var(--color-accent)" label="Sidetone" /></Section>}
    {device.lighting && <Section title="Lighting"><div className="flex items-center gap-5"><Toggle checked={device.lighting.enabled} onChange={(enabled) => store.updateDevice(device.id, { lighting: { ...device.lighting!, enabled, effect: enabled ? "Static" : "Off" } })} label="Lighting" />{device.lighting.enabled && <div className="flex-1"><Slider value={Math.round(device.lighting.brightness * 100)} onChange={(value) => store.updateDevice(device.id, { lighting: { ...device.lighting!, brightness: value / 100 } })} color="var(--color-accent)" label="Brightness" /></div>}</div></Section>}
  </div></Panel>;
}
function Section({ title, children }: { title: string; children: React.ReactNode }) { return <section><h3 className="mb-3 text-xs font-medium uppercase tracking-wider text-fg-muted">{title}</h3>{children}</section>; }
