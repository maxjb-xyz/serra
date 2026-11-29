import { X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { mockCatalog, simulateClipping, simulateDeviceConnection, simulateGameDetected } from "../lib/mockControls";
import { useStore } from "../state/store";
import { motionSpec } from "../theme/tokens";
import { Button, Select, Toggle } from "./ui";

/** Floating mock controls for demoing backend-driven states. Toggle with ` or the title bar. */
export function DevPanel() {
  const s = useStore();
  const open = s.ui.devPanel;
  return (
    <AnimatePresence>
      {open && (
        <motion.aside
          aria-label="Mock controls"
          initial={{ opacity: 0, y: motionSpec.rise.y }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: motionSpec.rise.y }}
          transition={motionSpec.rise}
          className="fixed bottom-4 left-[84px] z-40 w-64 rounded-lg border border-border/60 bg-surface/95 p-3 text-xs shadow-[0_12px_32px_-12px_var(--color-bg)] backdrop-blur"
        >
          <div className="mb-2 flex items-center">
            <span className="font-mono text-2xs tracking-wider text-muted uppercase">Mock backend</span>
            <button type="button" aria-label="Close mock controls" className="ml-auto text-muted hover:text-text" onClick={() => s.setDevPanel(false)}>
              <X className="size-3.5" />
            </button>
          </div>
          <div className="space-y-2.5">
            <label className="block space-y-1">
              <span className="text-2xs text-muted">Detected game</span>
              <Select value={s.activeGame?.game.id ?? ""} onChange={(e) => simulateGameDetected(e.target.value || null)}>
                <option value="">None (desktop)</option>
                {mockCatalog.map((g) => (
                  <option key={g.id} value={g.id}>
                    {g.name}
                  </option>
                ))}
              </Select>
            </label>
            <div className="flex items-center justify-between">
              <span>Scenes enabled</span>
              <Toggle label="Scenes enabled" checked={s.scenes.enabled} onChange={(v) => s.toggleScenes(v)} />
            </div>
            {s.scenes.enabled && (
              <Select aria-label="Active scene" value={s.scenes.active ?? ""} onChange={(e) => s.setActiveScene(e.target.value || null)}>
                <option value="">No active scene</option>
                {s.scenes.scenes.map((sc) => (
                  <option key={sc.id} value={sc.id}>
                    {sc.name}
                  </option>
                ))}
              </Select>
            )}
            <div className="space-y-1">
              <span className="text-2xs text-muted">Device connection</span>
              {s.devices.map((d) => (
                <div key={d.id} className="flex items-center justify-between">
                  <span className="truncate">{d.name}</span>
                  <Toggle
                    label={`${d.name} connected`}
                    checked={d.connection !== "Disconnected"}
                    onChange={(v) => simulateDeviceConnection(d.id, v)}
                  />
                </div>
              ))}
            </div>
            <div className="flex flex-wrap gap-1.5 pt-1">
              <Button size="sm" variant="clip" onClick={() => s.saveClip("Hotkey")} disabled={!s.buffer.armed}>
                Save clip
              </Button>
              <Button size="sm" variant="danger" onClick={simulateClipping}>
                Clip Game meter
              </Button>
              <Button size="sm" onClick={() => s.setMinimized(!s.ui.minimized)}>
                {s.ui.minimized ? "Restore" : "To tray"}
              </Button>
            </div>
          </div>
        </motion.aside>
      )}
    </AnimatePresence>
  );
}
