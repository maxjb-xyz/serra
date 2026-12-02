/**
 * In-memory browser-preview backend for UI work without a running Tauri shell.
 * Only src/lib/api.ts (and the dev-only mock panel via mockControls) may import this.
 */
import type {
  ActiveGamePreset,
  AudioEndpoint,
  BufferState,
  Channel,
  ChannelState,
  Clip,
  DetectedGame,
  Device,
  EventMap,
  EventName,
  GamePreset,
  GeneralPreset,
  HotkeyBinding,
  MeterFrame,
  MixerState,
  SceneState,
  Settings,
  EngineStatus,
} from "./types";
import { CHANNELS, EQ_BANDS_HZ } from "./types";

const flat = () => EQ_BANDS_HZ.map(() => 0);
const clone = <T>(v: T): T => structuredClone(v);

// ───────────────────────────── events ─────────────────────────────

type Handler<E extends EventName> = (payload: EventMap[E]) => void;
const handlers = new Map<EventName, Set<Handler<EventName>>>();

export function on<E extends EventName>(event: E, handler: Handler<E>): () => void {
  let set = handlers.get(event);
  if (!set) handlers.set(event, (set = new Set()));
  set.add(handler as Handler<EventName>);
  return () => set.delete(handler as Handler<EventName>);
}

function emit<E extends EventName>(event: E, payload: EventMap[E]) {
  handlers.get(event)?.forEach((h) => h(clone(payload)));
}

// ───────────────────────────── data ─────────────────────────────

export const endpoints: AudioEndpoint[] = [
  { id: "ep-headset", name: "Arctis Nova 7 (Game)", flow: "Render", isDefault: true, present: true },
  { id: "ep-headset-chat", name: "Arctis Nova 7 (Chat)", flow: "Render", isDefault: false, present: true },
  { id: "ep-speakers", name: "Speakers (Realtek)", flow: "Render", isDefault: false, present: true },
  { id: "ep-dac", name: "FiiO K7", flow: "Render", isDefault: false, present: true },
  { id: "ep-mic-headset", name: "Arctis Nova 7 Mic", flow: "Capture", isDefault: true, present: true },
  { id: "ep-mic-usb", name: "Shure MV7+", flow: "Capture", isDefault: false, present: true },
];

const ch = (channel: Channel, level: number, endpoint: string): ChannelState => ({
  channel,
  level,
  muted: false,
  endpoint,
  eq: { enabled: true, bandsDb: flat() },
});

const mixer: MixerState = {
  channels: [
    ch("Game", 0.78, "ep-headset"),
    ch("Chat", 0.64, "ep-headset-chat"),
    ch("Media", 0.42, "ep-headset"),
    ch("Mic", 0.7, "ep-mic-headset"),
    ch("Aux", 0.35, "ep-speakers"),
  ],
  spatial: "Off",
  mic: {
    gainDb: 6,
    gateEnabled: true,
    gateThresholdDb: -48,
    noiseSuppression: "RNNoise",
    limiterEnabled: true,
    limiterCeilingDb: -1,
  },
  monitor: {
    endpoint: "ep-headset",
    sends: { Game: 1, Chat: 1, Media: 1, Mic: 1, Aux: 1 },
  },
  appliedPreset: null,
  // Mirrors the real backend so UI work shows what users actually get. Set localStorage
  // `serra.mockAllCapabilities` to "true" to design controls that aren't live yet.
  capabilities:
    typeof localStorage !== "undefined" && localStorage.getItem("serra.mockAllCapabilities") === "true"
      ? { eq: true, spatial: true, micChain: true, chatMix: true }
      : { eq: false, spatial: false, micChain: false, chatMix: true },
};

const GENERAL: Record<GeneralPreset, { levels: Record<Channel, number>; eq: number[]; spatial: MixerState["spatial"] }> = {
  Competitive: {
    levels: { Game: 0.82, Chat: 0.7, Media: 0.2, Mic: 0.72, Aux: 0.15 },
    eq: [-3, -2, -1, 0, 0, 1, 3, 4, 3, 1],
    spatial: "WindowsSonic",
  },
  Story: {
    levels: { Game: 0.76, Chat: 0.5, Media: 0.3, Mic: 0.68, Aux: 0.25 },
    eq: [3, 2, 1, 0, 0, 0, 1, 1, 2, 2],
    spatial: "OpenHrtf",
  },
  Music: {
    levels: { Game: 0.35, Chat: 0.45, Media: 0.8, Mic: 0.6, Aux: 0.4 },
    eq: [4, 3, 1, 0, -1, 0, 1, 2, 3, 3],
    spatial: "Off",
  },
  Night: {
    levels: { Game: 0.48, Chat: 0.55, Media: 0.3, Mic: 0.66, Aux: 0.2 },
    eq: [-6, -4, -2, 0, 1, 2, 2, 0, -2, -3],
    spatial: "Off",
  },
};

export const catalog: DetectedGame[] = [
  { id: "valorant", name: "VALORANT", exe: "VALORANT-Win64-Shipping.exe", steamAppId: null, matchedBy: "Exe" },
  { id: "cs2", name: "Counter-Strike 2", exe: "cs2.exe", steamAppId: 730, matchedBy: "SteamAppId" },
  { id: "apex", name: "Apex Legends", exe: "r5apex.exe", steamAppId: 1172470, matchedBy: "SteamAppId" },
  { id: "fortnite", name: "Fortnite", exe: "FortniteClient-Win64-Shipping.exe", steamAppId: null, matchedBy: "Exe" },
  { id: "cod", name: "Call of Duty", exe: "cod.exe", steamAppId: 1938090, matchedBy: "WindowTitle" },
];

export const gamePresets: GamePreset[] = [
  {
    id: "valorant-footsteps",
    gameId: "valorant",
    name: "Footsteps + Comms",
    description: "Lifts 2–5 kHz for footsteps and abilities; ducks low rumble.",
    source: "Factory",
    levels: { Game: 0.84, Chat: 0.72, Media: 0.12 },
    gameEq: [-4, -3, -1, 0, 0, 1, 4, 5, 3, 0],
    spatial: "OpenHrtf",
  },
  {
    id: "cs2-footsteps",
    gameId: "cs2",
    name: "Footsteps",
    description: "Tight low end, forward upper mids. HRTF on.",
    source: "Factory",
    levels: { Game: 0.86, Chat: 0.68, Media: 0.1 },
    gameEq: [-5, -3, -2, 0, 1, 2, 4, 4, 2, 0],
    spatial: "OpenHrtf",
  },
  {
    id: "apex-awareness",
    gameId: "apex",
    name: "Third-party Awareness",
    description: "Wider image, gunfire clarity, softened explosions.",
    source: "Factory",
    levels: { Game: 0.8, Chat: 0.7, Media: 0.15 },
    gameEq: [-2, -2, -1, 0, 1, 2, 3, 3, 2, 1],
    spatial: "WindowsSonic",
  },
  {
    id: "fortnite-build",
    gameId: "fortnite",
    name: "Build Fights",
    description: "Footsteps and chest shimmer forward; music bed tucked.",
    source: "Factory",
    levels: { Game: 0.8, Chat: 0.66, Media: 0.12 },
    gameEq: [-2, -1, 0, 0, 0, 2, 3, 4, 4, 2],
    spatial: "WindowsSonic",
  },
  {
    id: "cod-competitive",
    gameId: "cod",
    name: "Competitive",
    description: "Footsteps up, explosions down, comms forward.",
    source: "Factory",
    levels: { Game: 0.82, Chat: 0.74, Media: 0.1 },
    gameEq: [-5, -4, -2, 0, 0, 2, 4, 4, 2, 0],
    spatial: "OpenHrtf",
  },
  {
    id: "valorant-user-night",
    gameId: "valorant",
    name: "Night (fork)",
    description: "User fork of Footsteps + Comms with gentler highs.",
    source: "User",
    levels: { Game: 0.62, Chat: 0.6, Media: 0.1 },
    gameEq: [-6, -4, -2, 0, 0, 1, 3, 3, 1, -2],
    spatial: "OpenHrtf",
  },
];

let devices: Device[] = [
  {
    id: "dev-mouse",
    name: "G502 HERO Gaming Mouse",
    vendor: "Logitech",
    kind: "Mouse",
    connection: "Wired",
    battery: null,
    charging: false,
    protocol: "Hid",
    dpi: 1600,
    dpiStages: [400, 800, 1600, 3200, 6400],
    pollingHz: 1000,
    pollingRates: [1000, 500, 250, 125],
  },
  {
    id: "dev-keyboard",
    name: "HyperX Alloy Origins",
    vendor: "HyperX",
    kind: "Keyboard",
    connection: "Wired",
    battery: null,
    charging: false,
    protocol: "OpenRgb",
    lighting: { enabled: true, brightness: 0.6, effect: "Static" },
  },
  {
    id: "dev-headset",
    name: "Razer BlackShark V2",
    vendor: "Razer",
    kind: "Headset",
    connection: "Wired",
    battery: null,
    charging: false,
    protocol: "Hid",
    sidetone: 0.3,
  },
];

const now = Date.now();
let clips: Clip[] = [
  mkClip("Clutch 1v3 on Ascent", "VALORANT", "Playing", now - 1000 * 60 * 14, 30_000, "Hotkey", 168),
  mkClip("Peak spike — B site", "VALORANT", "Playing", now - 1000 * 60 * 52, 45_000, "AudioPeak", 32),
  mkClip("Deagle one-tap", "Counter-Strike 2", null, now - 1000 * 60 * 60 * 26, 20_000, "Hotkey", 210),
  mkClip("Squad wipe", "Apex Legends", "Playing", now - 1000 * 60 * 60 * 50, 60_000, "Hotkey", 12),
  mkClip("Desktop recording", null, "Desktop", now - 1000 * 60 * 60 * 75, 90_000, "Manual", 260),
];

function mkClip(
  title: string,
  game: string | null,
  scene: string | null,
  createdAt: number,
  durationMs: number,
  trigger: Clip["trigger"],
  thumbSeed: number,
): Clip {
  const id = `clip-${createdAt.toString(36)}`;
  return {
    id,
    title,
    game,
    scene,
    createdAt,
    durationMs,
    sizeBytes: Math.round((durationMs / 1000) * 1.6e6),
    path: `C:\\Users\\you\\Videos\\Serra\\${id}.mp4`,
    trigger,
    thumbSeed,
  };
}

const buffer: BufferState = {
  armed: true,
  lengthSecs: 60,
  encoder: "Nvenc",
  filledSecs: 60,
  hotkey: "Alt+F10",
  savePath: "C:\\Users\\you\\Videos\\Serra",
};

const scenes: SceneState = {
  enabled: false,
  active: "playing",
  scenes: [
    { id: "playing", name: "Playing", builtin: true, overrides: ["Sound", "Devices"], gamePresetId: null, autoGames: ["valorant", "cs2", "apex"] },
    { id: "in-queue", name: "In Queue", builtin: true, overrides: ["Sound"], gamePresetId: null, autoGames: [] },
    { id: "stream-record", name: "Stream/Record", builtin: true, overrides: ["Sound", "Clips"], gamePresetId: null, autoGames: [] },
    { id: "desktop", name: "Desktop", builtin: true, overrides: ["Sound", "Devices"], gamePresetId: null, autoGames: [] },
  ],
};

let settings: Settings = {
  firstRunCompleted: false,
  minimizeToTrayInGame: true,
  holdNotificationsInGame: true,
  showTrayPill: true,
  autoApplyGamePresets: true,
  motion: "System",
  launchOnStartup: false,
};

let hotkeys = [
  { id: "save-clip", label: "Save replay clip", combo: buffer.hotkey },
  { id: "toggle-mute", label: "Toggle Game mute", combo: "Ctrl+Alt+M" },
  { id: "switch-scene", label: "Switch scene", combo: "Ctrl+Alt+S" },
] as HotkeyBinding[];

let activeGame: ActiveGamePreset | null = null;

// ───────────────────────────── helpers ─────────────────────────────

const chan = (c: Channel) => {
  const found = mixer.channels.find((x) => x.channel === c);
  if (!found) throw new Error(`unknown channel ${c}`);
  return found;
};
const mixerChanged = () => emit("mixer-changed", mixer);
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

// ───────────────────────────── audio ─────────────────────────────

export const getMixerState = () => clone(mixer);
export const getEndpoints = () => clone(endpoints);
export const getGamePresets = () => clone(gamePresets);

export function setChannelLevel(c: Channel, level: number) {
  chan(c).level = clamp(level, 0, 1);
  mixer.appliedPreset = null;
  return clone(chan(c));
}
export function toggleMute(c: Channel) {
  chan(c).muted = !chan(c).muted;
  return clone(chan(c));
}
export function setChannelEndpoint(c: Channel, endpoint: string) {
  chan(c).endpoint = endpoint;
  return clone(chan(c));
}
export function setEqBand(c: Channel, band: number, db: number) {
  const eq = chan(c).eq;
  if (band >= 0 && band < eq.bandsDb.length) eq.bandsDb[band] = clamp(db, -12, 12);
  mixer.appliedPreset = null;
  return clone(chan(c));
}
export function setEqEnabled(c: Channel, enabled: boolean) {
  chan(c).eq.enabled = enabled;
  return clone(chan(c));
}
export function resetEq(c: Channel) {
  chan(c).eq.bandsDb = flat();
  return clone(chan(c));
}
export function setSpatial(mode: MixerState["spatial"]) {
  mixer.spatial = mode;
  return clone(mixer);
}
export function setMicChain(patch: Partial<MixerState["mic"]>) {
  mixer.mic = { ...mixer.mic, ...patch };
  return clone(mixer.mic);
}
export function setMonitor(patch: Partial<MixerState["monitor"]>) {
  mixer.monitor = { ...mixer.monitor, ...patch, sends: { ...mixer.monitor.sends, ...patch.sends } };
  return clone(mixer.monitor);
}

export function applyGeneralPreset(p: GeneralPreset) {
  const g = GENERAL[p];
  for (const c of CHANNELS) chan(c).level = g.levels[c];
  chan("Game").eq.bandsDb = [...g.eq];
  mixer.spatial = g.spatial;
  mixer.appliedPreset = { kind: "General", preset: p };
  mixerChanged();
  return clone(mixer);
}

export function applyGamePreset(id: string) {
  const p = gamePresets.find((x) => x.id === id);
  if (!p) throw new Error(`unknown preset ${id}`);
  for (const [c, v] of Object.entries(p.levels)) chan(c as Channel).level = v;
  chan("Game").eq.bandsDb = [...p.gameEq];
  mixer.spatial = p.spatial;
  mixer.appliedPreset = { kind: "Game", presetId: id };
  if (activeGame && activeGame.game.id === p.gameId) {
    activeGame = { ...activeGame, preset: p, autoApplied: false };
    emit("game-preset-changed", activeGame);
  }
  mixerChanged();
  return clone(mixer);
}

// ───────────────────────────── detect ─────────────────────────────

export const getActiveGamePreset = () => clone(activeGame);
export const getCatalog = () => clone(catalog);

export function dismissGamePreset() {
  activeGame = activeGame ? { ...activeGame, preset: null } : null;
  emit("game-preset-changed", activeGame);
  return clone(activeGame);
}

// ───────────────────────────── capture ─────────────────────────────

export const getClipLibrary = () => clone(clips);
export const getBufferState = () => clone(buffer);

const CLIP_TITLES = ["Clip", "Highlight", "Nice shot", "Round win", "Ace attempt", "Retake"];

export function saveClip(trigger: Clip["trigger"] = "Hotkey") {
  const t = Date.now();
  const c = mkClip(
    `${CLIP_TITLES[Math.floor(Math.random() * CLIP_TITLES.length)]} ${new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`,
    activeGame?.game.name ?? null,
    scenes.enabled ? (scenes.scenes.find((s) => s.id === scenes.active)?.name ?? null) : null,
    t,
    Math.min(buffer.filledSecs, buffer.lengthSecs) * 1000,
    trigger,
    Math.floor(Math.random() * 360),
  );
  clips = [c, ...clips];
  emit("clip-saved", c);
  return clone(c);
}
export function deleteClip(id: string) {
  clips = clips.filter((c) => c.id !== id);
  return clone(clips);
}
export function renameClip(id: string, title: string) {
  clips = clips.map((c) => (c.id === id ? { ...c, title } : c));
  return clone(clips);
}
export function setBuffer(patch: Partial<BufferState>) {
  Object.assign(buffer, patch);
  if (!buffer.armed) buffer.filledSecs = 0;
  emit("buffer-changed", buffer);
  return clone(buffer);
}

// Rolling buffer fill: refills after re-arming.
setInterval(() => {
  if (buffer.armed && buffer.filledSecs < buffer.lengthSecs) {
    buffer.filledSecs = Math.min(buffer.lengthSecs, buffer.filledSecs + 1);
    emit("buffer-changed", buffer);
  }
}, 1000);

// ───────────────────────────── devices ─────────────────────────────

export const getDevices = () => clone(devices);
export function updateDevice(id: string, patch: Partial<Device>) {
  devices = devices.map((d) => (d.id === id ? { ...d, ...patch } : d));
  emit("devices-changed", devices);
  return clone(devices);
}

// ───────────────────────────── scenes ─────────────────────────────

export const getSceneState = () => clone(scenes);
export function toggleScene(enabled?: boolean) {
  scenes.enabled = enabled ?? !scenes.enabled;
  emit("scene-changed", scenes);
  return clone(scenes);
}
export function setActiveScene(id: string | null) {
  scenes.active = id;
  const sc = scenes.scenes.find((s) => s.id === id);
  // A scene only touches the pillars it overrides.
  if (scenes.enabled && sc?.overrides.includes("Sound") && sc.gamePresetId) applyGamePreset(sc.gamePresetId);
  emit("scene-changed", scenes);
  return clone(scenes);
}
export function updateScene(id: string, patch: Partial<SceneState["scenes"][number]>) {
  scenes.scenes = scenes.scenes.map((s) => (s.id === id ? { ...s, ...patch } : s));
  emit("scene-changed", scenes);
  return clone(scenes);
}
export function createScene(name: string) {
  const id = `scene-${Date.now().toString(36)}`;
  scenes.scenes = [...scenes.scenes, { id, name, builtin: false, overrides: ["Sound"], gamePresetId: null, autoGames: [] }];
  emit("scene-changed", scenes);
  return clone(scenes);
}
export function captureScene(id: string) {
  scenes.scenes = scenes.scenes.map((s) =>
    s.id === id ? { ...s, snapshots: Object.fromEntries(s.overrides.map((pillar) => [pillar, {}])) } : s,
  );
  emit("scene-changed", scenes);
  return clone(scenes);
}
export function deleteScene(id: string) {
  scenes.scenes = scenes.scenes.filter((s) => s.id !== id || s.builtin);
  if (scenes.active === id) scenes.active = null;
  emit("scene-changed", scenes);
  return clone(scenes);
}

// ───────────────────────────── audio engine setup ─────────────────────────────

const engine: EngineStatus = {
  available: true,
  devices: [
    { id: "{0.0.0}.{headset}", name: "Headphones (Razer BlackShark V2)", enabled: true, enhancementsOff: false },
    { id: "{0.0.0}.{speakers}", name: "Speakers (Realtek Audio)", enabled: false, enhancementsOff: false },
  ],
};
export const getEngineStatus = () => clone(engine);
export function enableEngine() {
  engine.devices = engine.devices.map((device) => ({ ...device, enabled: true }));
  return clone(engine);
}

// ───────────────────────────── settings ─────────────────────────────

export const getSettings = () => clone(settings);
export function setSettings(patch: Partial<Settings>) {
  settings = { ...settings, ...patch };
  return clone(settings);
}

export const listHotkeys = () => clone(hotkeys);
export function setHotkey(id: HotkeyBinding["id"], combo: string) {
  const conflict = hotkeys.find((binding) => binding.id !== id && binding.combo === combo);
  if (conflict) throw new Error(`${combo} is already assigned to ${conflict.label}`);
  hotkeys = hotkeys.map((binding) => binding.id === id ? { ...binding, combo } : binding);
  return clone(hotkeys);
}

// ───────────────────────────── mock-only controls ─────────────────────────────
// These simulate things the backend observes on its own (game launch, device
// unplug). They're used by the dev panel and are NOT part of the real API.

export function simulateGameDetected(gameId: string | null) {
  const game = catalog.find((g) => g.id === gameId) ?? null;
  if (!game) {
    activeGame = null;
    emit("game-preset-changed", null);
    return;
  }
  const preset = gamePresets.find((p) => p.gameId === game.id && p.source === "Factory") ?? null;
  activeGame = { game, preset, autoApplied: settings.autoApplyGamePresets && !!preset };
  if (activeGame.autoApplied && preset) {
    applyGamePreset(preset.id);
    activeGame = { ...activeGame, autoApplied: true };
  }
  if (scenes.enabled) {
    const auto = scenes.scenes.find((s) => s.autoGames.includes(game.id));
    if (auto) setActiveScene(auto.id);
  }
  emit("game-preset-changed", activeGame);
}

export function simulateDeviceConnection(id: string, connected: boolean) {
  const d = devices.find((x) => x.id === id);
  if (!d) return;
  const restore: Device["connection"] = d.kind === "Keyboard" ? "Wired" : "Wireless";
  updateDevice(id, { connection: connected ? restore : "Disconnected" });
  // Remember the endpoint and rebind when it returns.
  if (d.kind === "Headset") {
    for (const e of endpoints) if (e.id.startsWith("ep-headset") || e.id === "ep-mic-headset") e.present = connected;
    emit("endpoints-changed", endpoints);
  }
}

let forceClip = 0;
export function simulateClipping() {
  forceClip = performance.now() + 1200;
}

// ───────────────────────────── meters ─────────────────────────────
// A per-channel random walk + slow sine envelope, post-fader. The real backend
// will stream MeterFrames from WASAPI loopback / capture at ~60 Hz.

const walk: Record<Channel, number> = { Game: 0.5, Chat: 0.3, Media: 0.4, Mic: 0.2, Aux: 0.3 };
const character: Record<Channel, { base: number; jitter: number; speed: number; burst: number }> = {
  Game: { base: 0.62, jitter: 0.18, speed: 0.9, burst: 0.025 },
  Chat: { base: 0.38, jitter: 0.25, speed: 2.2, burst: 0.0 },
  Media: { base: 0.55, jitter: 0.08, speed: 0.4, burst: 0.0 },
  Mic: { base: 0.42, jitter: 0.3, speed: 3.1, burst: 0.0 },
  Aux: { base: 0.3, jitter: 0.1, speed: 0.6, burst: 0.0 },
};
// Chat and mic speak in phrases; gate closes between them.
const talk: Record<"Chat" | "Mic", { on: boolean; until: number }> = {
  Chat: { on: false, until: 0 },
  Mic: { on: false, until: 0 },
};

export function nextMeterFrames(t: number): MeterFrame[] {
  return mixer.channels.map((s) => {
    const k = character[s.channel];
    walk[s.channel] = clamp(walk[s.channel] + (Math.random() - 0.5) * k.jitter, 0.05, 1);
    let env = k.base * (0.75 + 0.25 * Math.sin((t / 1000) * k.speed + s.channel.length)) * (0.6 + 0.4 * walk[s.channel]);
    if (s.channel === "Chat" || s.channel === "Mic") {
      const st = talk[s.channel];
      if (t > st.until) {
        st.on = !st.on;
        st.until = t + (st.on ? 600 + Math.random() * 2200 : 400 + Math.random() * 2600);
      }
      if (!st.on) env *= 0.04;
    }
    if (Math.random() < k.burst) env = Math.min(1.05, env * 1.9); // gunshots
    if (s.channel === "Game" && t < forceClip) env = 1.08;
    const fader = s.muted ? 0 : s.level;
    const g = fader * (s.channel === "Game" && t < forceClip ? 1 / Math.max(0.3, s.level) : 1.15);
    const stereo = s.channel === "Mic" ? 0 : 0.08;
    return {
      channel: s.channel,
      peakL: Math.max(0, env * g * (1 + (Math.random() - 0.5) * stereo)),
      peakR: Math.max(0, env * g * (1 + (Math.random() - 0.5) * stereo)),
    };
  });
}
