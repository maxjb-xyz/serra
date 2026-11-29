import { useEffect } from "react";
import { configurePerformance } from "../lib/api";
import { useStore } from "../state/store";

/** Keeps shell-only behavior in sync with the existing Settings API contract. */
export function PerformanceBridge() {
  const { minimizeToTrayInGame, holdNotificationsInGame, showTrayPill } = useStore().settings;

  useEffect(() => {
    configurePerformance({ minimizeToTrayInGame, holdNotificationsInGame, showTrayPill }).catch(console.error);
  }, [minimizeToTrayInGame, holdNotificationsInGame, showTrayPill]);

  return null;
}
