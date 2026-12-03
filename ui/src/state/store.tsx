import { errorText, notify } from "../lib/notify";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as api from "../lib/api";
import type {
  ActiveGamePreset,
  AudioEndpoint,
  BufferState,
  Channel,
  ChannelState,
  Clip,
  DetectedGame,
  Device,
  GamePreset,
  GeneralPreset,
  MicChain,
  MixerState,
  MonitorMix,
  Scene,
  SceneState,
  Settings,
  SpatialMode,
} from "../lib/types";

/**
 * App state: a thin cache of backend state plus UI-only flags.
 * Controls update optimistically and reconcile with the API response.
 * Meter levels deliberately do NOT live here (see canvas/meterBus).
 */
interface Data {
  mixer: MixerState;
  endpoints: AudioEndpoint[];
  gamePresets: GamePreset[];
  /** Known-game catalog (serra-detect), used for names and scene auto-rules. */
  games: DetectedGame[];
  devices: Device[];
  clips: Clip[];
  buffer: BufferState;
  activeGame: ActiveGamePreset | null;
  scenes: SceneState;
  settings: Settings;
}

interface Ui {
  /** Bumped on every preset/scene apply; drives the 250ms cross-fade. */
  applyEpoch: number;
  /** Which pillars the last apply touched (only those cross-fade). */
  applyTouchedSound: boolean;
  applyTouchedDevices: boolean;
  /** Bumped on clip save; drives the one-shot flash. */
  clipFlashEpoch: number;
  lastSavedClipId: string | null;
  minimized: boolean;
  devPanel: boolean;
  /** Chip dismissed for this detection (cleared when the game changes). */
  chipDismissedFor: string | null;
}

interface Store extends Data {
  ui: Ui;
  channel: (c: Channel) => ChannelState;
  setLevel: (c: Channel, level: number) => void;
  toggleMute: (c: Channel) => void;
  setEndpoint: (c: Channel, endpoint: string) => void;
  setEqBand: (c: Channel, band: number, db: number) => void;
  setEqEnabled: (c: Channel, enabled: boolean) => void;
  resetEq: (c: Channel) => void;
  setSpatial: (m: SpatialMode) => void;
  setMic: (patch: Partial<MicChain>) => void;
  setMonitor: (patch: Partial<MonitorMix>) => void;
  applyGeneralPreset: (p: GeneralPreset) => void;
  applyGamePreset: (id: string) => void;
  dismissGameChip: () => void;
  saveClip: (trigger?: Clip["trigger"]) => void;
  deleteClip: (id: string) => void;
  renameClip: (id: string, title: string) => void;
  setBuffer: (patch: Partial<BufferState>) => void;
  updateDevice: (id: string, patch: Partial<Device>) => void;
  toggleScenes: (enabled?: boolean) => void;
  setActiveScene: (id: string | null) => void;
  updateScene: (id: string, patch: Partial<Scene>) => void;
  createScene: (name: string) => void;
  deleteScene: (id: string) => void;
  captureScene: (id: string) => void;
  setSettings: (patch: Partial<Settings>) => void;
  setMinimized: (v: boolean) => void;
  setDevPanel: (v: boolean) => void;
}

const Ctx = createContext<Store | null>(null);

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("useStore outside <StoreProvider>");
  return s;
}

const report = (e: unknown) => {
  console.error("[serra] api error", e);
  notify(errorText(e));
};

export function StoreProvider({ children, fallback }: { children: ReactNode; fallback?: ReactNode }) {
  const [data, setData] = useState<Data | null>(null);
  const [ui, setUi] = useState<Ui>({
    applyEpoch: 0,
    applyTouchedSound: false,
    applyTouchedDevices: false,
    clipFlashEpoch: 0,
    lastSavedClipId: null,
    minimized: false,
    devPanel: false,
    chipDismissedFor: null,
  });
  const dataRef = useRef(data);
  dataRef.current = data;

  const patch = useCallback((fn: (d: Data) => Partial<Data>) => {
    setData((d) => (d ? { ...d, ...fn(d) } : d));
  }, []);
  const patchUi = useCallback((p: Partial<Ui> | ((u: Ui) => Partial<Ui>)) => {
    setUi((u) => ({ ...u, ...(typeof p === "function" ? p(u) : p) }));
  }, []);

  // Initial load.
  useEffect(() => {
    let alive = true;
    Promise.all([
      api.getMixerState(),
      api.getAudioEndpoints(),
      api.getGamePresets(),
      api.getGameCatalog(),
      api.getDevices(),
      api.getClipLibrary(),
      api.getBufferState(),
      api.getActiveGamePreset(),
      api.getSceneState(),
      api.getSettings(),
    ])
      .then(([mixer, endpoints, gamePresets, games, devices, clips, buffer, activeGame, scenes, settings]) => {
        if (alive) setData({ mixer, endpoints, gamePresets, games, devices, clips, buffer, activeGame, scenes, settings });
      })
      .catch(report);
    return () => {
      alive = false;
    };
  }, []);

  // Backend events.
  useEffect(() => {
    const offs = [
      api.subscribe("mixer-changed", (mixer) => {
        patch(() => ({ mixer }));
        patchUi((u) => ({ applyEpoch: u.applyEpoch + 1, applyTouchedSound: true, applyTouchedDevices: false }));
      }),
      api.subscribe("endpoints-changed", (endpoints) => patch(() => ({ endpoints }))),
      api.subscribe("devices-changed", (devices) => patch(() => ({ devices }))),
      api.subscribe("buffer-changed", (buffer) => patch(() => ({ buffer }))),
      api.subscribe("clip-saved", (clip) => {
        patch((d) => ({ clips: d.clips.some((c) => c.id === clip.id) ? d.clips : [clip, ...d.clips] }));
        patchUi((u) => ({ clipFlashEpoch: u.clipFlashEpoch + 1, lastSavedClipId: clip.id }));
      }),
      api.subscribe("game-preset-changed", (activeGame) => {
        if (dataRef.current?.activeGame?.game.id !== activeGame?.game.id) patchUi({ chipDismissedFor: null });
        patch(() => ({ activeGame }));
      }),
      api.subscribe("scene-changed", (scenes) => {
        const prev = dataRef.current?.scenes;
        patch(() => ({ scenes }));
        const switched = scenes.enabled && (prev?.active !== scenes.active || !prev?.enabled);
        const overrides = scenes.scenes.find((s) => s.id === scenes.active)?.overrides ?? [];
        if (switched && (overrides.includes("Sound") || overrides.includes("Devices"))) {
          patchUi((u) => ({
            applyEpoch: u.applyEpoch + 1,
            applyTouchedSound: overrides.includes("Sound"),
            applyTouchedDevices: overrides.includes("Devices"),
          }));
        }
      }),
    ];
    return () => offs.forEach((off) => off());
  }, [patch, patchUi]);

  // Reflect the motion preference on <html> for CSS (see theme/index.css).
  const motionPref = data?.settings.motion;
  useEffect(() => {
    const el = document.documentElement;
    if (!motionPref || motionPref === "System") el.removeAttribute("data-motion");
    else el.setAttribute("data-motion", motionPref === "Reduced" ? "reduced" : "full");
  }, [motionPref]);

  const store = useMemo<Store | null>(() => {
    if (!data) return null;

    const setChannel = (c: Channel, fn: (s: ChannelState) => ChannelState) =>
      patch((d) => ({ mixer: { ...d.mixer, channels: d.mixer.channels.map((s) => (s.channel === c ? fn(s) : s)) } }));
    const reconcile = (cs: ChannelState) => setChannel(cs.channel, () => cs);

    return {
      ...data,
      ui,
      channel: (c) => data.mixer.channels.find((s) => s.channel === c)!,

      setLevel: (c, level) => {
        setChannel(c, (s) => ({ ...s, level }));
        patch((d) => ({ mixer: { ...d.mixer, appliedPreset: null } }));
        api.setChannelLevel(c, level).catch(report);
      },
      toggleMute: (c) => {
        setChannel(c, (s) => ({ ...s, muted: !s.muted }));
        api.toggleMute(c).then(reconcile, report);
      },
      setEndpoint: (c, endpoint) => {
        setChannel(c, (s) => ({ ...s, endpoint }));
        api.setChannelEndpoint(c, endpoint).then(reconcile, report);
      },
      setEqBand: (c, band, db) => {
        setChannel(c, (s) => ({ ...s, eq: { ...s.eq, bandsDb: s.eq.bandsDb.map((v, i) => (i === band ? db : v)) } }));
        patch((d) => ({ mixer: { ...d.mixer, appliedPreset: null } }));
        api.setEqBand(c, band, db).catch(report);
      },
      setEqEnabled: (c, enabled) => {
        setChannel(c, (s) => ({ ...s, eq: { ...s.eq, enabled } }));
        api.setEqEnabled(c, enabled).then(reconcile, report);
      },
      resetEq: (c) => api.resetEq(c).then(reconcile, report),
      setSpatial: (spatial) => {
        patch((d) => ({ mixer: { ...d.mixer, spatial } }));
        api.setSpatial(spatial).catch(report);
      },
      setMic: (p) => {
        patch((d) => ({ mixer: { ...d.mixer, mic: { ...d.mixer.mic, ...p } } }));
        api.setMicChain(p).catch(report);
      },
      setMonitor: (p) => {
        patch((d) => ({
          mixer: { ...d.mixer, monitor: { ...d.mixer.monitor, ...p, sends: { ...d.mixer.monitor.sends, ...p.sends } } },
        }));
        api.setMonitor(p).catch(report);
      },
      // Preset applies come back through "mixer-changed", which drives the cross-fade.
      applyGeneralPreset: (p) => void api.applyGeneralPreset(p).catch(report),
      applyGamePreset: (id) => {
        patchUi({ chipDismissedFor: null });
        api.applyGamePreset(id).catch(report);
      },
      dismissGameChip: () => patchUi({ chipDismissedFor: data.activeGame?.game.id ?? null }),

      saveClip: (trigger = "Manual") => void api.saveClip(trigger).catch(report),
      deleteClip: (id) => {
        patch((d) => ({ clips: d.clips.filter((c) => c.id !== id) }));
        api.deleteClip(id).catch(report);
      },
      renameClip: (id, title) => {
        patch((d) => ({ clips: d.clips.map((c) => (c.id === id ? { ...c, title } : c)) }));
        api.renameClip(id, title).catch(report);
      },
      setBuffer: (p) => {
        patch((d) => ({ buffer: { ...d.buffer, ...p } }));
        api.setBuffer(p).then((buffer) => patch(() => ({ buffer })), report);
      },

      updateDevice: (id, p) => {
        patch((d) => ({ devices: d.devices.map((x) => (x.id === id ? { ...x, ...p } : x)) }));
        api.updateDevice(id, p).catch(report);
      },

      toggleScenes: (enabled) => void api.toggleScene(enabled).catch(report),
      setActiveScene: (id) => void api.setActiveScene(id).catch(report),
      updateScene: (id, p) => {
        patch((d) => ({ scenes: { ...d.scenes, scenes: d.scenes.scenes.map((s) => (s.id === id ? { ...s, ...p } : s)) } }));
        api.updateScene(id, p).catch(report);
      },
      createScene: (name) => void api.createScene(name).catch(report),
      deleteScene: (id) => void api.deleteScene(id).catch(report),
      captureScene: (id) => void api.captureScene(id).catch(report),

      setSettings: (p) => {
        patch((d) => ({ settings: { ...d.settings, ...p } }));
        api.setSettings(p).then(
          (settings) => patch(() => ({ settings })),
          (error) => {
            patch(() => ({ settings: data.settings }));
            report(error);
          },
        );
      },
      setMinimized: (minimized) => patchUi({ minimized }),
      setDevPanel: (devPanel) => patchUi({ devPanel }),
    };
  }, [data, ui, patch, patchUi]);

  if (!store) return <>{fallback}</>;
  return <Ctx.Provider value={store}>{children}</Ctx.Provider>;
}
