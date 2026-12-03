//! `#[tauri::command]` handlers — thin wrappers over [`AudioShell`]. Names match the comments in
//! `ui/src/lib/api.ts`. Arguments arrive camelCase from JS and are mapped to snake_case by Tauri.
//!
//! Sound, detect, clips, devices, scenes, settings, and hotkeys are wired to their shell owners.

use crate::capture_state::{BufferPatch, CaptureShell, ClipDto};
use crate::detect_state::{ActiveGamePreset, DetectShell, DetectedGameDto};
use crate::devices_state::{DevicePatch, DevicesShell};
use crate::dto::{
    meter_frames, AudioEndpoint, Channel, ChannelState, GamePreset, GeneralPreset, MeterFrame,
    MicChain, MicChainPatch, MixerState, MonitorMix, MonitorPatch, SpatialMode,
};
use crate::hotkeys_state::HotkeysShell;
use crate::scenes_state::ScenesShell;
use crate::settings_state::{Settings, SettingsPatch, SettingsShell};
use crate::state::AudioShell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::ipc::Channel as IpcChannel;
use tauri::{AppHandle, Emitter, Manager, State};

pub type Shell = Mutex<AudioShell>;
pub type CaptureState = Mutex<CaptureShell>;
pub type DevicesState = Mutex<DevicesShell>;
pub type DetectState = Mutex<DetectShell>;
pub type ScenesState = Mutex<ScenesShell>;
pub type SettingsState = Mutex<SettingsShell>;
pub type HotkeysState = Mutex<HotkeysShell>;
/// Errors cross IPC as plain strings; the UI's `report()` shows them.
type CmdResult<T> = Result<T, String>;

fn lock<'a>(shell: &'a State<'_, Shell>) -> CmdResult<MutexGuard<'a, AudioShell>> {
    shell
        .lock()
        .map_err(|_| "audio state is poisoned (a previous command panicked)".to_owned())
}

fn err(error: anyhow::Error) -> String {
    format!("{error:#}")
}

fn lock_capture<'a>(shell: &'a State<'_, CaptureState>) -> CmdResult<MutexGuard<'a, CaptureShell>> {
    shell
        .lock()
        .map_err(|_| "capture state is poisoned (a previous command panicked)".to_owned())
}

fn lock_devices<'a>(shell: &'a State<'_, DevicesState>) -> CmdResult<MutexGuard<'a, DevicesShell>> {
    shell
        .lock()
        .map_err(|_| "devices state is poisoned (a previous command panicked)".to_owned())
}

fn lock_detect<'a>(shell: &'a State<'_, DetectState>) -> CmdResult<MutexGuard<'a, DetectShell>> {
    shell
        .lock()
        .map_err(|_| "detect state is poisoned (a previous command panicked)".to_owned())
}

fn lock_scenes<'a>(shell: &'a State<'_, ScenesState>) -> CmdResult<MutexGuard<'a, ScenesShell>> {
    shell
        .lock()
        .map_err(|_| "scenes state is poisoned (a previous command panicked)".to_owned())
}

fn lock_settings<'a>(
    shell: &'a State<'_, SettingsState>,
) -> CmdResult<MutexGuard<'a, SettingsShell>> {
    shell
        .lock()
        .map_err(|_| "settings state is poisoned (a previous command panicked)".to_owned())
}

fn emit_event<T: serde::Serialize + Clone>(app: &AppHandle, name: &str, payload: &T) {
    if let Err(error) = app.emit(name, payload) {
        tracing::warn!("failed to emit {name}: {error}");
    }
}

/// Emits `mixer-changed` so every view picks up a mix change it didn't initiate.
fn emit_mixer_changed(app: &AppHandle, state: &MixerState) {
    if let Err(error) = app.emit("mixer-changed", state) {
        tracing::warn!("failed to emit mixer-changed: {error}");
    }
}

#[tauri::command]
pub fn audio_get_mixer(shell: State<'_, Shell>) -> CmdResult<MixerState> {
    Ok(lock(&shell)?.snapshot())
}

#[tauri::command]
pub fn audio_list_endpoints(shell: State<'_, Shell>) -> CmdResult<Vec<AudioEndpoint>> {
    lock(&shell)?.refresh_endpoints().map_err(err)
}

#[tauri::command]
pub fn audio_set_level(
    shell: State<'_, Shell>,
    channel: Channel,
    level: f32,
) -> CmdResult<ChannelState> {
    lock(&shell)?.set_level(channel, level).map_err(err)
}

#[tauri::command]
pub fn audio_toggle_mute(shell: State<'_, Shell>, channel: Channel) -> CmdResult<ChannelState> {
    lock(&shell)?.toggle_mute(channel).map_err(err)
}

#[tauri::command]
pub fn audio_set_endpoint(
    shell: State<'_, Shell>,
    channel: Channel,
    endpoint: String,
) -> CmdResult<ChannelState> {
    lock(&shell)?.set_endpoint(channel, endpoint).map_err(err)
}

#[tauri::command]
pub fn audio_set_eq_band(
    shell: State<'_, Shell>,
    channel: Channel,
    band: usize,
    db: f32,
) -> CmdResult<ChannelState> {
    lock(&shell)?.set_eq_band(channel, band, db).map_err(err)
}

#[tauri::command]
pub fn audio_set_eq_enabled(
    shell: State<'_, Shell>,
    channel: Channel,
    enabled: bool,
) -> CmdResult<ChannelState> {
    lock(&shell)?.set_eq_enabled(channel, enabled).map_err(err)
}

#[tauri::command]
pub fn audio_reset_eq(shell: State<'_, Shell>, channel: Channel) -> CmdResult<ChannelState> {
    lock(&shell)?.reset_eq(channel).map_err(err)
}

#[tauri::command]
pub fn audio_set_spatial(shell: State<'_, Shell>, mode: SpatialMode) -> CmdResult<MixerState> {
    lock(&shell)?.set_spatial(mode).map_err(err)
}

#[cfg_attr(not(target_os = "linux"), tauri::command)]
pub fn audio_set_spatial_hrtf(
    shell: State<'_, Shell>,
    dataset_id: String,
) -> CmdResult<MixerState> {
    lock(&shell)?.set_spatial_hrtf(dataset_id).map_err(err)
}

#[tauri::command]
pub fn audio_set_mic_chain(shell: State<'_, Shell>, patch: MicChainPatch) -> CmdResult<MicChain> {
    Ok(lock(&shell)?.set_mic_chain(patch))
}

#[tauri::command]
pub fn audio_set_monitor(shell: State<'_, Shell>, patch: MonitorPatch) -> CmdResult<MonitorMix> {
    lock(&shell)?.set_monitor(patch).map_err(err)
}

#[tauri::command]
pub fn audio_apply_general_preset(
    app: AppHandle,
    shell: State<'_, Shell>,
    preset: GeneralPreset,
) -> CmdResult<MixerState> {
    let state = lock(&shell)?.apply_general_preset(preset).map_err(err)?;
    emit_mixer_changed(&app, &state);
    Ok(state)
}

#[tauri::command]
pub fn presets_list_game(shell: State<'_, DetectState>) -> CmdResult<Vec<GamePreset>> {
    lock_detect(&shell)?.game_presets().map_err(err)
}

#[tauri::command]
pub fn presets_apply_game(
    app: AppHandle,
    shell: State<'_, Shell>,
    detect: State<'_, DetectState>,
    id: String,
) -> CmdResult<MixerState> {
    let preset = lock_detect(&detect)?
        .game_preset(&id)
        .map_err(err)?
        .ok_or_else(|| format!("unknown game preset {id}"))?;
    let state = lock(&shell)?.apply_game_preset(preset).map_err(err)?;
    emit_mixer_changed(&app, &state);
    Ok(state)
}

// ───────────────────────────── meter streaming ─────────────────────────────

/// ~60 Hz, matching the canvas meters' frame loop.
const METER_INTERVAL: Duration = Duration::from_millis(16);
/// Back-off while the backend is erroring (e.g. no audio device), to avoid a hot loop.
const METER_RETRY: Duration = Duration::from_secs(1);

/// Active meter streams, keyed by the id returned to the UI.
#[derive(Default)]
pub struct MeterStreams {
    next_id: AtomicU32,
    active: Mutex<HashMap<u32, Arc<AtomicBool>>>,
}

/// Starts streaming `MeterFrame[]` over a Tauri channel until `audio_unsubscribe_meters` is
/// called or the webview drops the channel.
#[tauri::command]
pub fn audio_subscribe_meters(
    shell: State<'_, Shell>,
    streams: State<'_, MeterStreams>,
    on_frames: IpcChannel<Vec<MeterFrame>>,
) -> CmdResult<u32> {
    let engine = lock(&shell)?.engine().clone();
    let id = streams.next_id.fetch_add(1, Ordering::Relaxed);
    let stop = Arc::new(AtomicBool::new(false));
    streams
        .active
        .lock()
        .map_err(|_| "meter registry poisoned".to_owned())?
        .insert(id, stop.clone());
    std::thread::Builder::new()
        .name(format!("serra-meters-{id}"))
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match engine.read_meters() {
                    Ok(peaks) => {
                        if on_frames.send(meter_frames(&peaks)).is_err() {
                            break;
                        }
                        std::thread::sleep(METER_INTERVAL);
                    }
                    Err(_) => std::thread::sleep(METER_RETRY),
                }
            }
        })
        .map_err(|e| format!("failed to start meter stream: {e}"))?;
    Ok(id)
}

#[tauri::command]
pub fn audio_unsubscribe_meters(streams: State<'_, MeterStreams>, id: u32) -> CmdResult<()> {
    if let Some(stop) = streams
        .active
        .lock()
        .map_err(|_| "meter registry poisoned".to_owned())?
        .remove(&id)
    {
        stop.store(true, Ordering::Relaxed);
    }
    Ok(())
}

// ───────────────────────────── detect ─────────────────────────────

#[tauri::command]
pub fn detect_catalog(shell: State<'_, DetectState>) -> CmdResult<Vec<DetectedGameDto>> {
    Ok(lock_detect(&shell)?.catalog())
}

#[tauri::command]
pub fn detect_active_game(shell: State<'_, DetectState>) -> CmdResult<Option<ActiveGamePreset>> {
    lock_detect(&shell)?.active_game().map_err(err)
}

#[tauri::command]
pub fn detect_dismiss_preset(
    app: AppHandle,
    shell: State<'_, DetectState>,
) -> CmdResult<Option<ActiveGamePreset>> {
    let active = lock_detect(&shell)?.dismiss().map_err(err)?;
    emit_event(&app, "game-preset-changed", &active);
    Ok(active)
}

// ───────────────────────────── capture ─────────────────────────────

#[tauri::command]
pub fn capture_list_clips(shell: State<'_, CaptureState>) -> CmdResult<Vec<ClipDto>> {
    lock_capture(&shell)?.list_clips().map_err(err)
}

#[tauri::command]
pub fn capture_save_clip(
    app: AppHandle,
    shell: State<'_, CaptureState>,
    trigger: serra_capture::ClipTrigger,
) -> CmdResult<ClipDto> {
    let clip = lock_capture(&shell)?.save_clip(trigger).map_err(err)?;
    emit_event(&app, "clip-saved", &clip);
    let behavior = app.state::<crate::performance::PerformanceState>();
    let _notifications_held = behavior.notifications_held();
    // The tray pill is intentionally allowed in quiet mode: unlike an OS notification it cannot
    // steal focus. Future notification producers should use `notifications_held()` instead.
    if behavior.show_tray_pill() {
        let buffer = lock_capture(&shell)?.buffer_state();
        crate::tray::flash_clip_saved(&app, &clip.title, buffer);
    }
    Ok(clip)
}

#[tauri::command]
pub fn capture_delete_clip(
    shell: State<'_, CaptureState>,
    id: serra_capture::ClipId,
) -> CmdResult<Vec<ClipDto>> {
    lock_capture(&shell)?.delete_clip(id).map_err(err)
}

#[tauri::command]
pub fn capture_rename_clip(
    shell: State<'_, CaptureState>,
    id: serra_capture::ClipId,
    title: String,
) -> CmdResult<Vec<ClipDto>> {
    lock_capture(&shell)?.rename_clip(id, title).map_err(err)
}

#[tauri::command]
pub fn capture_export_clip(
    shell: State<'_, CaptureState>,
    id: serra_capture::ClipId,
    format: serra_capture::ExportFormat,
) -> CmdResult<std::path::PathBuf> {
    lock_capture(&shell)?.export_clip(id, format).map_err(err)
}

#[tauri::command]
pub fn capture_open_clip(
    shell: State<'_, CaptureState>,
    id: serra_capture::ClipId,
    reveal: bool,
) -> CmdResult<()> {
    let path = lock_capture(&shell)?.clip_path(&id).map_err(err)?;
    #[cfg(windows)]
    let mut command = if reveal {
        let mut command = std::process::Command::new("explorer.exe");
        command.arg(format!("/select,{}", path.display()));
        command
    } else {
        let mut command = std::process::Command::new("cmd.exe");
        command.args(["/C", "start", ""]).arg(&path);
        command
    };
    #[cfg(not(windows))]
    let mut command = {
        let target = if reveal {
            path.parent().unwrap_or(&path)
        } else {
            &path
        };
        let mut command = std::process::Command::new("xdg-open");
        command.arg(target);
        command
    };
    command
        .spawn()
        .map(drop)
        .map_err(|error| format!("failed to open {}: {error}", path.display()))
}

#[tauri::command]
pub fn capture_get_buffer(shell: State<'_, CaptureState>) -> CmdResult<serra_capture::BufferState> {
    Ok(lock_capture(&shell)?.buffer_state())
}

#[tauri::command]
pub async fn capture_set_buffer(
    app: AppHandle,
    shell: State<'_, CaptureState>,
    hotkeys: State<'_, HotkeysState>,
    patch: BufferPatch,
) -> CmdResult<serra_capture::BufferState> {
    if let Some(combo) = &patch.hotkey {
        hotkeys
            .lock()
            .map_err(|_| "hotkey state is poisoned".to_owned())?
            .set_clip(combo.clone())
            .map_err(err)?;
    }
    let state = lock_capture(&shell)?.set_buffer(patch).map_err(err)?;
    emit_event(&app, "buffer-changed", &state);
    if app
        .state::<crate::performance::PerformanceState>()
        .show_tray_pill()
    {
        crate::tray::update_buffer(&app, &state);
    }
    Ok(state)
}

// ───────────────────────────── devices ─────────────────────────────

#[tauri::command]
pub fn devices_list(shell: State<'_, DevicesState>) -> CmdResult<Vec<serra_devices::Device>> {
    lock_devices(&shell)?
        .list()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn devices_update(
    app: AppHandle,
    shell: State<'_, DevicesState>,
    id: serra_devices::DeviceId,
    patch: DevicePatch,
) -> CmdResult<Vec<serra_devices::Device>> {
    let devices = lock_devices(&shell)?
        .update(id, patch)
        .map_err(|error| error.to_string())?;
    emit_event(&app, "devices-changed", &devices);
    Ok(devices)
}

// ───────────────────────────── scenes ─────────────────────────────

#[tauri::command]
pub fn scenes_get(shell: State<'_, ScenesState>) -> CmdResult<serra_scenes::SceneState> {
    Ok(lock_scenes(&shell)?.state())
}

#[tauri::command]
pub fn scenes_toggle(
    app: AppHandle,
    shell: State<'_, ScenesState>,
    enabled: Option<bool>,
) -> CmdResult<serra_scenes::SceneState> {
    let state = lock_scenes(&shell)?
        .toggle(enabled, &mut AppPillars(&app))
        .map_err(err)?;
    emit_event(&app, "scene-changed", &state);
    Ok(state)
}

#[tauri::command]
pub fn scenes_set_active(
    app: AppHandle,
    shell: State<'_, ScenesState>,
    id: Option<serra_scenes::SceneId>,
) -> CmdResult<serra_scenes::SceneState> {
    let state = lock_scenes(&shell)?
        .set_active(id, &mut AppPillars(&app))
        .map_err(err)?;
    emit_event(&app, "scene-changed", &state);
    Ok(state)
}

/// Saves the current settings of the pillars a scene overrides into it.
#[tauri::command]
pub fn scenes_capture(
    app: AppHandle,
    shell: State<'_, ScenesState>,
    id: serra_scenes::SceneId,
) -> CmdResult<serra_scenes::SceneState> {
    let state = lock_scenes(&shell)?
        .capture(id, &mut AppPillars(&app))
        .map_err(err)?;
    emit_event(&app, "scene-changed", &state);
    Ok(state)
}

/// The live pillars a scene applies through. Each call locks only the one pillar it touches, and
/// never the scenes state, so it is safe to use while the scenes state is locked.
pub struct AppPillars<'a>(pub &'a AppHandle);

impl serra_scenes::ScenePillars for AppPillars<'_> {
    fn capture(&mut self, pillar: serra_scenes::Pillar) -> anyhow::Result<serde_json::Value> {
        use serra_scenes::Pillar;
        let app = self.0;
        let poisoned = || anyhow::anyhow!("{pillar:?} state is poisoned");
        Ok(match pillar {
            Pillar::Sound => serde_json::to_value(
                app.state::<Shell>()
                    .lock()
                    .map_err(|_| poisoned())?
                    .scene_snapshot(),
            )?,
            Pillar::Clips => serde_json::to_value(
                app.state::<CaptureState>()
                    .lock()
                    .map_err(|_| poisoned())?
                    .scene_snapshot(),
            )?,
            Pillar::Devices => serde_json::to_value(
                app.state::<DevicesState>()
                    .lock()
                    .map_err(|_| poisoned())?
                    .scene_snapshot()?,
            )?,
        })
    }

    fn restore(
        &mut self,
        pillar: serra_scenes::Pillar,
        snapshot: &serde_json::Value,
    ) -> anyhow::Result<()> {
        use serra_scenes::Pillar;
        let app = self.0;
        let poisoned = || anyhow::anyhow!("{pillar:?} state is poisoned");
        match pillar {
            Pillar::Sound => {
                let scene: crate::state::SoundScene = serde_json::from_value(snapshot.clone())?;
                let mixer = app
                    .state::<Shell>()
                    .lock()
                    .map_err(|_| poisoned())?
                    .restore_scene(&scene)?;
                emit_mixer_changed(app, &mixer);
            }
            Pillar::Clips => {
                let scene: crate::capture_state::ClipsScene =
                    serde_json::from_value(snapshot.clone())?;
                let buffer = app
                    .state::<CaptureState>()
                    .lock()
                    .map_err(|_| poisoned())?
                    .restore_scene(&scene)?;
                emit_event(app, "buffer-changed", &buffer);
            }
            Pillar::Devices => {
                let scene: crate::devices_state::DevicesScene =
                    serde_json::from_value(snapshot.clone())?;
                let devices = app
                    .state::<DevicesState>()
                    .lock()
                    .map_err(|_| poisoned())?
                    .restore_scene(&scene)?;
                emit_event(app, "devices-changed", &devices);
            }
        }
        Ok(())
    }

    fn apply_game_preset(&mut self, preset_id: &str) -> anyhow::Result<()> {
        let app = self.0;
        let preset = app
            .state::<DetectState>()
            .lock()
            .map_err(|_| anyhow::anyhow!("detect state is poisoned"))?
            .game_preset(preset_id)?
            .ok_or_else(|| anyhow::anyhow!("unknown game preset {preset_id}"))?;
        let mixer = app
            .state::<Shell>()
            .lock()
            .map_err(|_| anyhow::anyhow!("audio state is poisoned"))?
            .apply_game_preset(preset)?;
        emit_mixer_changed(app, &mixer);
        Ok(())
    }
}

#[tauri::command]
pub fn scenes_update(
    app: AppHandle,
    shell: State<'_, ScenesState>,
    id: serra_scenes::SceneId,
    patch: serra_scenes::ScenePatch,
) -> CmdResult<serra_scenes::SceneState> {
    let state = lock_scenes(&shell)?.update(id, patch).map_err(err)?;
    emit_event(&app, "scene-changed", &state);
    Ok(state)
}

#[tauri::command]
pub fn scenes_create(
    app: AppHandle,
    shell: State<'_, ScenesState>,
    name: String,
) -> CmdResult<serra_scenes::SceneState> {
    let state = lock_scenes(&shell)?.create(name).map_err(err)?;
    emit_event(&app, "scene-changed", &state);
    Ok(state)
}

#[tauri::command]
pub fn scenes_delete(
    app: AppHandle,
    shell: State<'_, ScenesState>,
    id: serra_scenes::SceneId,
) -> CmdResult<serra_scenes::SceneState> {
    let state = lock_scenes(&shell)?.delete(id).map_err(err)?;
    emit_event(&app, "scene-changed", &state);
    Ok(state)
}

// ───────────────────────────── audio engine setup ─────────────────────────────

fn engine_exe(app: &AppHandle) -> CmdResult<std::path::PathBuf> {
    app.path()
        .resource_dir()
        .map(|dir| crate::engine_setup::setup_exe(&dir))
        .map_err(|error| error.to_string())
}

/// Which output devices have Serra's audio engine.
#[tauri::command]
pub async fn engine_status(app: AppHandle) -> CmdResult<crate::engine_setup::EngineStatus> {
    let exe = engine_exe(&app)?;
    tauri::async_runtime::spawn_blocking(move || crate::engine_setup::status(&exe))
        .await
        .map_err(|error| error.to_string())?
        .map_err(err)
}

/// Turns the engine on for every output device that lacks it, through a Windows admin prompt.
#[tauri::command]
pub async fn engine_enable(app: AppHandle) -> CmdResult<crate::engine_setup::EngineStatus> {
    let exe = engine_exe(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::engine_setup::enable(&exe)?;
        crate::engine_setup::status(&exe)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(err)
}

// ───────────────────────────── updates ─────────────────────────────

/// Release builds embed the updater's public key (see .github/workflows/release.yml). Dev builds
/// don't, so they never offer an update they couldn't verify.
const UPDATER_PUBKEY: Option<&str> = option_env!("SERRA_UPDATER_PUBKEY");

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

async fn find_update(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    use tauri_plugin_updater::UpdaterExt;
    let Some(pubkey) = UPDATER_PUBKEY.filter(|key| !key.is_empty()) else {
        return Err("updates aren't set up in this build".into());
    };
    app.updater_builder()
        .pubkey(pubkey)
        .build()
        .map_err(|error| error.to_string())?
        .check()
        .await
        .map_err(|error| error.to_string())
}

/// Looks for a newer signed release on GitHub.
#[tauri::command]
pub async fn updates_check(app: AppHandle) -> CmdResult<Option<UpdateInfo>> {
    Ok(find_update(&app).await?.map(|update| UpdateInfo {
        version: update.version.clone(),
        notes: update.body.clone(),
    }))
}

/// Downloads, verifies and installs the newer release, then restarts Serra.
#[tauri::command]
pub async fn updates_install(app: AppHandle) -> CmdResult<()> {
    let update = find_update(&app)
        .await?
        .ok_or_else(|| "Serra is up to date".to_owned())?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|error| error.to_string())?;
    app.restart()
}

// ───────────────────────────── settings ─────────────────────────────

#[tauri::command]
pub fn settings_get(shell: State<'_, SettingsState>) -> CmdResult<Settings> {
    Ok(lock_settings(&shell)?.get())
}

#[tauri::command]
pub fn settings_set(shell: State<'_, SettingsState>, patch: SettingsPatch) -> CmdResult<Settings> {
    lock_settings(&shell)?.set(patch).map_err(err)
}

#[tauri::command]
pub fn hotkeys_list(
    shell: State<'_, HotkeysState>,
) -> CmdResult<Vec<serra_hotkeys::HotkeyBinding>> {
    Ok(shell
        .lock()
        .map_err(|_| "hotkey state is poisoned".to_owned())?
        .bindings())
}

#[tauri::command]
pub fn hotkeys_set(
    shell: State<'_, HotkeysState>,
    id: String,
    combo: String,
) -> CmdResult<Vec<serra_hotkeys::HotkeyBinding>> {
    shell
        .lock()
        .map_err(|_| "hotkey state is poisoned".to_owned())?
        .set(&id, combo)
        .map_err(err)
}
