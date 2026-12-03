# Serra Roadmap

Status as of December 2026. Each phase should be usable on its own. Checkboxes only get ticked once a phase has been verified on real Windows hardware, not just when the code exists.

The full plan, with the reasoning behind each technical choice, lives in the project's planning doc. In short: features first, UI pass last, nothing paid, no kernel driver for v1.

## What works today

- **Sound:** per-app volume channels (Game = detected game, Chat = Discord/Teams/etc., Media = everything else). Each channel has a volume, mute and output device, through Windows per-session volume. There are live meters, a Game/Chat balance (ChatMix), and the endpoint rebinds when a headset is unplugged and plugged back in.
- **Detection:** a game process watcher with a window-title fallback, plus auto-applied per-game level presets.
- **Shell:** tray, Settings persistence, global hotkeys with conflict detection, minimize-to-tray in game, first-run flow, and file logging.
- **Clips (code complete, needs a hardware test):** a replay buffer of the primary monitor at up to 1080p60. It uses Windows.Graphics.Capture, GPU BGRA→NV12 conversion and your GPU's hardware H.264 encoder (NVENC, AMF or Quick Sync through Media Foundation), plus system audio through WASAPI loopback and AAC. It keeps compressed packets in memory and saves an MP4 on the hotkey. The library supports list, rename, delete and MP4 export.

## What doesn't work yet (and the UI hides it)

- Per-app EQ is code complete (Phase 2) but needs a hardware test, and the installer doesn't enable the engine yet (run `serra-engine-setup install` by hand). The mic chain and virtual surround aren't built yet.
- Devices (Phase 4, code complete, needs a hardware test): Logitech HID++ 2.0 mice (DPI, polling rate, battery), USB headset sidetone, and lighting on/off and brightness through OpenRGB. The installer bundles OpenRGB and Serra starts it in the background.

## Phases

- [x] **Phase 0: Foundations and honesty.** Backend capability flags drive the UI. Mock data only runs in dev. Rotating file logs and a panic hook. A real ChatMix. Dead UI components removed. A Windows test checklist ([testing.md](testing.md)).
- [ ] **Phase 1: Clips for real.** *Code complete; waiting on a hardware test.* Windows.Graphics.Capture of the primary monitor, GPU-side colour conversion, Media Foundation hardware H.264, an encoded-packet ring buffer, and MP4 with system audio. Follow-ups: per-game window capture, a mic track, HEVC, and a software encoder fallback for PCs without a GPU encoder. Done when a 60 s 1080p60 buffer saves a playable MP4 within 2 s, using under 5% GPU and under 300 MB RAM.
- [ ] **Phase 2: Per-channel audio via Serra's APO.** *Per-app EQ is code complete; waiting on a hardware test.* A stream-effect APO (`crates/serra-apo`) is loaded by Windows' audio engine and runs Serra's shared DSP (`crates/serra-dsp`: EQ, smooth gain, a zero-latency limiter) on each app's stream before the mix, adding zero latency. Windows gives an APO no process id, so Serra matches each stream to its app by correlating the APO's live meter with Windows' per-session meters (`serra-audio::stream_match`), then publishes that channel's EQ over lock-free shared memory. `serra-engine-setup` enables it on every output device, keeping vendor effects chained after it. Still to do: the mic chain on the capture device, virtual surround in the engine, and enabling the engine automatically on newly connected devices.
- [ ] **Phase 4: Devices.** *Code complete; waiting on a hardware test.* Logitech HID++ 2.0 for the whole G502 family and other Logitech mice, wired or through a Lightspeed/Unifying receiver: DPI, polling rate and battery (unified, status or voltage). Sidetone for USB headsets (including the wired Razer BlackShark V2) through the standard audio topology, so no vendor protocol is needed. HyperX and other RGB keyboards light up through OpenRGB. Follow-ups: Logitech RGB (0x8070/0x8071), onboard-profile DPI stages, and bundling OpenRGB (done in Phase 5).
- [ ] **Phase 5: Scenes, signing and shipping.** *Code complete; waiting on a hardware test and on the signing/updater keys ([releasing.md](releasing.md)).* Scenes save each pillar's settings and apply them all-or-nothing with rollback, persist, and follow game detection. A per-machine NSIS installer sets up the audio engine and ships OpenRGB, which Serra starts headless. The app can turn the engine on for devices plugged in later (one admin prompt). A Release workflow builds the installer on every packaging PR and publishes tagged releases with SignPath signing and Tauri updater manifests once those are configured.
- [ ] **Phase 6: UI pass.** *First pass done.* Backend errors now show as toasts instead of failing silently, clip export says where the file went, native dropdowns match the theme, the title bar shows whether scenes are on (with a quick toggle), scenes are named inline and user scenes can be deleted, Settings shows the real app version, and empty Clips/Devices/Home sections explain what to do in ASCII style. More polish follows the hardware test.
- [ ] **Phase 7 (optional): named Serra devices.** "Serra Game/Chat/Media/Mic" virtual devices through our own signed driver. Needs a paid EV certificate, so it's deferred.

**Not v1:** software macros (an anti-cheat risk), hitch diagnostics, a Linux build (PipeWire makes channels easy there later), a preset/device marketplace.

See [serra-overview.md](serra-overview.md) for the product spec and [device-support.md](device-support.md) for the hardware matrix.
