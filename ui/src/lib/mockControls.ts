/**
 * Dev-only knobs for things the real backend observes by itself (a game
 * launching, a headset dropping off). Used by the Mock panel; not part of the API.
 */
export {
  simulateGameDetected,
  simulateDeviceConnection,
  simulateClipping,
  catalog as mockCatalog,
} from "./mock";
