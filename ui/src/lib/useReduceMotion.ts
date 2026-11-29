import { useReducedMotion } from "motion/react";
import { useStore } from "../state/store";

/** OS prefers-reduced-motion, overridden by Settings → Motion. */
export function useReduceMotion(): boolean {
  const os = useReducedMotion() ?? false;
  const pref = useStore().settings.motion;
  return pref === "Reduced" ? true : pref === "Full" ? false : os;
}
