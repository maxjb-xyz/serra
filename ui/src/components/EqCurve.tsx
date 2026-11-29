import { EQ_BANDS_HZ } from "./channels";

const W = 600, H = 180, MID = 90, DB_PX = 7;
function curve(gains: number[]) {
  const pts = gains.map((gain, index) => ({ x: 30 + index * 60, y: MID - gain * DB_PX }));
  let d = `M0 ${pts[0]?.y ?? MID}`;
  pts.forEach((band, index) => { const previous = index ? pts[index - 1]! : { x: 0, y: band.y }; const middle = (previous.x + band.x) / 2; d += ` C${middle} ${previous.y} ${middle} ${band.y} ${band.x} ${band.y}`; });
  return `${d} L${W} ${pts.at(-1)?.y ?? MID}`;
}
const fmt = (hz: number) => hz >= 1000 ? `${hz / 1000}k` : `${hz}`;

export function EqCurve({ gains, color, label, onChange }: { gains: number[]; color: string; label: string; onChange: (band: number, gain: number) => void }) {
  const d = curve(gains);
  return <div className="flex flex-col gap-1.5">
    <div className="relative">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={label} className="h-auto w-full rounded-[10px] border border-white/5 bg-white/[.02]">
        <path d={`M0 45H${W}M0 90H${W}M0 135H${W}`} stroke="rgb(255 255 255 / .05)" />
        <path d={`${d} L${W} ${H} L0 ${H}Z`} style={{ fill: `color-mix(in oklab, ${color} 10%, transparent)` }} />
        <path d={d} fill="none" strokeWidth={2} style={{ stroke: color, filter: `drop-shadow(0 0 6px ${color})` }} />
        {gains.map((gain, index) => <circle key={index} cx={30 + index * 60} cy={MID - gain * DB_PX} r={5} fill="#000" stroke="#fff" strokeWidth={2} />)}
      </svg>
      <div className="absolute inset-0 grid grid-cols-10">
        {gains.map((gain, index) => <input key={index} type="range" min={-12} max={12} step={1} value={gain} onChange={(event) => onChange(index, +event.target.value)} aria-label={`${fmt(EQ_BANDS_HZ[index] ?? 0)} Hz EQ gain`} className="h-full w-full cursor-ns-resize opacity-0 focus:opacity-20" />)}
      </div>
    </div>
    <div className="grid grid-cols-10 text-center font-mono text-[10px] text-fg-subtle">{EQ_BANDS_HZ.map((hz) => <span key={hz}>{fmt(hz)}</span>)}</div>
  </div>;
}
