# Releasing Serra

The [Release workflow](../.github/workflows/release.yml) builds the Windows installer. It runs on
every pull request that touches packaging (as a check, nothing is published) and on every `v*` tag
(builds and publishes a GitHub release).

The installer contains:

- the Serra app;
- Serra's audio engine (`engine/serra_apo.dll` and `engine/serra-engine-setup.exe`), which the
  installer sets up on every output device;
- OpenRGB (`openrgb/`), which Serra starts headless for RGB lighting.

It's a per-machine install, so it asks for admin rights once. That's required to set up the audio
engine.

## Cutting a release

1. Bump `version` in `src-tauri/tauri.conf.json` and the workspace `Cargo.toml`, and merge that.
2. Tag the merge commit, for example `git tag v0.2.0 && git push origin v0.2.0`. The tag has to
   match the version, or the workflow stops.
3. The workflow publishes a release with `Serra_<version>_x64-setup.exe`. Once updates are set up,
   it also publishes its `.sig` and `latest.json`.

Without the optional setup below, releases still work. They're just unsigned (Windows SmartScreen
warns on first run) and installed copies can't update themselves.

## One-time setup: in-app updates (free)

Serra's updater only installs releases signed with your own update key. That key is a free
minisign key pair, separate from code signing.

1. On any machine, run `npx @tauri-apps/cli@2 signer generate -w serra-updater.key` and choose a
   password.
2. In the repository's **Settings → Secrets and variables → Actions**:
   - secret `TAURI_SIGNING_PRIVATE_KEY`: the contents of `serra-updater.key`;
   - secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the password;
   - variable `SERRA_UPDATER_PUBKEY`: the contents of `serra-updater.key.pub`.
3. Keep `serra-updater.key` somewhere safe and never commit it. If it's lost, existing installs
   can't update and need a manual reinstall.

Release builds embed the public key, and Settings → About → **Check for updates** reads
`latest.json` from the newest GitHub release.

## One-time setup: code signing (free for open source)

[SignPath Foundation](https://signpath.org) signs open-source projects for free with its own
certificate, which removes the "unknown publisher" warning over time.

1. Apply at https://signpath.org/apply with this repository. They review the project (OSI
   license, public repository, builds from CI). Serra already builds in GitHub Actions.
2. Once accepted, set up in SignPath:
   - a project with slug `serra`;
   - an artifact configuration with slug `installer` that signs the single `.exe`;
   - a signing policy with slug `release-signing`, linked to this repository's GitHub Actions as
     its trusted build system.
3. In the repository's Actions settings, add:
   - secret `SIGNPATH_API_TOKEN`;
   - variable `SIGNPATH_ORGANIZATION_ID`.

From then on, tagged releases are signed before they're published. The updater signature is made
after Authenticode signing, so updates keep verifying.
