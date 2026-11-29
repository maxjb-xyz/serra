# Serra UI

React 19 + Vite + TypeScript + Tailwind CSS v4 + Motion. It runs as a standalone web app for now. Every backend call goes through a mock, so the UI can be demoed without Tauri or Windows.

```sh
npm install
npm run dev        # http://localhost:1420
npm run typecheck  # tsc --noEmit
npm run build      # -> dist/
```

Press <kbd>`</kbd> (or **Mock** in the title bar) to open the mock-backend panel. From there you can simulate a game launch (which auto-applies its per-game preset), turn scenes on or off, unplug devices, force the Game meter to clip, and minimize to the tray. <kbd>Alt</kbd>+<kbd>F10</kbd> saves a clip.

## Layout

```
src/
  lib/types.ts        UI ↔ core contract (mirrors serra-* Rust types; replace with ts-rs output later)
  lib/api.ts          the ONLY backend boundary: async commands + subscribe() for events
  lib/mock.ts         in-memory mock backend behind api.ts
  lib/mockControls.ts dev-only simulators (game detected, device unplugged, …)
  canvas/             <Meter> (canvas + rAF), shared frame loop, meter bus
  state/store.tsx     app state cache + optimistic actions
  theme/              Tailwind tokens (index.css), token/motion constants (tokens.ts)
  components/         shell (title bar, sidebar, tray pill) and controls (Fader, ChannelStrip, …)
  pages/              Dashboard, Sound, Clips, Devices, Scenes, Settings
```

## Swapping in Tauri

Only `src/lib/api.ts` needs to change:

- Replace each `call(() => mock.x(...))` with `invoke("<command>", {...})`. The intended command name is in the comment above each function.
- Replace `subscribe` with `listen(event, e => handler(e.payload))`.
- Replace `subscribeMeters` with a Tauri `Channel<MeterFrame[]>`. Frames are written into `canvas/meterBus.ts` and never go through React state.

The dev-only Mock panel imports `lib/mockControls.ts`. Remove it, or gate it behind `import.meta.env.DEV`, at the same time.

## Rules

- Colors come only from the theme tokens (`bg-surface`, `text-muted`, `border-border/60`, …). The default Tailwind palette is turned off. Canvas code reads the same tokens through `theme/tokens.ts`.
- Meters are drawn on canvas only. They update at 60 fps through `requestAnimationFrame` and never cause a React render.
- Motion timings live in `theme/tokens.ts` (`motionSpec`). `useReduceMotion()` respects the OS setting, and Settings → Motion can override it.
