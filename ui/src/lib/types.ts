/**
 * Serra UI ↔ core contract.
 *
 * Hand-written for now; intended to be replaced by (or checked against) types
 * generated from the Rust crates with ts-rs. Naming follows
 * docs/serra-overview.md and serde's default enum encoding (unit variants →
 * "PascalCase" strings, structs → camelCase via `#[serde(rename_all = "camelCase")]`).
 *
 * Crate ownership is noted on each type so the mapping stays obvious.
 */

// ───────────────────────────── serra-audio ─────────────────────────────

/** Virtual channels. Mirrors `serra_audio::Channel`. */
export type Channel = "Game" | "Chat" | "Media" | "Mic" | "Aux";
export const CHANNELS: readonly Channel[] = ["Game", "Chat", "Media", "Mic", "Aux"] as const;

export type EndpointId = string;

/** A WASAPI endpoint. Mirrors `serra_audio::AudioEndpoint`. */
export interface AudioEndpoint {
  id: EndpointId;
  name: string;
  /** Render = output, Capture = input (Mic channel). */
  flow: "Render" | "Capture";
  isDefault: boolean;
  /** Remembered but currently missing; rebinds when it returns. */
  present: boolean;
}

/** Fixed graphic-EQ band centres (Hz). Mirrors `serra_audio::eq::BANDS_HZ`. */
export const EQ_BANDS_HZ = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;

export interface EqProfile {
  enabled: boolean;
  /** Gain per band in dB, -12..=12, same length as EQ_BANDS_HZ. */
  bandsDb: number[];
}

export interface ChannelState {
  channel: Channel;
  /** Fader position, 0.0..=1.0. */
  level: number;
  muted: boolean;
  /** Output endpoint (input endpoint for Mic). */
  endpoint: EndpointId;
  eq: EqProfile;
}

export type SpatialMode = "Off" | "WindowsSonic" | "OpenHrtf";
export type NoiseSuppression = "Off" | "RNNoise" | "DeepFilterNet";

export interface MicChain {
  /** Input gain in dB, -12..=24. */
  gainDb: number;
  gateEnabled: boolean;
  /** Gate threshold in dBFS, -80..=0. */
  gateThresholdDb: number;
  noiseSuppression: NoiseSuppression;
  limiterEnabled: boolean;
  /** Limiter ceiling in dBFS, -12..=0. */
  limiterCeilingDb: number;
}

export interface MonitorMix {
  endpoint: EndpointId;
  /** Per-channel send into the headphone monitor mix, 0..=1. */
  sends: Record<Channel, number>;
}

/** Factory general presets. Mirrors `serra_audio::presets::GeneralPreset`. */
export type GeneralPreset = "Competitive" | "Story" | "Music" | "Night";
export const GENERAL_PRESETS: readonly GeneralPreset[] = ["Competitive", "Story", "Music", "Night"];

export interface MixerState {
  channels: ChannelState[];
  spatial: SpatialMode;
  mic: MicChain;
  monitor: MonitorMix;
  /** What was applied last (general preset or per-game preset id), if any. */
  appliedPreset: AppliedPreset | null;
  /** Which Sound features the backend actually applies. Controls for `false` ones are hidden. */
  capabilities: AudioCapabilities;
}

export interface AudioCapabilities {
  /** Per-channel EQ and the EQ presets are processed. */
  eq: boolean;
  /** Virtual surround is rendered. */
  spatial: boolean;
  /** Mic chain (noise suppression, gate, limiter) is processed. */
  micChain: boolean;
  /** The Game/Chat balance scales per-app volumes. */
  chatMix: boolean;
}

export type AppliedPreset =
  | { kind: "General"; preset: GeneralPreset }
  | { kind: "Game"; presetId: GamePresetId };

/** One meter frame for a channel: linear peak amplitude per side, 0..=1 (≥1 = clip). */
export interface MeterFrame {
  channel: Channel;
  peakL: number;
  peakR: number;
}

export type GamePresetId = string;

/** Per-game audio preset (Sonar-style). Mirrors `serra_audio::presets::GamePreset`. */
export interface GamePreset {
  id: GamePresetId;
  /** Catalog game id this preset targets. */
  gameId: GameId;
  name: string;
  description: string;
  /** Plain-file origin: factory presets ship in presets/, user forks live in the profile dir. */
  source: "Factory" | "User";
  levels: Partial<Record<Channel, number>>;
  gameEq: number[];
  spatial: SpatialMode;
}

// ───────────────────────────── serra-detect ─────────────────────────────

export type GameId = string;

export interface DetectedGame {
  id: GameId;
  name: string;
  exe: string;
  steamAppId: number | null;
  /** How detection matched: exe catalog, Steam AppID, or window-title fallback. */
  matchedBy: "Exe" | "SteamAppId" | "WindowTitle";
}

export interface ActiveGamePreset {
  game: DetectedGame;
  preset: GamePreset | null;
  /** True when it was applied automatically on launch. */
  autoApplied: boolean;
}

// ───────────────────────────── serra-capture ─────────────────────────────

export type ClipId = string;

export interface Clip {
  id: ClipId;
  title: string;
  game: string | null;
  scene: string | null;
  /** Unix epoch milliseconds. */
  createdAt: number;
  durationMs: number;
  sizeBytes: number;
  path: string;
  trigger: "Hotkey" | "AudioPeak" | "SceneChange" | "Manual";
  /** Placeholder hue for the mock thumbnail (no real frames yet). */
  thumbSeed: number;
}

export type Encoder = "Nvenc" | "Amf" | "Qsv" | "Software";

export interface BufferState {
  armed: boolean;
  lengthSecs: number;
  encoder: Encoder;
  /** Seconds currently held in the rolling buffer. */
  filledSecs: number;
  hotkey: string;
  savePath: string;
}

export type ExportFormat = "Mp4" | "Webm";

// ───────────────────────────── serra-devices ─────────────────────────────

export type DeviceId = string;
export type DeviceKind = "Mouse" | "Keyboard" | "Headset" | "Dac";
export type Connection = "Wired" | "Wireless" | "Disconnected";

export interface Device {
  id: DeviceId;
  name: string;
  vendor: string;
  kind: DeviceKind;
  connection: Connection;
  /** Battery percent when the hardware reports it. */
  battery: number | null;
  charging: boolean;
  /** How Serra talks to it. */
  protocol: "Hid" | "Via" | "OpenRgb";
  dpi?: number;
  dpiStages?: number[];
  pollingHz?: number;
  /** Polling rates the device accepts, highest first. */
  pollingRates?: number[];
  /** Headset sidetone (hear your own mic), 0..1. */
  sidetone?: number;
  lighting?: { enabled: boolean; brightness: number; effect: "Static" | "Breathing" | "Wave" | "Off" };
}

// ───────────────────────────── serra-scenes ─────────────────────────────

export type SceneId = string;
export type Pillar = "Sound" | "Clips" | "Devices";

export interface Scene {
  id: SceneId;
  name: string;
  builtin: boolean;
  /** Subset of pillars this scene overrides; others are left alone. */
  overrides: Pillar[];
  /** Optional per-game preset this scene points at. */
  gamePresetId: GamePresetId | null;
  /** Auto-apply when one of these games is detected. */
  autoGames: GameId[];
  /** Saved settings per overridden pillar (opaque to the UI). A pillar without one is left alone. */
  snapshots?: Partial<Record<Pillar, unknown>>;
}

export interface SceneState {
  /** Scenes are opt-in; the app is fully usable with this false. */
  enabled: boolean;
  active: SceneId | null;
  scenes: Scene[];
}

// ───────────────────────────── settings (shell) ─────────────────────────────

export interface Settings {
  /** First-run setup has been acknowledged. Persisted by the Settings owner. */
  firstRunCompleted: boolean;
  minimizeToTrayInGame: boolean;
  holdNotificationsInGame: boolean;
  showTrayPill: boolean;
  autoApplyGamePresets: boolean;
  /** "System" honours prefers-reduced-motion. */
  motion: "System" | "Reduced" | "Full";
  launchOnStartup: boolean;
}

export interface HotkeyBinding {
  id: "save-clip" | "toggle-mute" | "switch-scene";
  label: string;
  combo: string;
}

// ───────────────────────────── events ─────────────────────────────

/** Backend → UI events (Tauri `emit` / `listen`). */
// ───────────────────────────── audio engine setup (shell) ─────────────────────────────

export interface EngineDevice {
  id: string;
  name: string;
  /** Serra's audio engine is running on this output device. */
  enabled: boolean;
  /** Windows' "Audio enhancements" is off for this device, so it skips every effect. */
  enhancementsOff: boolean;
}

export interface EngineStatus {
  /** The engine setup tool ships with this install (false in dev builds). */
  available: boolean;
  devices: EngineDevice[];
}

export interface EventMap {
  /** Emitted when the mix changes from outside a direct control (preset/scene apply, auto-apply). */
  "mixer-changed": MixerState;
  /** Endpoint added/removed; missing ones stay listed with present=false. */
  "endpoints-changed": AudioEndpoint[];
  "devices-changed": Device[];
  "clip-saved": Clip;
  "game-preset-changed": ActiveGamePreset | null;
  "scene-changed": SceneState;
  "buffer-changed": BufferState;
  /** Output devices changed; some may not have Serra's audio engine yet. */
  "engine-status": EngineStatus;
}
export type EventName = keyof EventMap;
