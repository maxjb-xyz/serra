//! Persistent shell settings. Hotkeys intentionally live in their own state.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub first_run_completed: bool,
    pub minimize_to_tray_in_game: bool,
    pub hold_notifications_in_game: bool,
    pub show_tray_pill: bool,
    pub auto_apply_game_presets: bool,
    pub motion: Motion,
    pub launch_on_startup: bool,
}

impl Settings {
    pub fn should_auto_apply_game_preset(&self, preset_available: bool) -> bool {
        self.auto_apply_game_presets && preset_available
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Motion {
    System,
    Reduced,
    Full,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            first_run_completed: false,
            minimize_to_tray_in_game: true,
            hold_notifications_in_game: true,
            show_tray_pill: true,
            auto_apply_game_presets: true,
            motion: Motion::System,
            launch_on_startup: false,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub first_run_completed: Option<bool>,
    pub minimize_to_tray_in_game: Option<bool>,
    pub hold_notifications_in_game: Option<bool>,
    pub show_tray_pill: Option<bool>,
    pub auto_apply_game_presets: Option<bool>,
    pub motion: Option<Motion>,
    pub launch_on_startup: Option<bool>,
}

#[derive(Debug)]
pub struct SettingsShell {
    path: PathBuf,
    settings: Settings,
}

impl SettingsShell {
    pub fn load(path: PathBuf) -> Result<Self> {
        let settings = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .with_context(|| format!("invalid settings file {}", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(error) => {
                return Err(error).with_context(|| format!("could not read {}", path.display()))
            }
        };
        Ok(Self { path, settings })
    }

    pub fn get(&self) -> Settings {
        self.settings.clone()
    }

    pub fn set(&mut self, patch: SettingsPatch) -> Result<Settings> {
        let mut next = self.settings.clone();
        if let Some(value) = patch.first_run_completed {
            next.first_run_completed = value;
        }
        if let Some(value) = patch.minimize_to_tray_in_game {
            next.minimize_to_tray_in_game = value;
        }
        if let Some(value) = patch.hold_notifications_in_game {
            next.hold_notifications_in_game = value;
        }
        if let Some(value) = patch.show_tray_pill {
            next.show_tray_pill = value;
        }
        if let Some(value) = patch.auto_apply_game_presets {
            next.auto_apply_game_presets = value;
        }
        if let Some(value) = patch.motion {
            next.motion = value;
        }
        if let Some(value) = patch.launch_on_startup {
            next.launch_on_startup = value;
        }
        save_atomic(&self.path, &next)?;
        self.settings = next;
        Ok(self.settings.clone())
    }
}

pub(crate) fn save_atomic(path: &Path, settings: &impl Serialize) -> Result<()> {
    let parent = path
        .parent()
        .context("settings path has no parent directory")?;
    fs::create_dir_all(parent).with_context(|| format!("could not create {}", parent.display()))?;
    let temporary = path.with_extension("json.tmp");
    let mut file = File::create(&temporary)
        .with_context(|| format!("could not create {}", temporary.display()))?;
    serde_json::to_writer_pretty(&mut file, settings)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    replace_file(&temporary, path)
        .with_context(|| format!("could not replace {}", path.display()))?;
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn replace_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::rename(source, destination)
}

#[cfg(windows)]
pub(crate) fn replace_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    unsafe {
        MoveFileExW(
            PCWSTR(source.as_ptr()),
            PCWSTR(destination.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_then_persists_patch() {
        let directory = std::env::temp_dir().join(format!("serra-settings-{}", std::process::id()));
        let path = directory.join("settings.json");
        let _ = fs::remove_dir_all(&directory);
        let mut shell = SettingsShell::load(path.clone()).unwrap();
        assert!(shell.get().minimize_to_tray_in_game);
        shell
            .set(SettingsPatch {
                motion: Some(Motion::Reduced),
                launch_on_startup: Some(true),
                ..SettingsPatch::default()
            })
            .unwrap();
        let loaded = SettingsShell::load(path).unwrap();
        assert_eq!(loaded.get().motion, Motion::Reduced);
        assert!(loaded.get().launch_on_startup);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn disabled_setting_prevents_game_preset_auto_apply() {
        assert!(!Settings {
            auto_apply_game_presets: false,
            ..Settings::default()
        }
        .should_auto_apply_game_preset(true));
    }
}
