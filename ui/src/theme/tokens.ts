/**
 * Read design tokens back out of CSS (defined once in src/theme/index.css)
 * for places Tailwind classes can't reach, like <canvas> drawing.
 */
export type ColorToken =
  | "bg" | "surface" | "surface-2" | "border" | "text" | "muted"
  | "accent" | "ch-game" | "ch-chat" | "ch-media" | "ch-aux" | "ch-mic"
  | "clip" | "danger";

const cache = new Map<ColorToken, string>();

export function color(token: ColorToken): string {
  let v = cache.get(token);
  if (!v) {
    const property = token === "accent" ? "--accent" : `--color-${token}`;
    v = getComputedStyle(document.documentElement).getPropertyValue(property).trim() || "transparent";
    cache.set(token, v);
  }
  return v;
}

/** Motion spec (docs/serra-overview.md → Motion), in seconds for Motion. */
export const motionSpec = {
  /** Preset/scene apply cross-fade: 220–280ms, heavy ease-out, no bounce. */
  apply: { duration: 0.25, ease: [0.16, 1, 0.3, 1] as const },
  /** Sliders and mutes: 80–120ms, mechanical. */
  control: { duration: 0.1, ease: [0.3, 0, 0.2, 1] as const },
  /** Tray pill / status: fade + 4px rise. */
  rise: { duration: 0.2, ease: [0.16, 1, 0.3, 1] as const, y: 4 },
} as const;
