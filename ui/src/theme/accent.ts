// Accent propagation. One write to --accent recolors every accent element app-wide
// (nav selection, buttons, switches, focus rings, glows, ASCII field).
// clip (amber) and danger (red) are semantic and intentionally NOT driven by this.

export const ACCENT_SWATCHES = [
  "#3d8bff", "#8b7bff", "#c06bff", "#ff4fa3",
  "#ff6a3d", "#ffc145", "#3ee08a", "#20e3b2",
] as const;

export const DEFAULT_ACCENT = ACCENT_SWATCHES[0];
const KEY = "serra.accent";
const BACKGROUND_KEY = "serra.ascii-density";
const HEX = /^#[0-9a-f]{6}$/i;

export function isValidHex(v: string): boolean {
  return HEX.test(v.trim());
}

export function applyAccent(hex: string): void {
  if (!isValidHex(hex)) return;
  document.documentElement.style.setProperty("--accent", hex.toLowerCase());
  window.dispatchEvent(new CustomEvent("serra:accent", { detail: hex.toLowerCase() }));
}

export function loadAccent(): string {
  try {
    const v = localStorage.getItem(KEY);
    if (v && isValidHex(v)) return v.toLowerCase();
  } catch { /* storage unavailable */ }
  return DEFAULT_ACCENT;
}

export function saveAccent(hex: string): void {
  if (!isValidHex(hex)) return;
  try { localStorage.setItem(KEY, hex.toLowerCase()); } catch { /* ignore */ }
  applyAccent(hex);
}

export function loadBackgroundDensity(): number {
  try {
    const stored = localStorage.getItem(BACKGROUND_KEY);
    if (stored === null) return 0.75;
    const value = Number(stored);
    if (Number.isFinite(value) && value >= 0 && value <= 1) return value;
  } catch { /* storage unavailable */ }
  return 0.75;
}

export function saveBackgroundDensity(value: number): void {
  const density = Math.max(0, Math.min(1, value));
  try { localStorage.setItem(BACKGROUND_KEY, String(density)); } catch { /* ignore */ }
  document.documentElement.style.setProperty("--ascii-density", String(density));
}

/** Read a CSS custom property for canvas/JS use (mirrors ui/src/theme/tokens.ts). */
export function readVar(name: string, fallback = ""): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || fallback;
}

export function hexA(hex: string, a: number): string {
  const n = parseInt(hex.slice(1), 16);
  return `rgba(${n >> 16},${(n >> 8) & 255},${n & 255},${a})`;
}
