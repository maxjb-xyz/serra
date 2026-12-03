import { ArrowUpRight, Download, FolderOpen, Headphones, Keyboard, Mouse, Volume2, VolumeX, type LucideIcon } from "lucide-react";
import { Link } from "react-router";
import { attempt, exportClipAndTell } from "../lib/notify";
import { Meter } from "../canvas/Meter";
import { PageTitle } from "../components/AppShell";
import { AsciiThumb } from "../components/AsciiThumb";
import { CHANNELS, CHANNEL_META, type ChannelId } from "../components/channels";
import { Battery, IconButton, Panel, Segmented, Slider } from "../components/ui";
import * as api from "../lib/api";
import { timeAgo, timecode } from "../lib/format";
import type { Channel, Device } from "../lib/types";
import { useStore } from "../state/store";

const PRESETS = ["Competitive", "Story", "Music", "Night"] as const;
const CHANNEL_BY_ID: Record<ChannelId, Channel> = { game: "Game", chat: "Chat", media: "Media", aux: "Aux", mic: "Mic" };
const DEVICE_ICONS: Record<Device["kind"], LucideIcon> = { Mouse, Keyboard, Headset: Headphones, Dac: Headphones };

function More({ to, children }: { to: string; children: React.ReactNode }) {
  return <Link to={to} className="flex items-center gap-1 text-[13px] text-fg-muted hover:text-white focus-visible:ring-2 focus-visible:ring-accent">{children}<ArrowUpRight size={13} /></Link>;
}

export function Dashboard() {
  const store = useStore();
  const applied = store.mixer.appliedPreset?.kind === "General" ? store.mixer.appliedPreset.preset : null;
  return <>
    <PageTitle>Home</PageTitle>
    <Panel title="Mixer" action={<div className="flex items-center gap-3">{store.mixer.capabilities.eq && <Segmented options={PRESETS} value={applied} onChange={store.applyGeneralPreset} label="Audio preset" />}<More to="/sound">Full mixer</More></div>}>
      <div className="grid grid-cols-5">
        {CHANNELS.map((id, index) => <MiniStrip key={id} id={id} index={index} />)}
      </div>
    </Panel>
    <Panel title="Recent clips" action={<More to="/clips">All clips</More>}>
      {!store.clips.length && <p className="m-0 px-5 py-6 font-mono text-xs text-fg-muted">&gt; no clips yet. press <span className="text-fg">{store.buffer.hotkey}</span> in a game to save one_</p>}
      <div className="grid grid-cols-5 gap-4 px-5 pt-[18px] pb-5">
        {store.clips.slice(0, 5).map((clip, index) => <div key={clip.id} className="group flex min-w-0 flex-col gap-2.5">
          <button type="button" className="text-left focus-visible:ring-2 focus-visible:ring-accent" aria-label={`Open ${clip.game ?? "Unknown game"} clip from ${timeAgo(clip.createdAt)}`} onClick={() => attempt(() => api.openClip(clip.id))}><AsciiThumb seed={clip.thumbSeed} duration={timecode(clip.durationMs)} warm={index % 2 === 0} /></button>
          <div className="flex items-center gap-1"><div className="flex min-w-0 flex-1 flex-col gap-0.5"><span className="truncate">{clip.game ?? "Unknown game"}</span><span className="text-xs text-fg-muted">{timeAgo(clip.createdAt)}</span></div>
            <IconButton label="Export clip" onClick={() => void exportClipAndTell(() => api.exportClip(clip.id, "Mp4"))}><Download size={15} /></IconButton>
            <IconButton label="Show in folder" onClick={() => attempt(() => api.openClip(clip.id, true))}><FolderOpen size={15} /></IconButton>
          </div>
        </div>)}
      </div>
    </Panel>
    <Panel title="Devices" action={<More to="/devices">Manage</More>}>
      {!store.devices.length && <p className="m-0 px-5 py-6 font-mono text-xs text-fg-muted">&gt; no devices found. plug in a mouse, headset or RGB keyboard_</p>}
      <div className="grid grid-cols-3">
        {store.devices.slice(0, 3).map((device, index) => {
          const Icon = DEVICE_ICONS[device.kind];
          const offline = device.connection === "Disconnected";
          return <div key={device.id} className={`flex items-center gap-3.5 px-5 py-4 ${index ? "border-l border-white/6" : ""} ${offline ? "opacity-50" : ""}`}>
            <div className={`${offline ? "bg-white/4 text-fg-muted" : "glow-accent bg-accent-soft text-accent"} grid size-10 place-items-center rounded-[10px]`}><Icon size={18} strokeWidth={1.8} /></div>
            <span className="flex-1 font-medium">{device.name}</span>{device.connection === "Wired" ? <span className="font-mono text-xs text-fg-muted">Wired</span> : <Battery pct={device.battery} charging={device.charging} />}
          </div>;
        })}
      </div>
    </Panel>
  </>;
}

function MiniStrip({ id, index }: { id: ChannelId; index: number }) {
  const store = useStore();
  const channel = CHANNEL_BY_ID[id];
  const state = store.channel(channel);
  const { name, color, Icon } = CHANNEL_META[id];
  const micDivider = id === "mic" ? "border-l-2 border-l-white/12" : index ? "border-l border-white/6" : "";
  return <div className={`flex flex-col gap-2.5 px-5 pt-4 pb-3.5 ${micDivider}`}>
    <div className="flex items-center gap-2"><Icon size={16} style={{ color, filter: `drop-shadow(0 0 6px ${color})` }} aria-hidden="true" /><span className="font-medium">{name}</span><span className="flex-1" /><span className="font-mono text-xs text-fg-muted">{Math.round(state.level * 100)}%</span>
      <IconButton label={`Mute ${name}`} active={state.muted} tone="danger" onClick={() => store.toggleMute(channel)} bordered danger={state.muted}>{state.muted ? <VolumeX size={14} /> : <Volume2 size={14} />}</IconButton>
    </div>
    <Meter channel={channel} stereo={false} orientation="horizontal" className="h-3 w-full" aria-label={`${name} level`} />
    <Slider value={Math.round(state.level * 100)} onChange={(value) => store.setLevel(channel, value / 100)} color={color} label={`${name} volume`} />
  </div>;
}
