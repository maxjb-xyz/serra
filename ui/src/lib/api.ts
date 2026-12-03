/**
 * Serra API — the only module the UI uses to talk to the core.
 *
 * Inside the Tauri shell, wired backend calls go over real IPC: `invoke()` to the
 * `#[tauri::command]`s in src-tauri/src/commands.rs (names in the comments below), meters over a
 * Tauri `Channel`, and backend events via `listen()`.
 *
 * Outside the shell (plain browser, `npm run dev`) everything falls back to the mock, so UI work
 * doesn't need the Rust side running.
 */
import { Channel as IpcChannel, invoke, isTauri, type InvokeArgs } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { disable as disableAutostart, enable as enableAutostart, isEnabled as isAutostartEnabled } from "@tauri-apps/plugin-autostart";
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
  HotkeyBinding,
  MeterFrame,
  MicChain,
  MixerState,
  MonitorMix,
  Scene,
  SceneId,
  SceneState,
  Settings,
  SpatialMode,
  EngineStatus,
} from "./types";

export type * from "./types";

/** True inside the Tauri webview; false in a plain browser. */
const inShell = isTauri();

/**
 * Mock data only ever serves UI development (`npm run dev`, or a build with VITE_SERRA_MOCK=1 for
 * screenshots). A production build outside the shell has no backend and says so instead of
 * showing fake devices and clips.
 */
export const mockMode = !inShell && (import.meta.env.DEV || import.meta.env.VITE_SERRA_MOCK === "1");

/** False when this UI has neither the Serra shell nor dev mock data behind it. */
export const backendAvailable = inShell || mockMode;

class BackendUnavailable extends Error {
  constructor(command: string) {
    super(`Serra backend unavailable (${command}); open Serra from the desktop app.`);
  }
}

/** Simulated IPC latency for mock-served calls, so the UI is honest about async boundaries. */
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

/** A wired backend call: real IPC in the shell, the mock in a plain browser. */
function backend<T>(command: string, args: InvokeArgs | undefined, fallback: () => T, latency?: number): Promise<T> {
  if (inShell) return invoke<T>(command, args);
  if (mockMode) return call(fallback, latency);
  return Promise.reject(new BackendUnavailable(command));
}

// ───────────────────────────── Sound (serra-audio) ─────────────────────────────

/** `audio_get_mixer` */
export const getMixerState = (): Promise<MixerState> => backend("audio_get_mixer", undefined, mock.getMixerState);
/** `audio_list_endpoints` */
export const getAudioEndpoints = (): Promise<AudioEndpoint[]> =>
  backend("audio_list_endpoints", undefined, mock.getEndpoints);
/** `audio_set_level` — level is a fader position 0..=1. */
export const setChannelLevel = (channel: Channel, level: number): Promise<ChannelState> =>
  backend("audio_set_level", { channel, level }, () => mock.setChannelLevel(channel, level), 8);
/** `audio_toggle_mute` */
export const toggleMute = (channel: Channel): Promise<ChannelState> =>
  backend("audio_toggle_mute", { channel }, () => mock.toggleMute(channel), 8);
/** `audio_set_endpoint` */
export const setChannelEndpoint = (channel: Channel, endpoint: string): Promise<ChannelState> =>
  backend("audio_set_endpoint", { channel, endpoint }, () => mock.setChannelEndpoint(channel, endpoint));
/** `audio_set_eq_band` */
export const setEqBand = (channel: Channel, band: number, db: number): Promise<ChannelState> =>
  backend("audio_set_eq_band", { channel, band, db }, () => mock.setEqBand(channel, band, db), 8);
/** `audio_set_eq_enabled` */
export const setEqEnabled = (channel: Channel, enabled: boolean): Promise<ChannelState> =>
  backend("audio_set_eq_enabled", { channel, enabled }, () => mock.setEqEnabled(channel, enabled));
/** `audio_reset_eq` */
export const resetEq = (channel: Channel): Promise<ChannelState> =>
  backend("audio_reset_eq", { channel }, () => mock.resetEq(channel));
/** `audio_set_spatial` */
export const setSpatial = (mode: SpatialMode): Promise<MixerState> =>
  backend("audio_set_spatial", { mode }, () => mock.setSpatial(mode));
/** `audio_set_mic_chain` */
export const setMicChain = (patch: Partial<MicChain>): Promise<MicChain> =>
  backend("audio_set_mic_chain", { patch }, () => mock.setMicChain(patch), 8);
/** `audio_set_monitor` */
export const setMonitor = (patch: Partial<MonitorMix>): Promise<MonitorMix> =>
  backend("audio_set_monitor", { patch }, () => mock.setMonitor(patch), 8);
/**
 * `audio_apply_general_preset` — in the shell this applies serra-audio's factory EQ preset to the
 * Game channel (EQ only; levels and spatial are untouched, unlike the browser mock).
 */
export const applyGeneralPreset = (preset: GeneralPreset): Promise<MixerState> =>
  backend("audio_apply_general_preset", { preset }, () => mock.applyGeneralPreset(preset));
/** `presets_list_game` — the same on-disk catalog used by automatic game detection. */
export const getGamePresets = (): Promise<GamePreset[]> =>
  backend("presets_list_game", undefined, mock.getGamePresets);
/** `presets_apply_game` — resolves the catalog id and applies it in the shell. */
export const applyGamePreset = (id: GamePresetId): Promise<MixerState> =>
  backend("presets_apply_game", { id }, () => mock.applyGamePreset(id));

/**
 * Live meter stream: `audio_subscribe_meters` feeds a Tauri `Channel<MeterFrame[]>` at ~60 Hz.
 * Consumers must write frames into a ref/buffer — never React state.
 */
export function subscribeMeters(onFrames: (frames: MeterFrame[]) => void): () => void {
  if (!inShell && !mockMode) return () => {};
  if (!inShell) {
    let raf = 0;
    const tick = (t: number) => {
      onFrames(mock.nextMeterFrames(t));
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }
  const channel = new IpcChannel<MeterFrame[]>();
  let closed = false;
  channel.onmessage = (frames) => {
    if (!closed) onFrames(frames);
  };
  const id = invoke<number>("audio_subscribe_meters", { onFrames: channel });
  id.catch(console.error);
  return () => {
    if (closed) return;
    closed = true;
    id.then((streamId) => invoke("audio_unsubscribe_meters", { id: streamId })).catch(() => {});
  };
}

// ───────────────────────────── Detect (serra-detect) ─────────────────────────────

/** `detect_active_game` — the detected game and its per-game preset, if any. */
export const getActiveGamePreset = (): Promise<ActiveGamePreset | null> =>
  backend("detect_active_game", undefined, mock.getActiveGamePreset);
/** `detect_dismiss_preset` — keep the game, drop the chip/preset. */
export const dismissGamePreset = (): Promise<ActiveGamePreset | null> =>
  backend("detect_dismiss_preset", undefined, mock.dismissGamePreset);
/** `detect_catalog` */
export const getGameCatalog = (): Promise<DetectedGame[]> => backend("detect_catalog", undefined, mock.getCatalog);

// ───────────────────────────── Clips (serra-capture) ─────────────────────────────

/** `capture_list_clips` */
export const getClipLibrary = (): Promise<Clip[]> => backend("capture_list_clips", undefined, mock.getClipLibrary);
/** `capture_save_clip` — flush the replay buffer to disk. */
export const saveClip = (trigger: Clip["trigger"] = "Manual"): Promise<Clip> =>
  backend("capture_save_clip", { trigger }, () => mock.saveClip(trigger), 120);
/** `capture_delete_clip` */
export const deleteClip = (id: ClipId): Promise<Clip[]> =>
  backend("capture_delete_clip", { id }, () => mock.deleteClip(id));
/** `capture_rename_clip` */
export const renameClip = (id: ClipId, title: string): Promise<Clip[]> =>
  backend("capture_rename_clip", { id, title }, () => mock.renameClip(id, title));
/** `capture_export_clip` — returns the exported file path. */
export const exportClip = (id: ClipId, format: ExportFormat): Promise<string> =>
  backend(
    "capture_export_clip",
    { id, format },
    () => `${mock.getClipLibrary().find((c) => c.id === id)?.path.replace(/\.mp4$/, "") ?? id}.${format.toLowerCase()}`,
    400,
  );
/** `capture_open_clip` — opens in the OS player / reveals in folder. No-op in mock. */
export const openClip = (id: ClipId, reveal = false): Promise<void> =>
  backend("capture_open_clip", { id, reveal }, () => undefined);
/** `capture_get_buffer` */
export const getBufferState = (): Promise<BufferState> => backend("capture_get_buffer", undefined, mock.getBufferState);
/** `capture_set_buffer` */
export const setBuffer = (patch: Partial<BufferState>): Promise<BufferState> =>
  backend("capture_set_buffer", { patch }, () => mock.setBuffer(patch));

// ───────────────────────────── Devices (serra-devices) ─────────────────────────────

/** `devices_list` */
export const getDevices = (): Promise<Device[]> => backend("devices_list", undefined, mock.getDevices);
/** `devices_update` — DPI, polling, lighting. */
export const updateDevice = (id: DeviceId, patch: Partial<Device>): Promise<Device[]> =>
  backend("devices_update", { id, patch }, () => mock.updateDevice(id, patch));

// ───────────────────────────── Scenes (serra-scenes, optional) ─────────────────────────────

/** `scenes_get` */
export const getSceneState = (): Promise<SceneState> => backend("scenes_get", undefined, mock.getSceneState);
/** `scenes_toggle` — enable/disable the scenes layer as a whole. */
export const toggleScene = (enabled?: boolean): Promise<SceneState> =>
  backend("scenes_toggle", { enabled }, () => mock.toggleScene(enabled));
/** `scenes_set_active` */
export const setActiveScene = (id: SceneId | null): Promise<SceneState> =>
  backend("scenes_set_active", { id }, () => mock.setActiveScene(id));
/** `scenes_update` */
export const updateScene = (id: SceneId, patch: Partial<Scene>): Promise<SceneState> =>
  backend("scenes_update", { id, patch }, () => mock.updateScene(id, patch));
/** `scenes_create` */
export const createScene = (name: string): Promise<SceneState> =>
  backend("scenes_create", { name }, () => mock.createScene(name));
/** `scenes_capture` — save the current settings of the pillars a scene overrides into it. */
export const captureScene = (id: SceneId): Promise<SceneState> =>
  backend("scenes_capture", { id }, () => mock.captureScene(id));
/** `scenes_delete` */
export const deleteScene = (id: SceneId): Promise<SceneState> =>
  backend("scenes_delete", { id }, () => mock.deleteScene(id));

// ───────────────────────────── Settings (shell) ─────────────────────────────
/** `settings_get`; the OS registration is authoritative for launch-on-startup. */
export async function getSettings(): Promise<Settings> {
  if (!inShell) return mockMode ? call(mock.getSettings) : Promise.reject(new BackendUnavailable("settings_get"));
  const [settings, launchOnStartup] = await Promise.all([
    invoke<Settings>("settings_get"),
    isAutostartEnabled(),
  ]);
  return { ...settings, launchOnStartup };
}

/** `settings_set`; updates the OS autostart registration before persisting that preference. */
export async function setSettings(patch: Partial<Settings>): Promise<Settings> {
  if (!inShell) return mockMode ? call(() => mock.setSettings(patch)) : Promise.reject(new BackendUnavailable("settings_set"));
  if (patch.launchOnStartup !== undefined) {
    await (patch.launchOnStartup ? enableAutostart() : disableAutostart());
  }
  return invoke("settings_set", { patch });
}

/** Conflict-aware global bindings. Save-clip remains capture-owned. */
export const listHotkeys = (): Promise<HotkeyBinding[]> =>
  backend("hotkeys_list", undefined, mock.listHotkeys);
export const setHotkey = (id: HotkeyBinding["id"], combo: string): Promise<HotkeyBinding[]> =>
  backend("hotkeys_set", { id, combo }, () => mock.setHotkey(id, combo));

/** Mirrors persisted performance preferences into the shell's runtime game watcher. */
export const configurePerformance = (settings: Pick<Settings, "minimizeToTrayInGame" | "holdNotificationsInGame" | "showTrayPill">): Promise<void> =>
  inShell ? invoke("performance_configure", { settings }) : Promise.resolve();

// ───────────────────────────── Audio engine setup (shell) ─────────────────────────────

/** `engine_status` — which output devices have Serra's audio engine. */
export const getEngineStatus = (): Promise<EngineStatus> => backend("engine_status", undefined, mock.getEngineStatus);
/** `engine_enable` — turn the engine on for devices without it (Windows shows an admin prompt). */
export const enableEngine = (): Promise<EngineStatus> => backend("engine_enable", undefined, mock.enableEngine, 900);

// ───────────────────────────── Updates (shell) ─────────────────────────────

export interface UpdateInfo {
  version: string;
  notes: string | null;
}
/** The installed app's version (the shell's), or the UI package's in a browser. */
export const appVersion = (): Promise<string> =>
  inShell ? import("@tauri-apps/api/app").then((app) => app.getVersion()) : Promise.resolve("0.1.0 (preview)");
/** `updates_check` — a newer signed release, or null when up to date. */
export const checkForUpdate = (): Promise<UpdateInfo | null> => backend("updates_check", undefined, () => null, 600);
/** `updates_install` — download, verify, install and restart. */
export const installUpdate = (): Promise<void> => backend("updates_install", undefined, () => undefined, 900);

// ───────────────────────────── Events ─────────────────────────────

/** Events the Rust shell emits today. The rest still come from the mock. */
const SHELL_EVENTS: ReadonlySet<EventName> = new Set<EventName>([
  "mixer-changed",
  "endpoints-changed",
  "clip-saved",
  "buffer-changed",
  "devices-changed",
  "game-preset-changed",
  "scene-changed",
  "engine-status",
]);

/** Backend → UI events: `listen()` for shell-emitted events, the mock bus for the rest. */
export function subscribe<E extends EventName>(event: E, handler: (payload: EventMap[E]) => void): () => void {
  if (!inShell && !mockMode) return () => {};
  if (!inShell || !SHELL_EVENTS.has(event)) return mock.on(event, handler);
  let closed = false;
  const unlisten = listen<EventMap[E]>(event, (e) => handler(e.payload));
  unlisten.catch(console.error);
  return () => {
    if (closed) return;
    closed = true;
    unlisten.then((off) => off()).catch(console.error);
  };
}
