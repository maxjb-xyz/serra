import { ChevronDown, SlidersVertical, Volume2, VolumeX } from "lucide-react";
import { Meter } from "../canvas/Meter";
import { CHANNEL_META, type ChannelId } from "./channels";
import { EqCurve } from "./EqCurve";
import { IconButton, Slider, Toggle } from "./ui";

export type Effect = { id: string; name: string; sub: string; on: boolean; amount?: number };
export type LaneProps = {
  id: ChannelId; channel: "Game" | "Chat" | "Media" | "Aux" | "Mic"; volume: number; muted: boolean;
  device: string; devices: { id: string; name: string }[]; expanded: boolean; eqAvailable: boolean; preset: string; presets: string[]; gains: number[]; effects: Effect[];
  onVolume: (value: number) => void; onMute: () => void; onToggleExpanded: () => void; onDevice: (id: string) => void; onPreset: (preset: string) => void;
  onEffect: (id: string, patch: Partial<Effect>) => void; onEqBand: (band: number, gain: number) => void; onResetEq: () => void;
};

export function ChannelLane(p: LaneProps) {
  const { name, color, Icon } = CHANNEL_META[p.id];
  const tint = `color-mix(in oklab, ${color} 5%, transparent)`;
  return <div className={p.id === "mic" ? "border-t-2 border-white/10" : "border-t border-white/6 first:border-t-0"}>
    <div className="grid grid-cols-[150px_190px_minmax(0,1fr)_56px_36px_36px] items-center gap-[18px] px-5 py-3.5 hover:bg-white/4" style={{ background: p.expanded ? tint : undefined }}>
      <button type="button" aria-expanded={p.expanded} onClick={p.onToggleExpanded} className="flex h-9 items-center gap-2.5 text-left font-medium focus-visible:ring-2 focus-visible:ring-accent"><Icon size={17} strokeWidth={2} style={{ color, filter: `drop-shadow(0 0 6px ${color})` }} aria-hidden="true" />{name}<ChevronDown size={13} className={`text-fg-subtle transition-transform ${p.expanded ? "rotate-180" : ""}`} /></button>
      <select aria-label={`${name} device`} value={p.device} onChange={(event) => p.onDevice(event.target.value)} className="h-[34px] rounded-lg border border-white/10 bg-input pr-7 pl-2.5 text-[13px] text-[#c8c9ce] focus-visible:ring-2 focus-visible:ring-accent">{p.devices.map((device) => <option key={device.id} value={device.id}>{device.name}</option>)}</select>
      <div className="flex min-w-0 flex-col gap-1.5"><Meter channel={p.channel} stereo={false} orientation="horizontal" className="h-3 w-full" /><Slider value={p.volume} onChange={p.onVolume} color={color} label={`${name} volume`} /></div>
      <span className="text-right font-mono text-[13px]">{p.volume}%</span>
      <IconButton label={`Mute ${name}`} active={p.muted} tone="danger" onClick={p.onMute} bordered danger={p.muted}>{p.muted ? <VolumeX size={15} /> : <Volume2 size={15} />}</IconButton>
      <IconButton label={`Customize ${name}`} onClick={p.onToggleExpanded} bordered><SlidersVertical size={15} /></IconButton>
    </div>
    {p.expanded && !p.eqAvailable && p.effects.length === 0 && <div className="px-5 pt-1 pb-[18px] text-[13px] text-fg-muted" style={{ background: tint }}>EQ for {name} needs Serra's audio engine, which isn't running on this output yet. You can turn it on in Settings. Volume, mute and device work now.</div>}
    {p.expanded && (p.eqAvailable || p.effects.length > 0) && <div className="grid grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)] gap-6 px-5 pt-1 pb-[22px]" style={{ background: tint }}>
      {p.eqAvailable ? <div className="flex flex-col gap-3"><div className="flex items-center gap-2.5">{p.presets.length > 0 && <label className="flex items-center gap-2 text-[13px] text-fg-muted">Preset<select value={p.preset} onChange={(event) => p.onPreset(event.target.value)} className="h-8 rounded-lg border border-white/10 bg-input pr-7 pl-2.5 text-fg">{p.presets.map((preset) => <option key={preset}>{preset}</option>)}</select></label>}<span className="flex-1" /><button type="button" onClick={p.onResetEq} className="h-8 rounded-lg border border-white/10 px-3 text-[13px] text-[#c8c9ce] hover:bg-white/6 focus-visible:ring-2 focus-visible:ring-accent">Reset EQ</button></div><EqCurve gains={p.gains} color={color} label={`10-band EQ for ${name}`} onChange={p.onEqBand} /></div> : <div />}
      <div className="flex flex-col gap-1">{p.effects.map((effect) => <div key={effect.id} className="flex flex-col gap-1.5 border-b border-white/5 py-2"><div className="flex items-center gap-2.5"><span className="flex flex-1 flex-col gap-px"><span className="text-[13px]">{effect.name}</span><span className="text-[11px] text-fg-subtle">{effect.sub}</span></span><Toggle checked={effect.on} onChange={(on) => p.onEffect(effect.id, { on })} label={effect.name} /></div>{effect.on && effect.amount !== undefined && <Slider value={effect.amount} onChange={(amount) => p.onEffect(effect.id, { amount })} color={color} label={`${effect.name} amount`} />}</div>)}</div>
    </div>}
  </div>;
}
