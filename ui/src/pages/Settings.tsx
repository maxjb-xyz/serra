import { Card, CardHeader, Field, Kbd, PageHeader, Segmented, Toggle } from "../components/ui";
import type { Settings } from "../lib/types";
import { useStore } from "../state/store";

export function SettingsPage() {
  const s = useStore();
  const st = s.settings;
  const set = (p: Partial<Settings>) => s.setSettings(p);
  return (
    <div className="mx-auto max-w-[880px] space-y-4 p-5">
      <PageHeader title="Settings" />

      <Card>
        <CardHeader title="While a game is focused" meta="Performance-friendly defaults" />
        <div className="px-3.5 py-2">
          <Field label="Minimize to tray" hint="Shrink out of the way when a game takes focus">
            <Toggle label="Minimize to tray in game" checked={st.minimizeToTrayInGame} onChange={(v) => set({ minimizeToTrayInGame: v })} />
          </Field>
          <Field label="Hold notifications" hint="Defer non-essential updates and toasts">
            <Toggle label="Hold notifications in game" checked={st.holdNotificationsInGame} onChange={(v) => set({ holdNotificationsInGame: v })} />
          </Field>
          <Field label="Tray pill" hint="Slim buffer state + clip toast, no focus steal">
            <Toggle label="Show tray pill" checked={st.showTrayPill} onChange={(v) => set({ showTrayPill: v })} />
          </Field>
        </div>
      </Card>

      <Card>
        <CardHeader title="Sound" />
        <div className="px-3.5 py-2">
          <Field label="Auto-apply per-game presets" hint="When a known game launches; works with scenes off">
            <Toggle label="Auto-apply per-game presets" checked={st.autoApplyGamePresets} onChange={(v) => set({ autoApplyGamePresets: v })} />
          </Field>
        </div>
      </Card>

      <Card>
        <CardHeader title="Hotkeys" />
        <div className="px-3.5 py-2">
          <Field label="Save clip" hint="Global, works in fullscreen games">
            <Kbd>{s.buffer.hotkey}</Kbd>
          </Field>
          <Field label="Mute mic" hint="Not bound">
            <Kbd>—</Kbd>
          </Field>
        </div>
      </Card>

      <Card>
        <CardHeader title="App" />
        <div className="px-3.5 py-2">
          <Field label="Motion" hint="System follows prefers-reduced-motion. Reduced still switches state, skips flourishes.">
            <Segmented size="sm" label="Motion" value={st.motion} options={["System", "Reduced", "Full"] as const} onChange={(motion) => set({ motion })} />
          </Field>
          <Field label="Launch on startup">
            <Toggle label="Launch on startup" checked={st.launchOnStartup} onChange={(v) => set({ launchOnStartup: v })} />
          </Field>
          <Field label="Version" hint="GPL-2.0-or-later · no account, no ads">
            <span className="font-mono text-2xs text-muted">0.1.0 · UI mock build</span>
          </Field>
        </div>
      </Card>
    </div>
  );
}
