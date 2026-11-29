import { useState } from "react";
import { PageTitle } from "../components/AppShell";
import { ChannelLane, type Effect } from "../components/ChannelLane";
import { CHANNELS, type ChannelId } from "../components/channels";
import { Slider } from "../components/ui";
import type { Channel, GeneralPreset } from "../lib/types";
import { useStore } from "../state/store";

const CHANNEL_BY_ID: Record<ChannelId, Channel> = { game: "Game", chat: "Chat", media: "Media", aux: "Aux", mic: "Mic" };
const PRESETS = ["Flat", "Competitive", "Story", "Music", "Night"] as const;

export function Sound() {
  const store = useStore();
  const [open, setOpen] = useState<ChannelId | null>("game");
  const gameSend = store.mixer.monitor.sends.Game;
  const chatSend = store.mixer.monitor.sends.Chat;
  const chatMix = Math.round(chatSend / Math.max(0.01, gameSend + chatSend) * 100);
  const applied = store.mixer.appliedPreset?.kind === "General" ? store.mixer.appliedPreset.preset : "Flat";
  const setChatMix = (value: number) => store.setMonitor({ sends: { ...store.mixer.monitor.sends, Game: (100 - value) / 100, Chat: value / 100 } });

  return <>
    <PageTitle right={<div className="flex min-w-[360px] items-center gap-3"><span className="text-[13px] text-ch-game">Game</span><Slider value={chatMix} onChange={setChatMix} color="#fff" label="ChatMix balance between game and chat" /><span className="text-[13px] text-ch-chat">Chat</span></div>}>Sound</PageTitle>
    <section className="panel overflow-hidden">
      {CHANNELS.map((id) => {
        const channel = CHANNEL_BY_ID[id];
        const state = store.channel(channel);
        const mic = id === "mic";
        const endpoints = store.endpoints.filter((endpoint) => endpoint.flow === (mic ? "Capture" : "Render") && endpoint.present);
        return <ChannelLane key={id} id={id} channel={channel} volume={Math.round(state.level * 100)} muted={state.muted} device={state.endpoint} devices={endpoints} expanded={open === id} preset={applied} presets={[...PRESETS]} gains={state.eq.bandsDb} effects={effectsFor(id, store)}
          onVolume={(value) => store.setLevel(channel, value / 100)} onMute={() => store.toggleMute(channel)} onToggleExpanded={() => setOpen(open === id ? null : id)} onDevice={(endpoint) => store.setEndpoint(channel, endpoint)}
          onPreset={(preset) => { if (preset !== "Flat") store.applyGeneralPreset(preset as GeneralPreset); else { store.resetEq(channel); store.setSpatial("Off"); } }}
          onEffect={(effect, patch) => applyEffect(id, effect, patch, store)} onEqBand={(band, gain) => store.setEqBand(channel, band, gain)} onResetEq={() => store.resetEq(channel)} onSavePreset={() => {}} />;
      })}
    </section>
  </>;
}

type SoundStore = ReturnType<typeof useStore>;
function effectsFor(id: ChannelId, store: SoundStore): Effect[] {
  if (id === "mic") return [
    { id: "nc", name: "Noise cancellation", sub: "AI removes background noise", on: store.mixer.mic.noiseSuppression !== "Off", amount: 60 },
    { id: "gate", name: "Noise gate", sub: "Silences below a threshold", on: store.mixer.mic.gateEnabled, amount: Math.round((store.mixer.mic.gateThresholdDb + 80) / 0.8) },
    { id: "comp", name: "Compressor", sub: "Evens out your voice", on: store.mixer.mic.limiterEnabled, amount: Math.round((store.mixer.mic.limiterCeilingDb + 12) / 0.12) },
    { id: "impact", name: "Impact reduction", sub: "Softens keyboard and desk hits", on: false, disabled: true },
  ];
  const state = store.channel(CHANNEL_BY_ID[id]);
  return [
    { id: "surround", name: "Virtual surround", sub: "7.1 over headphones", on: store.mixer.spatial !== "Off" },
    { id: "bass", name: "Bass boost", sub: "Low-shelf lift", on: state.eq.enabled, amount: 60 },
    { id: "smart", name: "Smart volume", sub: "Keeps loud and quiet even", on: false, amount: 60, disabled: true },
    { id: "clarity", name: "Clarity", sub: "Brings detail forward", on: false, amount: 60, disabled: true },
  ];
}

function applyEffect(id: ChannelId, effect: string, patch: Partial<Effect>, store: SoundStore) {
  if (id === "mic") {
    if (effect === "nc" && patch.on !== undefined) store.setMic({ noiseSuppression: patch.on ? "RNNoise" : "Off" });
    if (effect === "gate") store.setMic({ ...(patch.on !== undefined ? { gateEnabled: patch.on } : {}), ...(patch.amount !== undefined ? { gateThresholdDb: -80 + patch.amount * 0.8 } : {}) });
    if (effect === "comp") store.setMic({ ...(patch.on !== undefined ? { limiterEnabled: patch.on } : {}), ...(patch.amount !== undefined ? { limiterCeilingDb: -12 + patch.amount * 0.12 } : {}) });
    return;
  }
  const channel = CHANNEL_BY_ID[id];
  if (effect === "surround" && patch.on !== undefined) store.setSpatial(patch.on ? "OpenHrtf" : "Off");
  if (effect === "bass" && patch.on !== undefined) store.setEqEnabled(channel, patch.on);
}
