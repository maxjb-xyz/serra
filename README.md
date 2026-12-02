# Serra

Windows-first gamer console for **sound**, **clips**, and **peripherals** — one dark, fast desktop app meant to replace the pile of vendor utilities most PC gamers leave running (SteelSeries GG/Sonar, iCUE, G HUB, Synapse, OBS just for a replay buffer).

Each pillar (Sound, Clips, Devices) works entirely on its own. Optional **Game Scenes** can bundle any subset of them per game. Free, ad-free, no account. Built in public. Rust + Tauri. Linux support later.

> **Status: early build.** Per-app volume channels, game detection, hotkeys and the clip library work today; EQ, real clip encoding and device controls are in progress. See [docs/ROADMAP.md](docs/ROADMAP.md) for exactly what works.

## Why

Most PC gamers run 3-5 vendor utilities simultaneously just to mix audio, save a clip, and set mouse DPI. Each is a separate account, a separate tray icon, a separate auto-updater, usually with upsells. Serra is one app for the parts of those tools people actually use daily.

## Pillars

- **Sound** — 5-channel mixer (Game/Chat/Media/Mic/Aux), per-channel EQ, mic chain (gain/gate/noise suppression/limiter), spatial audio (Windows Sonic + open HRTF), per-game audio presets (Sonar-style), live meters.
- **Clips** — rolling replay buffer of your screen with system audio, hardware H.264 (NVENC/AMF/Quick Sync) saved as MP4 on a global hotkey, plus a local library.
- **Devices** — mice/keyboards/headsets: DPI, polling, lighting (OpenRGB), macros/keybinds, battery status where reported.
- **Game Scenes** *(opt-in)* — named bundles that can override any subset of the three pillars, auto-applied on game detection or switched by hand.

## Build instructions

Serra targets Windows first. The Rust crates are OS-aware (`cfg(windows)` for real backends, mock backends elsewhere) so core logic can be developed and unit-tested on any OS; the Tauri shell and hardware backends need Windows to run end-to-end.

Prerequisites:
- [Rust](https://rustup.rs/) (stable)
- [Node.js](https://nodejs.org/) 20+ and npm
- LLVM/Clang with `libclang` available (required by `audionimbus-sys` bindgen)
- Visual Studio Build Tools with the MSVC toolchain and Windows 10/11 SDK
- WebView2 Runtime (included with supported Windows versions)
- Windows 10 2004+ or Windows 11 for full functionality

```sh
# Rust workspace — crate unit tests, any OS
cargo test --workspace

# UI dev server
cd ui && npm install && npm run dev

# Full Tauri app (Windows for real device/audio access)
cd src-tauri && cargo tauri dev
```

`cargo tauri` comes from the Tauri CLI (`cargo install tauri-cli --version "^2"`). `cargo tauri dev` starts the Vite dev server itself (port 1420) and `cargo tauri build` builds `ui/dist` first. The shell targets Windows; on Linux only its platform-neutral glue is compiled and tested for now.

## Current device/preset support

See [docs/device-support.md](docs/device-support.md) for the live support matrix (updated as devices are added).

## Repo layout

```
serra/
  crates/
    serra-audio/      # WASAPI, mixer, EQ, mic chain, spatial, per-game presets
    serra-capture/     # replay buffer, WGC/libobs, encode, library
    serra-devices/     # HID, OpenRGB lighting, standalone profiles
    serra-detect/      # game process watcher, exe/Steam catalog
    serra-scenes/      # optional layer; depends on pillar crates, not vice versa
    serra-hotkeys/     # global shortcuts, conflicts
  src-tauri/           # Tauri shell: tray, hotkeys, command glue only
  ui/                  # React 19 + Vite + Tailwind + Motion
  presets/             # factory per-game audio presets (JSON)
  docs/                # this overview, roadmap, device support matrix
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for how to propose a device, a preset, or a code change.

## License

[GPL-2.0-or-later](LICENSE). This lets Serra link `libobs` (replay buffer/encoders) and the OpenRGB SDK directly, matching how OBS itself is licensed. The Windows installer bundles [OpenRGB](https://codeberg.org/OpenRGB/OpenRGB) (GPL-2.0) for RGB lighting; its source location ships next to it in `openrgb/SOURCE.txt`. Serra does **not** bundle VB-Audio Cable or Voicemeeter — those remain user-provided, their redistribution terms are separate.
