# Serra Roadmap

Each milestone should be usable standalone on your own machine. Scenes and virtual audio come after the pillars already work alone.

- [x] **M1 — Shell + Sound (real devices).** Tauri 2 app, dark dashboard (mixer-first, no scene requirement), tray, real WASAPI backend, per-channel EQ, factory general presets, live meters. Real IPC wired end-to-end for Sound. *Remaining before hardware-complete: mic chain (gain/gate/noise suppression/limiter) processing is not yet implemented in serra-audio — types exist, DSP doesn't.*
- [x] **M2 — Detect + per-game audio presets.** `serra-detect` crate: process watcher (exe + Steam AppID + window-title fallback), starter game catalog (Valorant/CS2/Apex/Fortnite/CoD — exe names need real-world verification), foreground-wins resolution. *Not yet wired into the Tauri shell's IPC layer or auto-apply-on-launch flow — the crate exists and is tested, the live detection loop driving the UI is a follow-up.*
- [x] **M3 — Clips.** `serra-capture` crate + Tauri IPC wired: clip library (scan/filter/rename/delete), BufferState, real WGC capture-session skeleton. *Honest gap: actual GPU video encoding (NVENC/AMF/QSV or libobs) is not implemented — `export_clip` correctly refuses rather than faking a file. This is the single largest remaining piece of real engineering before Clips works end-to-end on hardware.*
- [x] **M4 — Devices, narrow.** `serra-devices` crate + Tauri IPC wired: generic HID enumeration (one known device, generic-HID fallback for others), real OpenRGB TCP client. *Needs a real device + a running OpenRGB instance for a hands-on verification pass; live hotplug/battery push notifications may still be request/response-only, check src-tauri/src/devices_state.rs.*
- [x] **M5 — Optional Scenes.** `serra-scenes` crate + Tauri IPC wired: CRUD, built-in scenes (Playing/In Queue/Stream-Record/Desktop), auto-game resolution. *Honest gap: a scene switch does not yet actually push settings into Sound/Clips/Devices — only scene bookkeeping itself is wired. Cross-pillar apply-on-switch is the remaining work for this milestone to be functionally complete, not just structurally present.*
- [ ] **M6 — Virtual audio + signing.** Serra virtual audio endpoints ("Serra Chat"/"Serra Game"), app-level routing, attestation-signed driver. Mixer becomes fully Sonar-like. Start the EV cert during M1/M2 so signing doesn't gate the rest of v1.
- [ ] **M7 — Performance defaults + polish.** In-game minimize-to-tray, quiet notifications, motion pass, first-run flow, hotkey conflict resolution, missing-device recovery.
- [ ] **M8 — Widen devices, presets, auto-clip.** More brands/titles, community preset path, safer auto-clip triggers (scene change, game events without injection).

**Not v1:** hitch diagnostics, Linux build, extra controller layers, mobile, a preset/device marketplace.

See [serra-overview.md](serra-overview.md) for the full product spec this roadmap is derived from, and [device-support.md](device-support.md) for the live hardware matrix.
