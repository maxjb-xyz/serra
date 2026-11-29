import { subscribeMeters } from "../lib/api";
import type { Channel } from "../lib/types";
import { CHANNELS } from "../lib/types";

/**
 * Latest meter values, written straight from the IPC stream and read by
 * <Meter> canvases inside their rAF loop. Never touches React state.
 * Layout: [L, R] per channel in CHANNELS order.
 */
export const meterLevels = new Float32Array(CHANNELS.length * 2);
const index = new Map<Channel, number>(CHANNELS.map((c, i) => [c, i * 2]));

export function readLevel(channel: Channel, side: 0 | 1): number {
  return meterLevels[(index.get(channel) ?? 0) + side] ?? 0;
}

let refs = 0;
let stop: (() => void) | null = null;

/** Ref-counted: the stream runs only while at least one meter is mounted. */
export function retainMeterFeed(): () => void {
  if (refs++ === 0) {
    stop = subscribeMeters((frames) => {
      for (const f of frames) {
        const i = index.get(f.channel);
        if (i === undefined) continue;
        meterLevels[i] = f.peakL;
        meterLevels[i + 1] = f.peakR;
      }
    });
  }
  return () => {
    if (--refs === 0) {
      stop?.();
      stop = null;
      meterLevels.fill(0);
    }
  };
}
