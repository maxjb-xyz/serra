/** mm:ss or h:mm:ss timecode. */
export function timecode(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${String(m).padStart(2, "0")}:${ss}`;
}

export function timeAgo(epochMs: number, now = Date.now()): string {
  const s = Math.max(0, (now - epochMs) / 1000);
  if (s < 45) return "just now";
  if (s < 3600) return `${Math.round(s / 60)}m ago`;
  if (s < 86400) return `${Math.round(s / 3600)}h ago`;
  const d = Math.round(s / 86400);
  return d === 1 ? "yesterday" : `${d}d ago`;
}

export function bytes(n: number): string {
  if (n < 1e6) return `${(n / 1e3).toFixed(0)} KB`;
  if (n < 1e9) return `${(n / 1e6).toFixed(1)} MB`;
  return `${(n / 1e9).toFixed(2)} GB`;
}

export const pct = (v: number) => Math.round(v * 100);

/** Fader position → displayed dB (audio taper: gain = pos²). */
export function faderDb(pos: number): string {
  if (pos <= 0.001) return "−∞";
  const db = 40 * Math.log10(pos);
  return `${db > -0.05 ? "0.0" : db.toFixed(1).replace("-", "−")}`;
}

export const signedDb = (db: number) => (db > 0 ? `+${db}` : db < 0 ? `−${Math.abs(db)}` : "0");

export function hz(f: number): string {
  return f >= 1000 ? `${f / 1000}k` : `${f}`;
}
