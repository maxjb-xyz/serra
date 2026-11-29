import { useEffect, useRef } from "react";
import type { Channel } from "../lib/types";
import { color } from "../theme/tokens";
import { addFrame } from "./frameLoop";
import { readLevel, retainMeterFeed } from "./meterBus";

export interface MeterProps {
  channel: Channel;
  /** Two bars (L/R) or one summed bar. */
  stereo?: boolean;
  orientation?: "vertical" | "horizontal";
  /** Bottom of the scale in dBFS. */
  floorDb?: number;
  /** dBFS where the fill starts blending from accent toward danger. */
  hotDb?: number;
  /** Draw 1px notches every few dB for a segmented look. */
  segmented?: boolean;
  className?: string;
  "aria-label"?: string;
}

// Ballistics (dB per second, ms).
const RELEASE_DB_S = 26;
const PEAK_HOLD_MS = 900;
const PEAK_FALL_DB_S = 14;
const CLIP_LATCH_MS = 1500;
const CLIP_DB = -0.3;

const toDb = (amp: number) => (amp <= 1e-5 ? -100 : 20 * Math.log10(amp));

/**
 * Canvas VU/peak meter. Values come from the meter bus and are drawn on a shared
 * rAF loop — React renders this component once; frames never go through React.
 */
export function Meter({
  channel,
  stereo = true,
  orientation = "vertical",
  floorDb = -60,
  hotDb = -6,
  segmented = true,
  className,
  "aria-label": ariaLabel,
}: MeterProps) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const release = retainMeterFeed();

    const bars = stereo ? 2 : 1;
    const shown = new Float32Array(bars).fill(-100);
    const peak = new Float32Array(bars).fill(-100);
    const peakAt = new Float64Array(bars);
    let clipUntil = 0;

    let w = 0;
    let h = 0;
    let dpr = 1;
    const resize = () => {
      dpr = window.devicePixelRatio || 1;
      const r = canvas.getBoundingClientRect();
      w = Math.max(1, Math.round(r.width * dpr));
      h = Math.max(1, Math.round(r.height * dpr));
      if (canvas.width !== w) canvas.width = w;
      if (canvas.height !== h) canvas.height = h;
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(canvas);

    const c = {
      track: color("surface-2"),
      accent: color(`ch-${channel.toLowerCase()}` as "ch-game" | "ch-chat" | "ch-media" | "ch-aux" | "ch-mic"),
      danger: color("danger"),
      peak: color("text"),
      notch: color("bg"),
    };

    const vertical = orientation === "vertical";
    const range = -floorDb;
    const frac = (db: number) => Math.min(1, Math.max(0, (db - floorDb) / range));

    let fill: CanvasGradient | null = null;
    let fillKey = "";
    const onAccent = () => {
      fill = null;
      fillKey = "";
    };
    window.addEventListener("serra:accent", onAccent);
    const gradient = (len: number) => {
      const key = `${len}:${vertical}`;
      if (fill && key === fillKey) return fill;
      const g = vertical ? ctx.createLinearGradient(0, len, 0, 0) : ctx.createLinearGradient(0, 0, len, 0);
      const hot = frac(hotDb);
      g.addColorStop(0, c.accent);
      g.addColorStop(hot, c.accent);
      g.addColorStop(Math.min(1, hot + (1 - hot) * 0.7), c.danger);
      g.addColorStop(1, c.danger);
      fill = g;
      fillKey = key;
      return g;
    };

    const draw = (now: number, dt: number) => {
      if (!w || !h) return;
      const lampPx = Math.round(3 * dpr);
      const gap = Math.max(1, Math.round(dpr * (stereo ? 2 : 0)));
      const len = (vertical ? h : w) - lampPx - gap;
      const thick = ((vertical ? w : h) - gap * (bars - 1)) / bars;

      for (let b = 0; b < bars; b++) {
        const amp = stereo ? readLevel(channel, b as 0 | 1) : Math.max(readLevel(channel, 0), readLevel(channel, 1));
        const db = toDb(amp);
        shown[b] = db >= (shown[b] ?? -100) ? db : Math.max(db, (shown[b] ?? -100) - RELEASE_DB_S * dt);
        if (db >= (peak[b] ?? -100)) {
          peak[b] = db;
          peakAt[b] = now;
        } else if (now - (peakAt[b] ?? 0) > PEAK_HOLD_MS) {
          peak[b] = Math.max(floorDb - 1, (peak[b] ?? -100) - PEAK_FALL_DB_S * dt);
        }
        if (db >= CLIP_DB) clipUntil = now + CLIP_LATCH_MS;
      }

      ctx.clearRect(0, 0, w, h);
      const g = gradient(len);
      const radius = Math.min(1.5 * dpr, thick / 2);

      for (let b = 0; b < bars; b++) {
        const off = b * (thick + gap);
        const lit = frac(shown[b] ?? -100) * len;
        const pk = frac(peak[b] ?? -100) * len;
        ctx.fillStyle = c.track;
        if (vertical) {
          roundRect(ctx, off, lampPx + gap, thick, len, radius);
          ctx.save();
          ctx.beginPath();
          ctx.rect(off, lampPx + gap, thick, len);
          ctx.clip();
          ctx.translate(0, lampPx + gap);
          ctx.fillStyle = g;
          ctx.fillRect(off, len - lit, thick, lit);
          if (pk > 1) {
            ctx.fillStyle = (peak[b] ?? -100) >= CLIP_DB ? c.danger : c.peak;
            ctx.globalAlpha = 0.85;
            ctx.fillRect(off, len - pk, thick, Math.max(1, dpr));
          }
          ctx.restore();
        } else {
          roundRect(ctx, 0, off, len, thick, radius);
          ctx.save();
          ctx.beginPath();
          ctx.rect(0, off, len, thick);
          ctx.clip();
          ctx.fillStyle = g;
          ctx.fillRect(0, off, lit, thick);
          if (pk > 1) {
            ctx.fillStyle = (peak[b] ?? -100) >= CLIP_DB ? c.danger : c.peak;
            ctx.globalAlpha = 0.85;
            ctx.fillRect(pk - Math.max(1, dpr), off, Math.max(1, dpr), thick);
          }
          ctx.restore();
        }
      }

      if (segmented) {
        ctx.fillStyle = c.notch;
        ctx.globalAlpha = 0.55;
        const step = range > 40 ? 3 : 2;
        for (let d = floorDb + step; d < 0; d += step) {
          const p = Math.round(frac(d) * len);
          if (vertical) ctx.fillRect(0, lampPx + gap + len - p, w, Math.max(1, Math.round(dpr * 0.75)));
          else ctx.fillRect(p, 0, Math.max(1, Math.round(dpr * 0.75)), h);
        }
        ctx.globalAlpha = 1;
      }

      // Clip lamp (latched).
      ctx.fillStyle = now < clipUntil ? c.danger : c.track;
      if (vertical) roundRect(ctx, 0, 0, w, lampPx, radius);
      else roundRect(ctx, w - lampPx, 0, lampPx, h, radius);
    };

    const remove = addFrame(draw);
    return () => {
      remove();
      ro.disconnect();
      window.removeEventListener("serra:accent", onAccent);
      release();
    };
  }, [channel, stereo, orientation, floorDb, hotDb, segmented]);

  return <canvas ref={ref} role="img" aria-label={ariaLabel ?? `${channel} level`} className={className} />;
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, r);
  ctx.fill();
}
