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

## Clips

- [ ] Arming the buffer starts without any picker; the log (`%APPDATA%\..\Local\<app>\logs\serra.log`) shows `replay buffer armed` with the resolution, bitrate and encoder (Nvenc/Amf/Qsv).
- [ ] Windows 11: no yellow capture border appears around the screen.
- [ ] Play a game for 40 s with a 30 s buffer, press the clip hotkey: an `.mp4` appears in Videos\Serra within about 2 s and shows up in the library.
- [ ] The MP4 plays in the Windows Media Player and in a browser, is about 30 s long, is smooth (60 fps), and has game audio in sync with the picture.
- [ ] Clip while nothing is playing: the clip still has a (silent) audio track and plays fine.
- [ ] In-game frame rate drops by less than 5% with the buffer armed (compare with it disarmed). Task Manager shows Serra under ~300 MB RAM.
- [ ] Disarm and re-arm a few times; save works every time and the log has no errors.
- [ ] Rename, delete and Export → MP4 work and survive restarting Serra.
- [ ] If anything fails, send the `serra.log` lines starting at `replay buffer armed`.

## Devices (Phase 4 will extend this)

- [ ] The Logitech mouse, HyperX keyboard and Razer headset are listed, and unplugging one updates the list.
- [ ] Devices without a supported protocol show no DPI, polling or lighting controls.
