# Manual Windows test checklist

Run this on a real Windows 10 2004+ or Windows 11 PC before ticking a roadmap phase. Logs are at `%LOCALAPPDATA%\com.serra.app\logs\serra.log.*`; attach the latest one to any bug report. Set `SERRA_LOG=debug` for more detail.

Reference hardware: a Razer headset, a HyperX keyboard and a Logitech mouse.

## Every build

- [ ] Serra starts, shows the tray icon, and the log file gets a "Serra starting" line.
- [ ] Closing the window hides it to the tray; Quit in the tray exits.
- [ ] Opening the built `ui/dist/index.html` in a browser shows "Serra isn't running here", not fake data.

## Sound

- [ ] Each output channel's device list matches Windows' playback devices; Mic matches recording devices.
- [ ] With Spotify playing, the Media fader and mute change Spotify's volume in Windows' Volume mixer.
- [ ] With Discord in a call, the Chat fader changes Discord's volume.
- [ ] Launch a catalog game (for example Valorant or CS2): its audio follows the Game fader.
- [ ] ChatMix: dragging toward Chat lowers the game; toward Game lowers Discord; the centre leaves both at the fader level.
- [ ] Unplug and replug the headset: channels rebind with no restart.
- [ ] EQ, surround and mic effects are **not shown** (until Phase 2 turns them on).

## Detection

- [ ] Launching a catalog game shows it as detected within about 3 seconds; quitting clears it.
- [ ] With "Apply game presets automatically" on, the game's level preset applies on launch.

## Shell

- [ ] Global hotkeys fire while a game is focused; assigning a hotkey that's already taken shows a conflict.
- [ ] "Minimize to tray" hides Serra when a game takes focus and restores it after the game exits.
- [ ] Start with Windows survives a reboot.

## Clips (Phase 1 will extend this)

- [ ] Arming the buffer and pressing the clip hotkey saves a file into Videos\Serra that appears in the library.
- [ ] Rename and delete work and survive restarting Serra.

## Devices (Phase 4 will extend this)

- [ ] The Logitech mouse, HyperX keyboard and Razer headset are listed, and unplugging one updates the list.
- [ ] Devices without a supported protocol show no DPI, polling or lighting controls.
