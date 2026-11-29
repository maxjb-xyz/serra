import { Gamepad2, MessageSquare, Mic, Music, Plug, type LucideIcon } from "lucide-react";

// Order matters: 4 outputs, then Mic (the one input) last.
export const CHANNELS = ["game", "chat", "media", "aux", "mic"] as const;
export type ChannelId = (typeof CHANNELS)[number];

export const CHANNEL_META: Record<ChannelId, { name: string; color: string; Icon: LucideIcon }> = {
  game:  { name: "Game",  color: "var(--color-ch-game)",  Icon: Gamepad2 },
  chat:  { name: "Chat",  color: "var(--color-ch-chat)",  Icon: MessageSquare },
  media: { name: "Media", color: "var(--color-ch-media)", Icon: Music },
  aux:   { name: "Aux",   color: "var(--color-ch-aux)",   Icon: Plug },
  mic:   { name: "Mic",   color: "var(--color-ch-mic)",   Icon: Mic },
};

export const EQ_BANDS_HZ = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;

export const OUTPUT_EFFECTS = [
  { id: "surround", name: "Virtual surround", sub: "7.1 over headphones" },
  { id: "bass", name: "Bass boost", sub: "Low-shelf lift", amount: 60 },
  { id: "smart", name: "Smart volume", sub: "Keeps loud and quiet even", amount: 60 },
  { id: "clarity", name: "Clarity", sub: "Brings detail forward", amount: 60 },
] as const;

export const MIC_EFFECTS = [
  { id: "nc", name: "Noise cancellation", sub: "AI removes background noise", amount: 60 },
  { id: "gate", name: "Noise gate", sub: "Silences below a threshold", amount: 60 },
  { id: "comp", name: "Compressor", sub: "Evens out your voice", amount: 60 },
  { id: "impact", name: "Impact reduction", sub: "Softens keyboard and desk hits" },
] as const;
