// Accent propagation. One write to --accent recolors every accent element app-wide
// (nav selection, buttons, switches, focus rings, glows, ASCII field).
// clip (amber) and danger (red) are semantic and intentionally NOT driven by this.

export const ACCENT_SWATCHES = [
  "#3d8bff", "#8b7bff", "#c06bff", "#ff4fa3",
  "#ff6a3d", "#ffc145", "#3ee08a", "#20e3b2",
] as const;

export const DEFAULT_ACCENT = ACCENT_SWATCHES[0];
const KEY = "serra.accent";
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

/** Read a CSS custom property for canvas/JS use (mirrors ui/src/theme/tokens.ts). */
export function readVar(name: string, fallback = ""): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || fallback;
}

export function hexA(hex: string, a: number): string {
  const n = parseInt(hex.slice(1), 16);
  return `rgba(${n >> 16},${(n >> 8) & 255},${n & 255},${a})`;
}

