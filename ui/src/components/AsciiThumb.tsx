import { useMemo } from "react";

// Placeholder clip thumbnail rendered as ASCII until real frame grabs exist.
// When the Clips crate produces thumbnails, render <img> instead and keep this as the loading state.

const RAMP = " .:-=+*#%@";

export function asciiScene(seed: number, w = 44, h = 12): string {
  let s = "";
  const ph = seed * 1.7;
  for (let j = 0; j < h; j++) {
    for (let i = 0; i < w; i++) {
      const u = i / w, v = j / h;
      const hz = 0.45 + 0.18 * Math.sin(u * 5 + ph) + 0.08 * Math.sin(u * 13 + ph * 2);
      let b = v > hz ? Math.max(0, 0.9 - (v - hz) * 1.6) * (0.6 + 0.4 * Math.sin(i * 0.9 + j * 0.7 + ph)) : 0;
      const sx = u - 0.5 - 0.2 * Math.sin(ph), sy = v - 0.25, sun = sx * sx * 3 + sy * sy * 6;
      if (sun < 0.04) b = Math.max(b, 1 - sun * 20);
      s += RAMP[Math.min(9, Math.floor(b * 10))];
    }
    s += "\n";
  }
  return s;
}

export function AsciiThumb({ seed, duration, warm = false }: { seed: number; duration: string; warm?: boolean }) {
  const art = useMemo(() => asciiScene(seed), [seed]);
  return (
    <div className="relative aspect-video overflow-hidden rounded-[10px] border border-white/8 bg-[#050507] transition-colors group-hover:border-white/20">
      <pre aria-hidden="true" className="absolute inset-x-2 inset-y-1.5 m-0 overflow-hidden whitespace-pre font-mono text-[8px] leading-[9px]"
        style={{ color: warm ? "rgba(255,190,120,.7)" : "color-mix(in oklab, var(--accent) 75%, transparent)" }}>{art}</pre>
      <span className="absolute bottom-2 right-2 rounded-[5px] bg-black/80 px-1.5 py-0.5 font-mono text-[11px]">{duration}</span>
    </div>
  );
}

