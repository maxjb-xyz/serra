import { Check } from "lucide-react";
import { useEffect, useState } from "react";
import { PageTitle } from "../components/AppShell";
import { Panel, Segmented, Toggle } from "../components/ui";
import { ACCENT_SWATCHES, isValidHex, loadAccent, saveAccent, saveBackgroundDensity } from "../theme/accent";
import { useStore } from "../state/store";
import { listHotkeys, setBuffer, setHotkey, type HotkeyBinding } from "../lib/api";

const BACKGROUNDS = ["Off", "Subtle", "Normal", "Bold"] as const;
const DENSITY: Record<(typeof BACKGROUNDS)[number], number> = { Off: 0, Subtle: 0.4, Normal: 0.75, Bold: 1 };
export function SettingsPage() {
  const store = useStore();
  const [accent, setAccent] = useState(loadAccent());
  const [custom, setCustom] = useState(loadAccent());
  const currentDensity = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--ascii-density")) || 0;
  const initialBg = BACKGROUNDS.reduce((best, item) => Math.abs(DENSITY[item] - currentDensity) < Math.abs(DENSITY[best] - currentDensity) ? item : best, "Normal" as (typeof BACKGROUNDS)[number]);
  const [background, setBackground] = useState<(typeof BACKGROUNDS)[number]>(initialBg);
  const [hotkeys, setHotkeys] = useState<HotkeyBinding[]>([]);
  useEffect(() => { listHotkeys().then(setHotkeys, console.error); }, []);
  const chooseAccent = (hex: string) => { saveAccent(hex); setAccent(hex.toLowerCase()); setCustom(hex.toLowerCase()); };
  const chooseBackground = (value: (typeof BACKGROUNDS)[number]) => { setBackground(value); saveBackgroundDensity(DENSITY[value]); };
  return <><PageTitle>Settings</PageTitle><div className="grid gap-5">
    <Panel title="Appearance"><div className="grid gap-6 p-5"><Setting label="Accent" hint="Used for navigation, controls, focus, and the background field"><div className="flex items-center gap-2">{ACCENT_SWATCHES.map((color) => <button key={color} type="button" aria-label={`Use accent ${color}`} aria-pressed={accent === color} onClick={() => chooseAccent(color)} className="relative size-8 rounded-full border border-white/15 focus-visible:ring-2 focus-visible:ring-accent" style={{ background: color }}>{accent === color && <Check size={14} className="absolute inset-0 m-auto text-black" />}</button>)}<input aria-label="Custom accent hex" value={custom} onChange={(event) => { const value = event.target.value; setCustom(value); if (isValidHex(value)) chooseAccent(value); }} className={`ml-2 h-9 w-28 rounded-lg border bg-input px-2 font-mono text-xs uppercase ${isValidHex(custom) ? "border-white/10" : "border-danger text-danger"}`} /></div></Setting>
      <Setting label="Background" hint="Intensity of the animated ASCII field"><Segmented options={BACKGROUNDS} value={background} onChange={chooseBackground} label="Background intensity" /></Setting></div></Panel>
    <Panel title="General"><div className="divide-y divide-white/6 px-5"><Setting label="Start with Windows" hint="Launch Serra when you sign in"><Toggle checked={store.settings.launchOnStartup} onChange={(launchOnStartup) => store.setSettings({ launchOnStartup })} label="Start with Windows" /></Setting><Setting label="Apply game presets automatically" hint="Switch audio when Serra detects a supported game"><Toggle checked={store.settings.autoApplyGamePresets} onChange={(autoApplyGamePresets) => store.setSettings({ autoApplyGamePresets })} label="Apply game presets automatically" /></Setting><Setting label="Minimize to tray" hint="Keep Serra running quietly while you play"><Toggle checked={store.settings.minimizeToTrayInGame} onChange={(minimizeToTrayInGame) => store.setSettings({ minimizeToTrayInGame })} label="Minimize to tray" /></Setting><Setting label="Clip-saved toast" hint="Show a confirmation after saving a clip"><Toggle checked={store.settings.showTrayPill} onChange={(showTrayPill) => store.setSettings({ showTrayPill })} label="Clip-saved toast" /></Setting></div></Panel>
    <Panel title="Hotkeys"><div className="divide-y divide-white/6 px-5"><Hotkey label="Save replay clip" value={store.buffer.hotkey} onChange={async (combo) => { await setBuffer({ hotkey: combo }); }} /><Hotkey label="Toggle Game mute" value={hotkeys.find((item) => item.id === "toggle-mute")?.combo ?? "Loading…"} onChange={async (combo) => setHotkeys(await setHotkey("toggle-mute", combo))} /><Hotkey label="Switch scene" value={hotkeys.find((item) => item.id === "switch-scene")?.combo ?? "Loading…"} onChange={async (combo) => setHotkeys(await setHotkey("switch-scene", combo))} /></div></Panel>
    <Panel title="About"><div className="p-5"><div className="font-semibold">Serra 0.1.0</div><div className="mt-1 text-xs text-fg-muted">GPL-2.0-or-later</div></div></Panel>
  </div></>;
}
function Setting({ label, hint, children }: { label: string; hint: string; children: React.ReactNode }) { return <div className="flex min-h-16 items-center gap-5 py-3"><div className="min-w-0 flex-1"><div className="font-medium">{label}</div><div className="text-xs text-fg-muted">{hint}</div></div>{children}</div>; }
function Hotkey({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => Promise<unknown> }) { const [capturing, setCapturing] = useState(false); const [error, setError] = useState<string>(); return <div className="flex min-h-14 items-center gap-3"><span className="flex-1">{label}{error && <span className="mt-0.5 block text-xs text-danger">{error}</span>}</span><button type="button" onClick={() => { setError(undefined); setCapturing(true); }} onKeyDown={(event) => { if (!capturing || ["Control", "Alt", "Shift", "Meta"].includes(event.key)) return; event.preventDefault(); const combo = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", event.key].filter(Boolean).join("+"); setCapturing(false); onChange(combo).catch((reason: unknown) => setError(reason instanceof Error ? reason.message : String(reason))); }} className={`min-w-28 rounded-lg border bg-input px-3 py-2 font-mono text-xs focus-visible:ring-2 focus-visible:ring-accent ${error ? "border-danger text-danger" : "border-white/10 text-fg-muted"}`}>{capturing ? "Press keys…" : value}</button></div>; }
