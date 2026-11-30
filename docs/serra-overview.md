# Serra

Windows-first gamer console for **sound**, **clips**, and **peripherals**. Each pillar works on its own; optional **Game Scenes** can switch any combination of them. Free, ad-free, built in public on GitHub. Rust + Tauri. Linux later.

## Pitch

Serra is one dark, fast desktop app meant to replace the pile of vendor utilities most PC gamers leave running. Use just the mixer, just clips, or just device settings — or any mix of the three. A replay buffer can stay hot in the background, so a hotkey or an auto trigger can save the last *n* seconds. Optional Game Scenes, and Sonar-style per-game audio presets, can apply on launch if you want them. No account, no ads, no upsell in the UI. V1 ships all three pillars; scenes are opt-in.

## How the pieces fit

**Pillars stand alone.** Someone can open Serra, change only their audio mix, and never touch clips, devices, or scenes. The same is true of each pillar. Nothing requires a Scene to work.

**Per-game audio presets** (always available, including with scenes off). Tuned EQ and spatial presets for popular games, in the same spirit as SteelSeries Sonar — for example Valorant or CS2 footstep/comms emphasis, plus Apex, Fortnite, and CoD. When a known game launches, the matching preset can auto-apply; otherwise pick one by hand. Users can fork and share presets (plain files, e.g. JSON). Ship a starter set in-repo; a `presets/` folder or a sibling `serra-presets` repo is enough for v1 — no marketplace.

**Game Scenes** (opt-in). A Scene is a named bundle that can override **any subset** of the pillars — only the audio profile, or audio + devices, or all three:

- **Sound** — channel levels, routing, EQ/preset (including a per-game preset), mic chain, spatial on/off
- **Clips** — buffer length, encoder preset, auto-clip rules, save path
- **Devices** — per-device DPI/polling, lighting, keybinds/macros, battery-aware profiles where the hardware reports it

Auto-apply when a game is detected, or switch by hand (*Playing*, *In Queue*, *Stream/Record*, *Desktop*, plus user-built scenes). Unrecognized games can inherit a default or prompt once to save. A scene never forces you to configure pillars you are not using.

**In-game behavior** (defaults, not a named mode). When a game is focused, Serra should stay out of the way: shrink to the tray, hold notifications and non-essential updates, and keep background work light enough not to cost frames. Hotkeys, the replay buffer, and audio processing stay live. An optional slim tray pill can show buffer state and a clip toast, with no focus steal. All of this lives in Settings (on by default) as performance-friendly behavior — not a headline feature.

Game detection (process + exe, Steam AppID when present, window title as fallback) feeds presets and, if enabled, scenes. It is not required to use the mixer or the clip library by hand.

## V1 features

### Sound
- Virtual channels: **Game**, **Chat**, **Media**, **Mic**, **Aux** — level, mute, output assignment.
- Routing so chat can sit on Chat and the game on Game, plus a headphone monitor mix.
- Per-channel EQ and saved presets (factory general ones: competitive, story, music, night).
- **Per-game audio presets** as above: factory tunes for popular titles, community-shareable, auto-apply on launch or manual pick. Independent of scenes; a scene may point at one of these or at a custom mix.
- Mic chain: gain, gate, optional noise suppression, limiter. Prefer open models (RNNoise, DeepFilterNet) before any vendor SDK.
- Spatial / HRTF on the game channel: **Windows Sonic** plus an open HRTF path (OpenAL Soft or SOFA via libmysofa). No Dolby/DTS unless licensed later.
- Live meters; if a device disappears, remember it and rebind when it returns.

### Clips
- Rolling replay buffer (user length, default ~30–120s).
- Manual clip on a global hotkey. Auto-clip only from safe signals at first (audio peak, optional scene change, manual); game events later, and only if they can be done without injecting into the game.
- Fast trimmer, local library (filter by game / date / scene if used), export (mp4/webm), copy/open folder. No forced cloud account.
- **Windows.Graphics.Capture** + GPU encoders (NVENC, AMF, QSV), software fallback. **libobs** is a viable engine for the buffer and encoders under a GPL license (see License).

### Peripherals
- Multi-brand mice, keyboards, headsets, and (where exposed) DAC/amps — enough that a daily driver can drop iCUE / G Hub / Synapse for core settings.
- V1: DPI/polling, lighting (OpenRGB), simple macros and keybinds, battery when reported. Device profiles work on their own; a scene may apply one, or leave devices alone.
- A short supported list plus a generic HID path; expand family by family. Do not claim "every device" on day one.

**Not v1:** hitch diagnostics, Linux, extra controller layers, mobile, a preset/device marketplace.

## Architecture

```
┌──────────────────────────────────────────┐
│  UI  — React + Vite + Tailwind + Motion  │  Tauri webview
├──────────────────────────────────────────┤
│  Tauri commands / events (typed API)     │
├──────────┬──────────┬──────────┬─────────┤
│  audio   │  capture │  hid+rgb │ detect  │  Rust crates
│  +presets│  +encode │          │ +scenes │  (scenes optional)
└──────────┴──────────┴──────────┴─────────┘
```

**Shell.** Tauri 2: Rust core, OS webview, tray, global hotkeys. Smaller than Electron.

**UI.** **React 19 + Vite + Tailwind CSS + Motion** (formerly Framer Motion). Best fit for a dense, stateful console. **Draw VU meters on a `<canvas>`** with `requestAnimationFrame` so 60 fps never goes through React render. Share types from Rust (ts-rs or a small hand-written contract).

**Core crates** (keep `src-tauri` thin — glue only). Pillar crates must not depend on scenes:

| Crate | Job |
| --- | --- |
| `serra-audio` | Devices, WASAPI, meters, EQ, mic, spatial, per-game presets |
| `serra-capture` | Replay buffer, WGC / libobs, encode, library |
| `serra-devices` | HID, lighting, standalone profiles |
| `serra-detect` | Game process watcher, exe / Steam catalog |
| `serra-scenes` | Optional bundles; applies a subset of pillar profiles |
| `serra-hotkeys` | Global shortcuts, conflicts |

### Audio on Windows (the hard pillar)

Use **WASAPI** (via the `windows` crate) for endpoints, loopback, and I/O. Windows 10 2004+ **application loopback** can tap a single process for meters or clip cues without a driver.

Sonar-like **virtual channels** still want **virtual audio endpoints**, so Discord can target "Serra Chat" and the game "Serra Game." Paths:

1. **A Serra virtual audio driver** — the seamless product path, and a real Windows driver (WDM-KS or the current audio driver model), not a user-mode trick. You will need an **EV code-signing certificate** and Microsoft signing. *Attestation signing* is enough for a vendor installer on Windows 10/11 while iterating (Microsoft treats it as testing-oriented; it will not go through Windows Update / WHCP). *WHCP* is the bar for a logo'd, widely supported driver. Plan attestation first; budget WHCP before a wide launch.
2. **Do not silently bundle VB-Audio Cable or Voicemeeter.** Fine as a *user-provided* fallback if they already have one; redistribution needs a deal with VB-Audio. Dev convenience, not the product.
3. **EqualizerAPO-style APOs** are excellent for EQ and do not replace virtual devices. Use an APO or an in-process EQ for equalization; use a virtual device for routing.

**Build it in two slices:** real-headset mixer, meters, EQ, and per-game presets first (daily-driver useful). Before virtual endpoints exist, independent output sliders use Windows audio-session volume: Game targets the foreground game PID, Chat targets known voice-app processes, Media owns remaining application sessions, and Aux is unassigned. Mic remains physical input-endpoint volume. Output meters remain endpoint-level until process-loopback metering is added. Add virtual endpoints once signing is moving. The UI should not change when they land.

### Capture

Prefer **Windows.Graphics.Capture** over DXGI desktop duplication or hooking `Present`. WGC is the modern, less-invasive path and is generally kinder to anti-cheat than injected game capture — not a guarantee.

Encode with **NVENC / AMF / QSV**. Under the recommended GPL license, **libobs** can be used directly for the replay buffer and encoder pipeline — that is the faster path, and the main reason to choose GPL. FFmpeg remains a valid alternative (a GPL FFmpeg build is fine if Serra is GPL). Software fallback when no GPU encoder is present.

### Peripherals

- **HID** via `hidapi` for anything the device already exposes (battery, simple DPI).
- **Lighting:** the **OpenRGB SDK** can be used directly under GPL, or talk to a running OpenRGB instance. Still fine to implement a small first set of protocols yourself.
- **VIA / Vial / QMK** keyboards should be first-class; those protocols are meant to be used.
- Vendor protocols (Logitech, Razer, Corsair, SteelSeries, …) are often undocumented. Coverage will be uneven. Prefer official interfaces; treat reverse-engineered stacks as legal and maintenance risk and add them slowly.
- **libratbag / Piper** are Linux-centric; still the right mental model for DPI, buttons, and profiles. **Solaar** is a good one-vendor (Logitech) reference.

### Game detection

Watch process births/exits. Keep a local catalog of game exes and Steam AppIDs — the same catalog drives per-game audio presets and, if enabled, scenes. If two games are running, the foreground window wins. **Playnite** (MIT) is the reference to read, not something to embed in v1.

## UI / design

Dark, quiet, precise — a control surface, not a launch-day RGB skin. Serra means a mountain ridge: graphite planes, tight type, one cold accent.

| Token | Hex | Use |
| --- | --- | --- |
| `bg` | `#0B0D10` | App background |
| `surface` | `#13161C` | Sidebar, cards |
| `surface-2` | `#1B2028` | Raised controls |
| `border` | `#2B323C` | 1px hairlines, ~60% opacity |
| `text` / `muted` | `#E6E9ED` / `#8B939E` | Primary / labels |
| `accent` | `#7ED8C8` | Active control, sliders, focus, applied preset |
| `clip` | `#E8B86D` | Buffer armed, saved clip |
| `danger` | `#E57373` | Meter clip, errors |

**Type.** [Geist](https://vercel.com/font) for UI, Geist Mono for meters, DPI, hotkeys, and timecode. 12–13px in dense panels; 15–16px for titles.

**Layout.** Narrow left sidebar: **Sound, Clips, Devices**, then optional **Scenes**, then Settings. Scenes is a section, not the top of the app.

The main canvas is a **dashboard that works with scenes off**: the five-channel mixer up front, a compact "last clip" strip, a device status row, and — when a game is detected — a chip for the active per-game audio preset (dismissible / switchable). If the user has enabled a Scene, it can appear as a secondary status, not as a requirement to understand the page. Deeper Sound / Clips / Devices routes exist, but the dashboard should cover 80% of sessions. Custom title bar (Tauri decorations off), no clutter.

**Motion** — expensive-looking, not busy:

- Preset or scene apply: 220–280ms cross-fade of the mixer and, if relevant, the device row. Heavy ease-out, no bounce.
- Sliders and mutes: 80–120ms, mechanical rather than springy.
- Meters are data: 60 fps canvas, peak hold, no CSS transitions on the needle.
- Clip save: one flash in the tray or pill and a thumbnail sliding into the library, then stillness.
- Minimize-to-tray and the optional status pill: fade + 4px rise, never a modal.
- Honor reduced-motion: still switch state, skip flourishes.

First run: pick a headset, grant capture permission, set a clip hotkey. Mention scenes and per-game presets as optional next steps, not a wizard.

## License and public GitHub

Built in public. Recommend **GPL-2.0-or-later**.

| Choice | Upside | Downside |
| --- | --- | --- |
| **GPL-2.0-or-later** (recommended) | Can **link libobs and OpenRGB** directly; copyleft keeps forks open; matches how OBS itself is licensed | Some companies avoid GPL in closed products — acceptable if Serra is the open product |
| GPL-3.0-only | Stronger copyleft (patents, anti-tivoization) | **Incompatible with GPL-2.0-only** code. Confirm OBS and OpenRGB are "or-later" before picking 3.0-only; if either is 2.0-only, you cannot combine them |
| MIT or Apache-2.0 | Easier for sponsors and downstream commercial use | **Cannot link** libobs or OpenRGB; they stay study-only or optional external processes |

Do not mix MIT/Apache app code with linked GPL libraries. Pick GPL at the start if you want those engines in-process.

**Still do not silently bundle VB-Audio Cable or Voicemeeter**, regardless of Serra's license. Their redistribution terms are separate and need an explicit deal.

Public-repo hygiene from day one:

- `LICENSE` (GPL-2.0-or-later text), `README.md` (what it is, what works today, build instructions, current device/preset support), `CONTRIBUTING.md` (how to propose a device, a preset, or a code change), `CODE_OF_CONDUCT.md` if you want it.
- `docs/ROADMAP.md` or a GitHub Project as the public roadmap; issues with a short label set (`audio`, `clips`, `devices`, `presets`, `good first issue`).
- `presets/` for factory and community-bound per-game audio presets; `docs/` for this overview and a device support matrix.
- CI (build + test) on every PR. Keep signing certs, EV keys, and secrets out of the repo.

## Repo layout

```
serra/
  LICENSE                    # GPL-2.0-or-later
  README.md
  CONTRIBUTING.md
  Cargo.toml                 # workspace
  crates/
    serra-audio/
    serra-capture/
    serra-devices/
    serra-detect/
    serra-scenes/            # optional layer; depends on pillar crates, not vice versa
    serra-hotkeys/
  src-tauri/                 # shell, icons, entitlements, command glue only
  ui/                        # Vite + React
    src/pages/               # dashboard, sound, clips, devices, scenes, settings
    src/canvas/              # meters
    src/theme/
  presets/                   # per-game and general audio presets
  resources/                 # HRTF/SOFA, icons
  docs/                      # overview, roadmap, device support matrix
```

Logic lives in crates so it can be tested without the webview and reused on Linux later.

## Build order (v1 still ships all pillars)

Each milestone should be usable on your own machine. Scenes come after the pillars already work alone:

1. **Shell + Sound, real devices** — Tauri app, dark dashboard (mixer first, no scene requirement), tray, WASAPI, headset output, EQ, general presets, meters, mic chain.
2. **Detect + per-game audio presets** — process watcher, starter exe/Steam catalog, factory presets for a first set of titles, auto-apply or manual pick.
3. **Clips** — replay buffer (libobs or WGC + encode), hotkey, library, trim, export. Independent of scenes.
4. **Devices, narrow** — OpenRGB (direct SDK or sidecar) for lighting + HID/VIA for one mouse and one keyboard you own. Standalone profiles.
5. **Optional Scenes** — bundles that can override one or more pillars; auto and manual switch.
6. **Virtual audio + signing** — Serra endpoints, app routing, attestation-signed driver. Mixer becomes Sonar-like.
7. **Performance defaults + polish** — in-game minimize-to-tray, quiet notifications, motion pass, first-run, hotkey conflicts, missing-device recovery.
8. **Widen devices, presets, and auto-clip** — more brands and titles, community preset path, safer auto triggers.

Milestones 1–5 do not need a driver cert. Start the EV certificate during milestone 1 or 2 so signing does not gate the rest of v1.

## Risks and what to study

| Risk | Why it matters | What to do |
| --- | --- | --- |
| Driver signing | Virtual audio is the "it just works" moment and the longest pole | Start the cert early; ship real-device audio first; attestation to iterate, WHCP before a wide install base |
| Anti-cheat | Kernel audio, capture, and overlays can get flagged (EAC, BattlEye, Vanguard, Ricochet, …) | Prefer WGC or libobs's existing capture paths; no game-process injection in v1; no extra overlay by default; document known-bad titles; in-game defaults should have zero hook surface |
| Vendor coverage | Lighting ≠ DPI ≠ macros; every brand is a new protocol | Publish a support matrix; OpenRGB + VIA first; add one device family you own at a time |
| Spatial audio | Dolby/DTS need licenses | Windows Sonic + open HRTF in v1 |
| Scope | Three pillars plus a driver is a lot | Standalone Sound first; then clips and a narrow device list; scenes and virtual devices after that is already useful |

**Study (real projects):** [OBS Studio](https://github.com/obsproject/obs-studio) / libobs (replay buffer, encoders, GPL), [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) (Windows per-app audio UX), [EqualizerAPO](https://sourceforge.net/projects/equalizerapo/) (APOs, EQ), [RNNoise](https://gitlab.xiph.org/xiph/rnnoise) and [DeepFilterNet](https://github.com/Rikorose/DeepFilterNet) (mic cleanup), [OpenAL Soft](https://github.com/kcat/openal-soft) and [libmysofa](https://github.com/hoene/libmysofa) (HRTF), [OpenRGB](https://gitlab.com/OpenRGBDevelopers/OpenRGB) (lighting, SDK, GPL), [QMK](https://github.com/qmk/qmk_firmware) / [VIA](https://www.caniusevia.com/) / [Vial](https://get.vial.today/), [libratbag](https://github.com/libratbag/libratbag) + [Piper](https://github.com/libratbag/piper), [Solaar](https://github.com/pwr-Solaar/Solaar), [Playnite](https://github.com/JosefNemec/Playnite) (detection), [ShareX](https://github.com/ShareX/ShareX) (capture/export UX), [hidapi](https://github.com/libusb/hidapi). Product UX to look at, not code to copy: SteelSeries Sonar (especially per-game audio presets), Wave Link, Medal, NVIDIA ShadowPlay / Share.

Intended public URLs, when you choose to register them: `playserra.com` and `serra.gg`. Don't register either until you mean to.

## Addendum: Spatial audio decision (supersedes "OpenAL Soft / libmysofa" in the body text above)

Maximus's direction for the spatial audio renderer (milestone 6):

- **Engine:** [Steam Audio](https://valvesoftware.github.io/steam-audio/) (Apache 2.0, v4.8.1+) via the [`audionimbus`](https://crates.io/crates/audionimbus) Rust crate — not OpenAL Soft as the primary path.
- **Rendering model:** treat each channel of the game's 7.1 output as a virtual speaker; render to binaural stereo with a small block size (128–256 samples at 48 kHz) and **bilinear HRTF interpolation** (not nearest-neighbor).
- **HRTF datasets:** bundle **SADIE II** (Apache 2.0) as the default set; ship a few alternates (other SADIE II subjects, HUTUBS, CIPIC); let users load their own SOFA file. Add a quick in-app "which sounds best?" HRTF A/B picker — dataset choice affects perceived quality more than engine choice.
- **Fallback:** Windows Sonic (`ISpatialAudioClient`) stays as the no-library fallback path.
- **Explicitly avoid:** Google Resonance Audio (archived, do not use) and community HeSuVi impulse responses captured from Dolby/DTS/THX (licensing risk).
- **Architecture:** put the renderer behind a trait so OpenAL Soft or the Spatial Audio Framework could be swapped in later using the same SOFA datasets.
