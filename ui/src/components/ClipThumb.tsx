import { cx } from "./ui";

/**
 * Placeholder thumbnail (no real frames until serra-capture lands): a ridge
 * silhouette varied by seed, drawn with theme colors only.
 */
export function ClipThumb({ seed, className, label }: { seed: number; className?: string; label?: string }) {
  const r = (n: number) => {
    const x = Math.sin(seed * 12.9898 + n * 78.233) * 43758.5453;
    return x - Math.floor(x);
  };
  const pts = Array.from({ length: 7 }, (_, i) => `${(i / 6) * 160},${40 + r(i) * 38}`).join(" ");
  const pts2 = Array.from({ length: 6 }, (_, i) => `${(i / 5) * 160},${62 + r(i + 9) * 22}`).join(" ");
  return (
    <div className={cx("relative aspect-video overflow-hidden rounded-md border border-border/60 bg-surface-2", className)} aria-label={label} role={label ? "img" : undefined}>
      <svg viewBox="0 0 160 90" preserveAspectRatio="none" className="absolute inset-0 size-full">
        <polygon points={`0,90 ${pts} 160,90`} className="fill-bg/50" />
        <polygon points={`0,90 ${pts2} 160,90`} className="fill-bg/80" />
        <polyline points={pts} className={cx("fill-none", seed % 3 === 0 ? "stroke-clip/50" : "stroke-accent/40")} strokeWidth="1" vectorEffect="non-scaling-stroke" />
      </svg>
    </div>
  );
}
