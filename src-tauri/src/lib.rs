//! Serra desktop shell: window, tray, hotkeys, and IPC glue over the `serra-*` crates.
//! Keep logic in the crates — this crate only adapts them to Tauri (see docs/serra-overview.md).

// On Linux only the platform-neutral glue is built (see Cargo.toml); outside tests nothing calls it.
#![cfg_attr(target_os = "linux", allow(dead_code))]

mod capture_state;
mod detect_state;
mod devices_state;
mod dto;
mod engine;
mod engine_setup;
mod hotkeys_state;
mod logging;
mod openrgb_server;
mod scenes_state;
mod settings_state;
mod state;

#[cfg(not(target_os = "linux"))]
mod commands;
#[cfg(not(target_os = "linux"))]
mod performance;
#[cfg(not(target_os = "linux"))]
mod tray;

#[cfg(not(target_os = "linux"))]
pub use app::run;

#[cfg(not(target_os = "linux"))]
mod app {
    use crate::capture_state::CaptureShell;
    use crate::commands::{self, MeterStreams};
    use crate::detect_state::DetectShell;
    use crate::devices_state::DevicesShell;
    use crate::engine::AudioEngine;
    use crate::hotkeys_state::{HotkeysShell, SAVE_CLIP, SWITCH_SCENE, TOGGLE_MUTE};
    use crate::performance::PerformanceState;
    use crate::scenes_state::ScenesShell;
    use crate::settings_state::SettingsShell;
    use crate::state::AudioShell;
    use crate::tray;
    use serra_audio::{DeviceChange, DeviceChangeCallback};
    use serra_detect::GameDetector;
    use std::collections::HashMap;
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::Duration;
    use tauri::{AppHandle, Emitter, Manager, WindowEvent};

    /// Real WASAPI on Windows; serra-audio's mock elsewhere (same split serra-audio uses).
    #[cfg(windows)]
    fn make_backend() -> anyhow::Result<serra_audio::WasapiBackend> {
        serra_audio::WasapiBackend::new()
    }
    #[cfg(not(windows))]
    fn make_backend() -> anyhow::Result<serra_audio::MockBackend> {
        Ok(serra_audio::MockBackend::default())
    }

    #[cfg(not(windows))]
    fn make_capture_backend() -> serra_capture::MockCaptureBackend {
        serra_capture::MockCaptureBackend::default()
    }

    #[cfg(windows)]
    fn make_devices_backend() -> serra_devices::Result<serra_devices::WindowsHidBackend> {
        serra_devices::WindowsHidBackend::new()
    }
    #[cfg(not(windows))]
    fn make_devices_backend() -> serra_devices::Result<serra_devices::MockDeviceBackend> {
        Ok(serra_devices::MockDeviceBackend::default())
    }

    #[cfg(windows)]
    fn make_detect_backend() -> serra_detect::WindowsProcessWatcher {
        serra_detect::WindowsProcessWatcher::default()
    }
    #[cfg(not(windows))]
    fn make_detect_backend() -> serra_detect::MockProcessWatcher {
        serra_detect::MockProcessWatcher::default()
    }

    /// Construct capture state. Arming records the primary monitor; nothing is opened until then.
    #[cfg(windows)]
    fn make_capture_backend(app: &tauri::App) -> anyhow::Result<serra_capture::WgcCaptureBackend> {
        let save_path = app.path().video_dir()?.join("Serra");
        Ok(serra_capture::WgcCaptureBackend::new_unconfigured(
            save_path,
            "Ctrl+Shift+F10".to_owned(),
        ))
    }

    /// Keeps the background log writer alive for the app's lifetime.
    struct LogGuard(#[allow(dead_code)] tracing_appender::non_blocking::WorkerGuard);

    pub fn run() {
        tauri::Builder::default()
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None,
            ))
            .plugin(tauri_plugin_updater::Builder::new().build())
            .manage(MeterStreams::default())
            .manage(PerformanceState::default())
            .manage(crate::openrgb_server::OpenRgbServer::default())
            .setup(|app| {
                match crate::logging::init(&app.path().app_log_dir()?) {
                    Ok(guard) => {
                        app.manage(LogGuard(guard));
                    }
                    Err(error) => eprintln!("serra: file logging unavailable: {error:#}"),
                }
                let handle = app.handle().clone();
                let (change_tx, change_rx) = mpsc::channel::<DeviceChange>();
                let on_change: DeviceChangeCallback = Arc::new(move |change| {
                    // Called on a backend-owned (COM) thread: just hand off, never block here.
                    let _ = change_tx.send(change);
                });
                let engine = AudioEngine::spawn(make_backend, on_change)?;
                app.manage(Mutex::new(AudioShell::new(engine)));
                #[cfg(not(windows))]
                app.manage(Mutex::new(CaptureShell::new(make_capture_backend())));
                #[cfg(windows)]
                app.manage(Mutex::new(CaptureShell::new(make_capture_backend(app)?)));
                app.state::<crate::openrgb_server::OpenRgbServer>().start(
                    &crate::openrgb_server::bundled_exe(&app.path().resource_dir()?),
                );
                let (peripheral_tx, peripheral_rx) = mpsc::channel();
                // The bundled OpenRGB server needs a few seconds to come up; refresh the device
                // list then so RGB keyboards appear without the user doing anything.
                let openrgb_tx = peripheral_tx.clone();
                std::thread::spawn(move || {
                    for delay in [4, 8] {
                        std::thread::sleep(Duration::from_secs(delay));
                        let _ = openrgb_tx.send(serra_devices::DeviceId::new("openrgb"));
                    }
                });
                let mut devices = DevicesShell::new(make_devices_backend()?);
                devices.subscribe(move |id| {
                    let _ = peripheral_tx.send(id);
                })?;
                app.manage(Mutex::new(devices));
                let scenes_path = app.path().app_config_dir()?.join("scenes.json");
                let scenes = ScenesShell::load(scenes_path.clone()).unwrap_or_else(|error| {
                    tracing::warn!("starting with default scenes: {error:#}");
                    let _ = std::fs::rename(&scenes_path, scenes_path.with_extension("json.bad"));
                    ScenesShell::load(scenes_path).unwrap_or_default()
                });
                app.manage(Mutex::new(scenes));
                app.manage(Mutex::new(SettingsShell::load(
                    app.path().app_config_dir()?.join("settings.json"),
                )?));
                let hotkey_app = handle.clone();
                let manager = serra_hotkeys::GlobalHotkeyManager::with_handler(move |id| {
                    dispatch_hotkey(&hotkey_app, id);
                })
                .map_err(anyhow::Error::msg)?;
                let clip_combo = app
                    .state::<commands::CaptureState>()
                    .lock()
                    .map_err(|_| anyhow::anyhow!("capture state is poisoned"))?
                    .buffer_state()
                    .hotkey;
                app.manage(Mutex::new(HotkeysShell::load(
                    app.path().app_config_dir()?.join("hotkeys.json"),
                    clip_combo,
                    manager,
                )?));
                let (game_tx, game_rx) = mpsc::channel();
                let presets_dir = app.path().resource_dir()?.join("presets");
                let detector = make_detect_backend();
                detector.subscribe(move |event| {
                    let _ = game_tx.send(event);
                })?;
                app.manage(Mutex::new(DetectShell::new(
                    detector,
                    serra_detect::starter_catalog(),
                    presets_dir,
                )));
                spawn_device_watcher(handle.clone(), change_rx)?;
                spawn_devices_watcher(handle.clone(), peripheral_rx)?;
                spawn_game_watcher(handle.clone(), game_rx)?;
                tray::init(&handle)?;
                Ok(())
            })
            .on_window_event(|window, event| {
                // The UI labels its close button "Close to tray"; Alt+F4 behaves the same.
                // Quitting is done from the tray menu.
                if let WindowEvent::CloseRequested { api, .. } = event {
                    if window.label() == tray::MAIN_WINDOW {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            })
            .invoke_handler(tauri::generate_handler![
                commands::audio_get_mixer,
                commands::audio_list_endpoints,
                commands::audio_set_level,
                commands::audio_toggle_mute,
                commands::audio_set_endpoint,
                commands::audio_set_eq_band,
                commands::audio_set_eq_enabled,
                commands::audio_reset_eq,
                commands::audio_set_spatial,
                commands::audio_set_spatial_hrtf,
                commands::audio_set_mic_chain,
                commands::audio_set_monitor,
                commands::audio_apply_general_preset,
                commands::presets_list_game,
                commands::presets_apply_game,
                commands::audio_subscribe_meters,
                commands::audio_unsubscribe_meters,
                commands::capture_list_clips,
                commands::capture_save_clip,
                commands::capture_delete_clip,
                commands::capture_rename_clip,
                commands::capture_export_clip,
                commands::capture_open_clip,
                commands::capture_get_buffer,
                commands::capture_set_buffer,
                commands::devices_list,
                commands::devices_update,
                commands::detect_catalog,
                commands::detect_active_game,
                commands::detect_dismiss_preset,
                commands::scenes_get,
                commands::scenes_toggle,
                commands::scenes_set_active,
                commands::scenes_update,
                commands::scenes_create,
                commands::scenes_delete,
                commands::scenes_capture,
                commands::engine_status,
                commands::engine_enable,
                commands::updates_check,
                commands::updates_install,
                commands::settings_get,
                commands::settings_set,
                commands::hotkeys_list,
                commands::hotkeys_set,
                crate::performance::performance_configure,
            ])
            .build(tauri::generate_context!())
            .expect("error while building Serra")
            .run(|app, event| {
                if let tauri::RunEvent::Exit = event {
                    app.state::<crate::openrgb_server::OpenRgbServer>().stop();
                }
            });
    }

    /// Re-enumerates endpoints after device add/remove/default changes and emits
    /// `endpoints-changed`. Bursts of notifications (Windows sends several per plug) are coalesced.
    fn spawn_device_watcher(
        app: AppHandle,
        changes: mpsc::Receiver<DeviceChange>,
    ) -> std::io::Result<()> {
        std::thread::Builder::new()
            .name("serra-device-watcher".into())
            .spawn(move || {
                while changes.recv().is_ok() {
                    std::thread::sleep(Duration::from_millis(150));
                    while changes.try_recv().is_ok() {}
                    let shell = app.state::<commands::Shell>();
                    let endpoints = match shell.lock() {
                        Ok(mut shell) => shell.refresh_endpoints(),
                        Err(_) => break,
                    };
                    match endpoints {
                        Ok(endpoints) => {
                            let _ = app.emit("endpoints-changed", endpoints);
                        }
                        Err(error) => tracing::warn!("endpoint refresh failed: {error:#}"),
                    }
                    // A newly connected output device won't have Serra's engine yet; tell the UI
                    // so it can offer to turn it on.
                    if let Ok(dir) = app.path().resource_dir() {
                        match crate::engine_setup::status(&crate::engine_setup::setup_exe(&dir)) {
                            Ok(status) if status.available => {
                                let _ = app.emit("engine-status", status);
                            }
                            Ok(_) => {}
                            Err(error) => tracing::warn!("engine status failed: {error:#}"),
                        }
                    }
                }
            })
            .map(drop)
    }

    /// Re-enumerates peripherals after the backend reports hotplug/battery/control changes.
    fn spawn_devices_watcher(
        app: AppHandle,
        changes: mpsc::Receiver<serra_devices::DeviceId>,
    ) -> std::io::Result<()> {
        std::thread::Builder::new()
            .name("serra-peripheral-watcher".into())
            .spawn(move || {
                while changes.recv().is_ok() {
                    std::thread::sleep(Duration::from_millis(150));
                    while changes.try_recv().is_ok() {}
                    let shell = app.state::<commands::DevicesState>();
                    let devices = match shell.lock() {
                        Ok(mut shell) => shell.refresh_and_rebind(),
                        Err(_) => break,
                    };
                    match devices {
                        Ok(devices) => {
                            let _ = app.emit("devices-changed", devices);
                        }
                        Err(error) => tracing::warn!("peripheral refresh failed: {error}"),
                    }
                }
            })
            .map(drop)
    }

    /// Applies a matching factory preset when the process watcher reports a launch/foreground
    /// change, then broadcasts both the mixer and detect state.
    fn spawn_game_watcher(
        app: AppHandle,
        changes: mpsc::Receiver<serra_detect::DetectionEvent>,
    ) -> std::io::Result<()> {
        std::thread::Builder::new()
            .name("serra-game-watcher".into())
            .spawn(move || {
                let mut game_pids = HashMap::new();
                let mut foreground_pid = None;
                let mut scene_game: Option<String> = None;
                while let Ok(event) = changes.recv() {
                    let game_focused = matches!(
                        &event,
                        serra_detect::DetectionEvent::GameLaunched(_)
                            | serra_detect::DetectionEvent::ForegroundChanged(Some(_))
                    );
                    let next_foreground_pid = match &event {
                        serra_detect::DetectionEvent::GameLaunched(game) => {
                            game_pids.insert(game.game_id.clone(), game.pid);
                            foreground_pid
                        }
                        serra_detect::DetectionEvent::ForegroundChanged(Some(game_id)) => {
                            game_pids.get(game_id).copied()
                        }
                        serra_detect::DetectionEvent::ForegroundChanged(None) => None,
                        serra_detect::DetectionEvent::GameExited(game_id) => {
                            let exited_pid = game_pids.remove(game_id);
                            if exited_pid == foreground_pid {
                                None
                            } else {
                                foreground_pid
                            }
                        }
                    };
                    if next_foreground_pid != foreground_pid {
                        foreground_pid = next_foreground_pid;
                        let audio_shell = app.state::<commands::Shell>();
                        let result = match audio_shell.lock() {
                            Ok(shell) => shell.engine().set_game_target(foreground_pid),
                            Err(_) => break,
                        };
                        if let Err(error) = result {
                            tracing::warn!("game audio target update failed: {error:#}");
                        }
                    }
                    let detect_shell = app.state::<commands::DetectState>();
                    let update = match detect_shell.lock() {
                        Ok(mut shell) => shell.handle_event(event),
                        Err(_) => break,
                    };
                    let (active, preset) = match update {
                        Ok(update) => update,
                        Err(error) => {
                            tracing::warn!("game detection update failed: {error:#}");
                            continue;
                        }
                    };
                    let mut active = active;
                    // A scene bound to the game takes over its Sound when it overrides Sound.
                    let game_id = active.as_ref().map(|active| active.game.id.clone());
                    let mut scene_owns_sound = false;
                    if game_id != scene_game {
                        scene_game.clone_from(&game_id);
                        let scenes = app.state::<commands::ScenesState>();
                        let result = match scenes.lock() {
                            Ok(mut scenes) => scenes
                                .follow_game(game_id.as_deref(), &mut commands::AppPillars(&app)),
                            Err(_) => break,
                        };
                        match result {
                            Ok(Some(state)) => {
                                scene_owns_sound = state
                                    .active
                                    .as_ref()
                                    .and_then(|id| state.scenes.iter().find(|s| &s.id == id))
                                    .is_some_and(|scene| {
                                        scene.overrides.contains(&serra_scenes::Pillar::Sound)
                                    });
                                let _ = app.emit("scene-changed", state);
                            }
                            Ok(None) => {}
                            Err(error) => tracing::warn!("scene auto-switch failed: {error:#}"),
                        }
                    }
                    let auto_apply = match app.state::<commands::SettingsState>().lock() {
                        Ok(settings) => {
                            !scene_owns_sound
                                && settings
                                    .get()
                                    .should_auto_apply_game_preset(preset.is_some())
                        }
                        Err(_) => break,
                    };
                    if auto_apply {
                        let preset = preset.expect("availability checked above");
                        let game_id = preset.game_id.clone();
                        let audio_shell = app.state::<commands::Shell>();
                        let mixer = match audio_shell.lock() {
                            Ok(mut shell) => shell.apply_game_preset(preset),
                            Err(_) => break,
                        };
                        match mixer {
                            Ok(mixer) => {
                                let detect = app.state::<commands::DetectState>();
                                if let Ok(mut detect) = detect.lock() {
                                    active = detect.mark_auto_applied(&game_id);
                                }
                                let _ = app.emit("mixer-changed", mixer);
                            }
                            Err(error) => {
                                tracing::warn!("game preset auto-apply failed: {error:#}")
                            }
                        }
                    }
                    let _ = app.emit("game-preset-changed", active);
                    app.state::<PerformanceState>()
                        .game_focus_changed(&app, game_focused);
                }
            })
            .map(drop)
    }

    fn dispatch_hotkey(app: &AppHandle, id: &str) {
        match id {
            SAVE_CLIP => {
                if let Ok(mut shell) = app.state::<commands::CaptureState>().lock() {
                    if let Ok(clip) = shell.save_clip(serra_capture::ClipTrigger::Hotkey) {
                        let _ = app.emit("clip-saved", clip);
                    }
                }
            }
            TOGGLE_MUTE => {
                if let Ok(mut shell) = app.state::<commands::Shell>().lock() {
                    if shell.toggle_mute(crate::dto::Channel::Game).is_ok() {
                        let _ = app.emit("mixer-changed", shell.snapshot());
                    }
                }
            }
            SWITCH_SCENE => {
                if let Ok(mut shell) = app.state::<commands::ScenesState>().lock() {
                    let current = shell.state();
                    if !current.scenes.is_empty() {
                        let index = current
                            .active
                            .as_ref()
                            .and_then(|active| {
                                current.scenes.iter().position(|scene| &scene.id == active)
                            })
                            .map_or(0, |index| (index + 1) % current.scenes.len());
                        match shell.set_active(
                            Some(current.scenes[index].id.clone()),
                            &mut commands::AppPillars(app),
                        ) {
                            Ok(state) => {
                                let _ = app.emit("scene-changed", state);
                            }
                            Err(error) => tracing::warn!("scene switch failed: {error:#}"),
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
