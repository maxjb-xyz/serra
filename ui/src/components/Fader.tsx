import { animate, motion, useMotionValue, useTransform } from "motion/react";
import { useEffect, useRef, type KeyboardEvent, type PointerEvent } from "react";
import { useReduceMotion } from "../lib/useReduceMotion";
import { motionSpec } from "../theme/tokens";

export interface FaderProps {
  value: number;
  onChange: (v: number) => void;
  min?: number;
  max?: number;
  step?: number;
  orientation?: "vertical" | "horizontal";
  /** Fill from the centre (EQ gain) instead of from min. */
  bipolar?: boolean;
  /** Value restored on double-click. */
  resetValue?: number;
  /** Dim the fill (muted channel / disabled stage). */
  dimmed?: boolean;
  disabled?: boolean;
  /** Changes when a preset/scene is applied: the next value change glides with the apply curve. */
  applyEpoch?: number;
  label: string;
  valueText?: (v: number) => string;
  className?: string;
  /** Thumb style: "cap" (mixer fader) or "dot" (compact). */
  thumb?: "cap" | "dot";
}

/**
 * Mixer/EQ fader. Position is a Motion value, so drags and glides animate
 * outside React render. User changes snap mechanically (100ms); preset
 * applies glide with the 250ms heavy ease-out.
 */
export function Fader({
  value,
  onChange,
  min = 0,
  max = 1,
  step = 0.01,
  orientation = "vertical",
  bipolar = false,
  resetValue,
  dimmed = false,
  disabled = false,
  applyEpoch = 0,
  label,
  valueText,
  className = "",
  thumb = "cap",
}: FaderProps) {
  const reduce = useReduceMotion();
  const vertical = orientation === "vertical";
  const norm = (v: number) => (v - min) / (max - min);
  const pos = useMotionValue(norm(value));
  const dragging = useRef(false);
  const seenEpoch = useRef(applyEpoch);
  const track = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const target = norm(value);
    const isApply = seenEpoch.current !== applyEpoch;
    seenEpoch.current = applyEpoch;
    if (dragging.current || reduce) {
      pos.set(target);
      return;
    }
    const ctl = animate(pos, target, isApply ? motionSpec.apply : motionSpec.control);
    return () => ctl.stop();
  }, [value, applyEpoch, reduce, min, max]);

  const centre = bipolar ? norm(0) : 0;
  const fillStart = useTransform(pos, (p) => `${Math.min(p, centre) * 100}%`);
  const fillSize = useTransform(pos, (p) => `${Math.abs(p - centre) * 100}%`);
  const thumbAt = useTransform(pos, (p) => `${p * 100}%`);

  const fromPointer = (e: PointerEvent) => {
    const r = track.current!.getBoundingClientRect();
    const f = vertical ? 1 - (e.clientY - r.top) / r.height : (e.clientX - r.left) / r.width;
    const raw = min + Math.min(1, Math.max(0, f)) * (max - min);
    return Math.round(raw / step) * step;
  };

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (disabled || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    e.currentTarget.focus();
    dragging.current = true;
    const v = fromPointer(e);
    pos.set(norm(v));
    onChange(v);
  };
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!dragging.current) return;
    const v = fromPointer(e);
    pos.set(norm(v));
    if (v !== value) onChange(v);
  };
  const endDrag = () => {
    dragging.current = false;
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (disabled) return;
    const big = (max - min) / 10;
    const map: Record<string, number> = {
      ArrowUp: step,
      ArrowRight: step,
      ArrowDown: -step,
      ArrowLeft: -step,
      PageUp: big,
      PageDown: -big,
    };
    let next: number | null = null;
    if (e.key in map) next = value + (map[e.key] ?? 0) * (e.shiftKey ? 5 : 1);
    else if (e.key === "Home") next = min;
    else if (e.key === "End") next = max;
    if (next === null) return;
    e.preventDefault();
    onChange(Math.min(max, Math.max(min, Math.round(next / step) * step)));
  };

  const fillCls = dimmed || disabled ? "bg-muted/40" : "bg-accent";

  return (
    <div
      role="slider"
      tabIndex={disabled ? -1 : 0}
      aria-label={label}
      aria-orientation={orientation}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={Number(value.toFixed(3))}
      aria-valuetext={valueText?.(value)}
      aria-disabled={disabled || undefined}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={endDrag}
      onPointerCancel={endDrag}
      onKeyDown={onKeyDown}
      onDoubleClick={() => resetValue !== undefined && !disabled && onChange(resetValue)}
      className={`group relative flex touch-none items-center justify-center outline-none ${
        disabled ? "cursor-not-allowed opacity-50" : vertical ? "cursor-ns-resize" : "cursor-ew-resize"
      } ${vertical ? "h-full w-7" : "h-5 w-full"} ${className}`}
    >
      <div
        ref={track}
        className={`relative rounded-full bg-surface-2 ${vertical ? "h-full w-1" : "h-1 w-full"} ${
          vertical ? "my-1.5" : "mx-1.5"
        }`}
      >
        {bipolar && (
          <div
            className={`absolute bg-muted/40 ${vertical ? "left-1/2 h-px w-3 -translate-x-1/2" : "top-1/2 h-3 w-px -translate-y-1/2"}`}
            style={vertical ? { bottom: `${centre * 100}%` } : { left: `${centre * 100}%` }}
          />
        )}
        <motion.div
          className={`absolute rounded-full transition-colors duration-100 ease-mech ${fillCls} ${vertical ? "inset-x-0" : "inset-y-0"}`}
          style={vertical ? { bottom: fillStart, height: fillSize } : { left: fillStart, width: fillSize }}
        />
        <motion.div
          className={`absolute ${vertical ? "left-1/2 -translate-x-1/2 translate-y-1/2" : "top-1/2 -translate-x-1/2 -translate-y-1/2"}`}
          style={vertical ? { bottom: thumbAt } : { left: thumbAt }}
        >
          {thumb === "cap" ? (
            <div
              className={`flex items-center justify-center rounded-[3px] border border-border bg-surface-2 shadow-[0_1px_0_0_var(--color-bg)] transition-colors duration-100 ease-mech group-hover:border-muted/60 group-focus-visible:border-accent ${
                vertical ? "h-2.5 w-5" : "h-5 w-2.5"
              }`}
            >
              <div className={`${vertical ? "h-px w-3" : "h-3 w-px"} ${dimmed ? "bg-muted/50" : "bg-text/80"}`} />
            </div>
          ) : (
            <div className="size-2.5 rounded-full border border-border bg-text transition-colors duration-100 group-focus-visible:border-accent group-focus-visible:bg-accent" />
          )}
        </motion.div>
      </div>
    </div>
  );
}
