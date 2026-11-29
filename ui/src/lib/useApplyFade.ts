import { useAnimate } from "motion/react";
import { useEffect, useRef } from "react";
import { motionSpec } from "../theme/tokens";
import { useReduceMotion } from "./useReduceMotion";

/**
 * Preset/scene apply cross-fade (250ms, heavy ease-out, no bounce) on a
 * container whenever `epoch` changes. Opacity only, so canvases keep running.
 * Skipped under reduced motion; the state change itself still happens.
 */
export function useApplyFade<T extends HTMLElement>(epoch: number, active = true) {
  const [scope, animate] = useAnimate<T>();
  const reduce = useReduceMotion();
  const first = useRef(epoch);
  useEffect(() => {
    if (epoch === first.current || !active || reduce || !scope.current) return;
    const ctl = animate(scope.current, { opacity: [0.35, 1] }, motionSpec.apply);
    return () => ctl.stop();
  }, [epoch]);
  return scope;
}
