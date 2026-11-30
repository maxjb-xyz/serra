import { useEffect } from "react";
import { HashRouter, Route, Routes } from "react-router";
import { AppShell } from "./components/AppShell";
import { DevPanel } from "./components/DevPanel";
import { FirstRun } from "./components/FirstRun";
import { PerformanceBridge } from "./components/PerformanceBridge";
import { Clips } from "./pages/Clips";
import { Dashboard } from "./pages/Dashboard";
import { Devices } from "./pages/Devices";
import { Scenes } from "./pages/Scenes";
import { SettingsPage } from "./pages/Settings";
import { Sound } from "./pages/Sound";
import { StoreProvider, useStore } from "./state/store";

function GlobalKeys() {
  const store = useStore();
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const typing = target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);
      if (event.altKey && event.key === "F10") {
        event.preventDefault();
        if (store.buffer.armed) store.saveClip("Hotkey");
      } else if (import.meta.env.DEV && event.key === "`" && !typing) {
        store.setDevPanel(!store.ui.devPanel);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [store]);
  return null;
}

function AppRoutes() {
  return <>
    <GlobalKeys />
    <PerformanceBridge />
    <Routes>
      <Route element={<AppShell />}>
        <Route index element={<Dashboard />} />
        <Route path="sound" element={<Sound />} />
        <Route path="clips" element={<Clips />} />
        <Route path="devices" element={<Devices />} />
        <Route path="scenes" element={<Scenes />} />
        <Route path="settings" element={<SettingsPage />} />
        <Route path="*" element={<Dashboard />} />
      </Route>
    </Routes>
    {import.meta.env.DEV ? <DevPanel /> : null}
    <FirstRun />
  </>;
}

export function App() {
  return <HashRouter><StoreProvider fallback={<div className="flex h-full items-center justify-center bg-canvas text-xs text-fg-muted">Starting…</div>}><AppRoutes /></StoreProvider></HashRouter>;
}
