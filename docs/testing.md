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
- [ ] Before the audio engine is installed: EQ, surround and mic effects are **not shown**.

### Audio engine (Phase 2)

The installer sets this up. For a dev build, run `cargo build --release -p serra-apo`, then from an **admin** terminal run `target\release\serra-engine-setup.exe install`. Audio cuts out for a second while Windows Audio restarts (only when something changed, so running it again is harmless).

- [ ] `serra-engine-setup status` lists each output device as `enabled`, with any vendor effects (Realtek/Dolby/THX) still in its chain after Serra's.
- [ ] With Serra closed, everything sounds exactly as before (the engine passes audio through untouched).
- [ ] Open Serra: the EQ controls appear on Game/Chat/Media. Serra's log says `connected to Serra's audio engine`.
- [ ] Play a game with Discord and Spotify running. Within ~2 s of each app making sound, a strong Game EQ preset (for example Night) changes only the game's sound, not Discord or Spotify.
- [ ] Boosting a band a lot doesn't clip or distort (the safety limiter catches it).
- [ ] No added latency: compare a game's audio/visual sync and Discord's voice delay with the engine on and off.
- [ ] Switching EQ presets mid-game produces no clicks.
- [ ] `serra-engine-setup uninstall` puts every device's chain back to what it was, and audio still works.
- [ ] If EQ never applies, run `status` and check whether "audio enhancements are off" for that device (Windows then skips every effect).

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

## Devices

- [ ] **G502 (any G502 model):** listed once (not as a generic HID mouse), with its real name, current DPI, DPI stages and polling rate.
- [ ] Clicking a DPI stage changes the cursor speed immediately; the value shown matches.
- [ ] Polling-rate choices match what the mouse supports (G502 HERO: 125/250/500/1000 Hz) and switching works.
- [ ] G502 Lightspeed only: battery shows and changes over time; it shows "Wireless".
- [ ] Unplug/replug the mouse (or receiver): it disappears and comes back with no restart.
- [ ] **BlackShark V2 (wired, via its USB sound card):** listed as a headset with a Sidetone slider. Talking with the slider up, you hear yourself in the headset with no delay; at 0 you don't. The Sound settings → BlackShark → Properties → Levels → "Microphone" slider moves with it.
- [ ] **HyperX Alloy Origins:** with the installed Serra (which ships OpenRGB and starts it in the background), the keyboard appears within ~10 s of launch with Lighting on/off and brightness, and both change the keyboard. In a dev build, run `OpenRGB.exe --server` yourself first.
- [ ] If you already run OpenRGB with its SDK server on, Serra uses that one and doesn't start a second copy.
- [ ] Quitting Serra stops the OpenRGB it started (no `OpenRGB.exe` left in Task Manager).

## Scenes (Phase 5)

- [ ] Turn **Scenes** on (top right of the Scenes page). Pick a scene, include Sound and Devices, set some levels/EQ and a DPI, and press **Save current settings**. Change those settings, then set the scene active: everything goes back to what was saved.
- [ ] A scene with Clips included restores the replay buffer on/off, length and encoder.
- [ ] Bind a scene to a game ("Switch to this scene when playing"), launch the game: Serra switches to it. Quit the game: it goes back to Desktop. A scene picked by hand isn't replaced when no game runs.
- [ ] Unplug the mouse, then activate a scene that changes its DPI: the scene still applies (the mouse gets the DPI when it's plugged back in).
- [ ] Scenes and their saved settings survive restarting Serra.
- [ ] The Switch scene hotkey cycles scenes and applies them.

## Installer and updates (Phase 5)

- [ ] Run the installer from the latest Release workflow run (artifact `serra-installer`). It asks for admin rights once, and its log shows "Setting up Serra's audio engine..." with each output device enabled.
- [ ] After install, EQ works with no manual setup, and Settings → Audio engine shows every output device `[on ]`.
- [ ] Plug in a new USB headset or dock: Settings → Audio engine shows it `[off]`; **Turn on** asks for admin rights, then shows it `[on ]`, and EQ works on it.
- [ ] Uninstalling Serra removes the engine (`serra-engine-setup status` from the build folder shows no device enabled) and audio still works.
- [ ] Once updates are configured (see [releasing.md](releasing.md)): Settings → About → **Check for updates** finds a newer release, and **Install** updates and restarts Serra.
