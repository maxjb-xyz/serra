# Contributing to Serra

Serra is built in public. Issues and PRs welcome.

## Proposing a device

Open an issue labeled `devices` with:
- Device name, brand, type (mouse/keyboard/headset/DAC-amp)
- What it already exposes over standard HID (battery, DPI readback) vs vendor-proprietary features
- Whether the vendor publishes an open protocol/SDK, or whether this would need reverse engineering
- If you own the hardware and can test, say so — unverified protocol additions are much higher risk to merge

Official/open interfaces (OpenRGB, VIA/Vial/QMK) are preferred over reverse-engineered vendor protocols. Reverse-engineered stacks are a legal and maintenance risk and get added slowly, device family by device family.

## Proposing a per-game audio preset

Presets are plain JSON in `presets/`. Open a PR with:
- The game it targets (exe name / Steam AppID if known)
- The channel EQ / spatial settings and why (e.g. footstep/comms emphasis for a competitive shooter)
- Keep it a pure data file — no code changes needed for a preset-only PR

## Proposing a code change

1. Check existing issues/milestones in [docs/ROADMAP.md](docs/ROADMAP.md) first.
2. Keep pillar crates independent — `serra-audio`, `serra-capture`, `serra-devices` must never depend on `serra-scenes` or on each other. `serra-scenes` depends on the pillar crates, never the reverse.
3. `src-tauri/` stays thin: command glue only, no business logic.
4. Run `cargo fmt`, `cargo clippy --workspace`, `cargo test --workspace` before opening a PR.
5. CI builds and tests the full workspace on `windows-latest`. A PR needs a green CI run.

## Labels

`audio`, `clips`, `devices`, `presets`, `scenes`, `good first issue`.

## Code of conduct

Be respectful. Assume good faith. No harassment, no gatekeeping on first contributions.
