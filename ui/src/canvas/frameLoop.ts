/** One shared requestAnimationFrame loop for every canvas on screen. */
type Draw = (now: number, dt: number) => void;

const draws = new Set<Draw>();
let raf = 0;
let last = 0;

function tick(now: number) {
  const dt = last ? Math.min(0.1, (now - last) / 1000) : 1 / 60;
  last = now;
  draws.forEach((d) => d(now, dt));
  raf = draws.size ? requestAnimationFrame(tick) : 0;
}

export function addFrame(draw: Draw): () => void {
  draws.add(draw);
  if (!raf) {
    last = 0;
    raf = requestAnimationFrame(tick);
  }
  return () => {
    draws.delete(draw);
    if (!draws.size && raf) {
      cancelAnimationFrame(raf);
      raf = 0;
    }
  };
}
