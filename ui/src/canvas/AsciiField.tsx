import { useEffect, useRef } from "react";
import { hexA, readVar } from "../theme/accent";

// Full-window animated ASCII background. Same architecture as the VU meters:
// a requestAnimationFrame loop drawing to <canvas>, no React re-render per frame.
// Throttled to ~15 fps and slowed to 0.12× time — it should drift, not move.
// Reads --accent and --ascii-density live, so Settings changes apply instantly.

const RAMP = " .·:;-=+*x%#";
const CW = 9;
const CH = 16;
const FRAME_MS = 66;
const SPEED = 0.12;

export function AsciiField() {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let raf = 0;
    let last = 0;
    const t0 = performance.now();

    const draw = (now: number) => {
      if (!still) raf = requestAnimationFrame(draw);
      if (!still && now - last < FRAME_MS) return;
      last = now;

      const r = canvas.getBoundingClientRect();
      const dpr = window.devicePixelRatio || 1;
      const w = Math.round(r.width * dpr), h = Math.round(r.height * dpr);
      if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, r.width, r.height);
      ctx.font = '400 13px "JetBrains Mono", monospace';
      ctx.textBaseline = "top";

      const acc = readVar("--accent", "#3d8bff");
      const dens = parseFloat(readVar("--ascii-density", "0.75")) || 0;
      if (dens <= 0) return;
      const t = ((now - t0) / 1000) * SPEED;
      const cols = Math.ceil(r.width / CW), rows = Math.ceil(r.height / CH);
      const asp = r.width / r.height;

      for (let j = 0; j < rows; j++) {
        const v = j / rows;
        for (let i = 0; i < cols; i++) {
          const u = (i / cols) * asp;
          let f = Math.sin(u * 2.1 + t * 1.3 + Math.sin(v * 3.2 - t)) * Math.cos(v * 2.7 - t * 0.9 + Math.sin(u * 1.7 + t * 0.6));
          f += 0.5 * Math.sin(u * 4.3 - v * 3.1 + t * 1.7);
          const band = Math.abs((((f * 3 + t * 0.5) % 1) + 1) % 1 - 0.5) * 2;
          let b = Math.pow(1 - band, 6) * 0.9 + Math.max(0, f - 0.6) * 0.6;
          b *= dens * (0.35 + 0.65 * Math.pow(v, 0.7));
          if (b < 0.06) continue;
          const g = RAMP[Math.min(RAMP.length - 1, Math.floor(b * RAMP.length))] ?? " ";
          if (g === " ") continue;
          ctx.fillStyle = b > 0.7 ? `rgba(255,255,255,${(0.18 + 0.2 * b).toFixed(2)})` : hexA(acc, +(0.06 + b * 0.42).toFixed(2));
          ctx.fillText(g, i * CW, j * CH);
        }
      }
    };

    raf = requestAnimationFrame(draw);
    // Redraw once on resize/accent change when motion is reduced.
    const redraw = () => { if (still) requestAnimationFrame(draw); };
    window.addEventListener("resize", redraw);
    window.addEventListener("serra:accent", redraw);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", redraw);
      window.removeEventListener("serra:accent", redraw);
    };
  }, []);

  return <canvas ref={ref} aria-hidden="true" className="pointer-events-none fixed inset-0 h-full w-full" />;
}
