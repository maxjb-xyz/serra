import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { useEffect } from "react";
import { HashRouter, Route, Routes } from "react-router";
import { DevPanel } from "./components/DevPanel";
import { Sidebar } from "./components/Sidebar";
import { StatusPill } from "./components/StatusPill";
import { TitleBar } from "./components/TitleBar";
import { useReduceMotion } from "./lib/useReduceMotion";
import { Clips } from "./pages/Clips";
import { Dashboard } from "./pages/Dashboard";
import { Devices } from "./pages/Devices";
import { Scenes } from "./pages/Scenes";
import { SettingsPage } from "./pages/Settings";
import { Sound } from "./pages/Sound";
import { StoreProvider, useStore } from "./state/store";
import { motionSpec } from "./theme/tokens";

function useGlobalKeys() {
  const s = useStore();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      const typing = t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable);
      // Stand-in for the global clip hotkey (serra-hotkeys registers it OS-wide).
      if (e.altKey && e.key === "F10") {
        e.preventDefault();
        if (s.buffer.armed) s.saveClip("Hotkey");
      } else if (e.key === "`" && !typing) {
        s.setDevPanel(!s.ui.devPanel);
      } else if (e.key === "Escape" && s.ui.minimized) {
        s.setMinimized(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [s]);
}

function Shell() {
  const s = useStore();
  const reduce = useReduceMotion();
  useGlobalKeys();
  return (
    <MotionConfig reducedMotion={reduce ? "always" : "never"}>
      <div className="relative h-full">
        <AnimatePresence>
          {s.ui.minimized && (
            <motion.div
              key="tray"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={motionSpec.rise}
              className="absolute inset-0 flex items-center justify-center text-xs text-muted"
            >
              Serra is in the tray. Click the pill (bottom right) or press Esc to restore.
            </motion.div>
          )}
        </AnimatePresence>
        <motion.div
          className="flex h-full flex-col"
          animate={s.ui.minimized ? { opacity: 0, y: -motionSpec.rise.y } : { opacity: 1, y: 0 }}
          transition={motionSpec.rise}
          style={{ pointerEvents: s.ui.minimized ? "none" : undefined }}
          aria-hidden={s.ui.minimized || undefined}
        >
          <TitleBar />
          <div className="flex min-h-0 flex-1">
            <Sidebar />
            <main className="min-w-0 flex-1 overflow-y-auto">
              <Routes>
                <Route path="/" element={<Dashboard />} />
                <Route path="/sound" element={<Sound />} />
                <Route path="/clips" element={<Clips />} />
                <Route path="/devices" element={<Devices />} />
                <Route path="/scenes" element={<Scenes />} />
                <Route path="/settings" element={<SettingsPage />} />
                <Route path="*" element={<Dashboard />} />
              </Routes>
            </main>
          </div>
        </motion.div>
        <StatusPill />
        <DevPanel />
      </div>
    </MotionConfig>
  );
}

export function App() {
  // Hash routing: works from file:// and Tauri's custom protocol without server rewrites.
  return (
    <HashRouter>
      <StoreProvider fallback={<div className="flex h-full items-center justify-center text-xs text-muted">Starting…</div>}>
        <Shell />
      </StoreProvider>
    </HashRouter>
  );
}
