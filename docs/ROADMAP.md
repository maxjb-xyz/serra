# Serra Roadmap

Each milestone should be usable standalone on your own machine. Scenes and virtual audio come after the pillars already work alone.

- [ ] **M1 — Shell + Sound (real devices).** Tauri app, dark dashboard (mixer-first, no scene requirement), tray, WASAPI output, headset mixing, per-channel EQ, factory general presets (competitive/story/music/night), live meters, mic chain (gain/gate/noise suppression/limiter).
- [ ] **M2 — Detect + per-game audio presets.** Process watcher (exe + Steam AppID + window-title fallback), starter game catalog, factory presets for a first title set (Valorant, CS2, Apex, Fortnite, CoD), auto-apply on launch or manual pick, fork/share as JSON.
- [ ] **M3 — Clips.** Rolling replay buffer (libobs or WGC + GPU encode, software fallback), global hotkey, fast trimmer, local library (filter by game/date/scene), mp4/webm export.
- [ ] **M4 — Devices, narrow.** OpenRGB (direct SDK or sidecar) for lighting, HID/VIA for one owned mouse + one owned keyboard, standalone profiles, battery reporting where exposed.
- [ ] **M5 — Optional Scenes.** Bundles overriding any subset of Sound/Clips/Devices; auto-apply on game detection or manual switch (Playing/In Queue/Stream-Record/Desktop/custom).
- [ ] **M6 — Virtual audio + signing.** Serra virtual audio endpoints ("Serra Chat"/"Serra Game"), app-level routing, attestation-signed driver. Mixer becomes fully Sonar-like. Start the EV cert during M1/M2 so signing doesn't gate the rest of v1.
- [ ] **M7 — Performance defaults + polish.** In-game minimize-to-tray, quiet notifications, motion pass, first-run flow, hotkey conflict resolution, missing-device recovery.
- [ ] **M8 — Widen devices, presets, auto-clip.** More brands/titles, community preset path, safer auto-clip triggers (scene change, game events without injection).

**Not v1:** hitch diagnostics, Linux build, extra controller layers, mobile, a preset/device marketplace.

See [serra-overview.md](serra-overview.md) for the full product spec this roadmap is derived from, and [device-support.md](device-support.md) for the live hardware matrix.
