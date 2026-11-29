/**
 * Serra API — the only module the UI uses to talk to the core.
 *
 * Today every call is served by the in-memory mock (./mock) with a small
 * artificial delay. When the Tauri shell lands, replace each body with
 * `invoke("<command>", { ... })` from "@tauri-apps/api/core" and `subscribe`
 * with `listen()` from "@tauri-apps/api/event". Signatures are already async
 * and serde-shaped so nothing else in the UI should need to change.
 *
 * Command names in comments are the intended `#[tauri::command]` names.
 */
import * as mock from "./mock";
import type {
  ActiveGamePreset,
  AudioEndpoint,
  BufferState,
  Channel,
  ChannelState,
  Clip,
  ClipId,
  DetectedGame,
  Device,
  DeviceId,
  EventMap,
  EventName,
  ExportFormat,
  GamePreset,
  GamePresetId,
  GeneralPreset,
  MeterFrame,
  MicChain,
  MixerState,
  MonitorMix,
  Scene,
  SceneId,
  SceneState,
  Settings,
  SpatialMode,
} from "./types";

export type * from "./types";

/** Simulated IPC latency so the UI is honest about async boundaries. */
const LATENCY_MS = 40;
function call<T>(fn: () => T, latency = LATENCY_MS): Promise<T> {
  return new Promise((resolve, reject) =>
    setTimeout(() => {
      try {
        resolve(fn());
      } catch (e) {
        reject(e);
      }
    }, latency * (0.6 + Math.random() * 0.8)),
  );
}

// ───────────────────────────── Sound (serra-audio) ─────────────────────────────

/** `audio_get_mixer` */
export const getMixerState = (): Promise<MixerState> => call(mock.getMixerState);
/** `audio_list_endpoints` */
export const getAudioEndpoints = (): Promise<AudioEndpoint[]> => call(mock.getEndpoints);
/** `audio_set_level` — level is a fader position 0..=1. */
export const setChannelLevel = (channel: Channel, level: number): Promise<ChannelState> =>
  call(() => mock.setChannelLevel(channel, level), 8);
/** `audio_toggle_mute` */
export const toggleMute = (channel: Channel): Promise<ChannelState> => call(() => mock.toggleMute(channel), 8);
/** `audio_set_endpoint` */
export const setChannelEndpoint = (channel: Channel, endpoint: string): Promise<ChannelState> =>
  call(() => mock.setChannelEndpoint(channel, endpoint));
/** `audio_set_eq_band` */
export const setEqBand = (channel: Channel, band: number, db: number): Promise<ChannelState> =>
  call(() => mock.setEqBand(channel, band, db), 8);
/** `audio_set_eq_enabled` */
export const setEqEnabled = (channel: Channel, enabled: boolean): Promise<ChannelState> =>
  call(() => mock.setEqEnabled(channel, enabled));
/** `audio_reset_eq` */
export const resetEq = (channel: Channel): Promise<ChannelState> => call(() => mock.resetEq(channel));
/** `audio_set_spatial` */
export const setSpatial = (mode: SpatialMode): Promise<MixerState> => call(() => mock.setSpatial(mode));
/** `audio_set_mic_chain` */
export const setMicChain = (patch: Partial<MicChain>): Promise<MicChain> => call(() => mock.setMicChain(patch), 8);
/** `audio_set_monitor` */
export const setMonitor = (patch: Partial<MonitorMix>): Promise<MonitorMix> => call(() => mock.setMonitor(patch), 8);
/** `audio_apply_general_preset` */
export const applyGeneralPreset = (preset: GeneralPreset): Promise<MixerState> =>
  call(() => mock.applyGeneralPreset(preset));
/** `presets_list_game` */
export const getGamePresets = (): Promise<GamePreset[]> => call(mock.getGamePresets);
/** `presets_apply_game` */
export const applyGamePreset = (id: GamePresetId): Promise<MixerState> => call(() => mock.applyGamePreset(id));

/**
 * Live meter stream. Real impl: a Tauri `Channel<MeterFrame[]>` fed at ~60 Hz.
 * Consumers must write frames into a ref/buffer — never React state.
 */
export function subscribeMeters(onFrames: (frames: MeterFrame[]) => void): () => void {
  let raf = 0;
  const tick = (t: number) => {
    onFrames(mock.nextMeterFrames(t));
    raf = requestAnimationFrame(tick);
  };
  raf = requestAnimationFrame(tick);
  return () => cancelAnimationFrame(raf);
}

// ───────────────────────────── Detect (serra-detect) ─────────────────────────────

/** `detect_active_game` — the detected game and its per-game preset, if any. */
export const getActiveGamePreset = (): Promise<ActiveGamePreset | null> => call(mock.getActiveGamePreset);
/** `detect_dismiss_preset` — keep the game, drop the chip/preset. */
export const dismissGamePreset = (): Promise<ActiveGamePreset | null> => call(mock.dismissGamePreset);
/** `detect_catalog` */
export const getGameCatalog = (): Promise<DetectedGame[]> => call(mock.getCatalog);

// ───────────────────────────── Clips (serra-capture) ─────────────────────────────

/** `capture_list_clips` */
export const getClipLibrary = (): Promise<Clip[]> => call(mock.getClipLibrary);
/** `capture_save_clip` — flush the replay buffer to disk. */
export const saveClip = (trigger: Clip["trigger"] = "Manual"): Promise<Clip> => call(() => mock.saveClip(trigger), 120);
/** `capture_delete_clip` */
export const deleteClip = (id: ClipId): Promise<Clip[]> => call(() => mock.deleteClip(id));
/** `capture_rename_clip` */
export const renameClip = (id: ClipId, title: string): Promise<Clip[]> => call(() => mock.renameClip(id, title));
/** `capture_export_clip` — returns the exported file path. */
export const exportClip = (id: ClipId, format: ExportFormat): Promise<string> =>
  call(() => `${mock.getClipLibrary().find((c) => c.id === id)?.path.replace(/\.mp4$/, "") ?? id}.${format.toLowerCase()}`, 400);
/** `capture_open_clip` — opens in the OS player / reveals in folder. No-op in mock. */
export const openClip = (_id: ClipId, _reveal = false): Promise<void> => call(() => undefined);
/** `capture_get_buffer` */
export const getBufferState = (): Promise<BufferState> => call(mock.getBufferState);
/** `capture_set_buffer` */
export const setBuffer = (patch: Partial<BufferState>): Promise<BufferState> => call(() => mock.setBuffer(patch));

// ───────────────────────────── Devices (serra-devices) ─────────────────────────────

/** `devices_list` */
export const getDevices = (): Promise<Device[]> => call(mock.getDevices);
/** `devices_update` — DPI, polling, lighting. */
export const updateDevice = (id: DeviceId, patch: Partial<Device>): Promise<Device[]> =>
  call(() => mock.updateDevice(id, patch));

// ───────────────────────────── Scenes (serra-scenes, optional) ─────────────────────────────

/** `scenes_get` */
export const getSceneState = (): Promise<SceneState> => call(mock.getSceneState);
/** `scenes_toggle` — enable/disable the scenes layer as a whole. */
export const toggleScene = (enabled?: boolean): Promise<SceneState> => call(() => mock.toggleScene(enabled));
/** `scenes_set_active` */
export const setActiveScene = (id: SceneId | null): Promise<SceneState> => call(() => mock.setActiveScene(id));
/** `scenes_update` */
export const updateScene = (id: SceneId, patch: Partial<Scene>): Promise<SceneState> =>
  call(() => mock.updateScene(id, patch));
/** `scenes_create` */
export const createScene = (name: string): Promise<SceneState> => call(() => mock.createScene(name));
/** `scenes_delete` */
export const deleteScene = (id: SceneId): Promise<SceneState> => call(() => mock.deleteScene(id));

// ───────────────────────────── Settings (shell) ─────────────────────────────

/** `settings_get` */
export const getSettings = (): Promise<Settings> => call(mock.getSettings);
/** `settings_set` */
export const setSettings = (patch: Partial<Settings>): Promise<Settings> => call(() => mock.setSettings(patch));

// ───────────────────────────── Events ─────────────────────────────

/** Backend → UI events. Real impl: `listen(event, e => handler(e.payload))`. */
export function subscribe<E extends EventName>(event: E, handler: (payload: EventMap[E]) => void): () => void {
  return mock.on(event, handler);
}
