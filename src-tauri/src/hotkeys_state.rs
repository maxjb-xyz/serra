//! Persistent hotkey bindings and conflict-aware OS registration.

use anyhow::{Context, Result};
use serra_hotkeys::{GlobalHotkeyManager, HotkeyBinding, HotkeyRegistry};
use std::fs;
use std::path::PathBuf;

pub const SAVE_CLIP: &str = "save-clip";
pub const TOGGLE_MUTE: &str = "toggle-mute";
pub const SWITCH_SCENE: &str = "switch-scene";

pub struct HotkeysShell {
    path: PathBuf,
    registry: HotkeyRegistry,
    manager: GlobalHotkeyManager,
}

impl HotkeysShell {
    pub fn load(path: PathBuf, clip_combo: String, manager: GlobalHotkeyManager) -> Result<Self> {
        let saved: Vec<HotkeyBinding> = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .with_context(|| format!("invalid hotkeys file {}", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                return Err(error).with_context(|| format!("could not read {}", path.display()))
            }
        };
        let combo = |id: &str, fallback: &str| {
            saved
                .iter()
                .find(|binding| binding.id == id)
                .map(|binding| binding.combo.clone())
                .unwrap_or_else(|| fallback.to_owned())
        };
        let bindings = [
            binding(SAVE_CLIP, "Save replay clip", clip_combo),
            binding(
                TOGGLE_MUTE,
                "Toggle Game mute",
                combo(TOGGLE_MUTE, "Ctrl+Alt+M"),
            ),
            binding(
                SWITCH_SCENE,
                "Switch scene",
                combo(SWITCH_SCENE, "Ctrl+Alt+S"),
            ),
        ];
        let mut shell = Self {
            path,
            registry: HotkeyRegistry::default(),
            manager,
        };
        for item in bindings {
            shell.register(item)?;
        }
        Ok(shell)
    }

    pub fn bindings(&self) -> Vec<HotkeyBinding> {
        self.registry.bindings().to_vec()
    }

    pub fn set(&mut self, id: &str, combo: String) -> Result<Vec<HotkeyBinding>> {
        if id == SAVE_CLIP {
            anyhow::bail!("save-clip is owned by capture_set_buffer");
        }
        let current = self
            .registry
            .bindings()
            .iter()
            .find(|binding| binding.id == id)
            .context("unknown hotkey id")?;
        self.register(binding(id, &current.label, combo))?;
        self.save()?;
        Ok(self.bindings())
    }

    pub fn set_clip(&mut self, combo: String) -> Result<()> {
        self.register(binding(SAVE_CLIP, "Save replay clip", combo))
    }

    fn register(&mut self, item: HotkeyBinding) -> Result<()> {
        let mut candidate = self.registry.clone();
        candidate.register(item.clone())?;
        self.manager.register(&item).map_err(anyhow::Error::msg)?;
        self.registry = candidate;
        Ok(())
    }

    fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = self.path.with_extension("json.tmp");
        let persistent: Vec<_> = self
            .registry
            .bindings()
            .iter()
            .filter(|binding| binding.id != SAVE_CLIP)
            .collect();
        fs::write(&temporary, serde_json::to_vec_pretty(&persistent)?)?;
        crate::settings_state::replace_file(&temporary, &self.path)?;
        Ok(())
    }
}

fn binding(id: &str, label: &str, combo: String) -> HotkeyBinding {
    HotkeyBinding {
        id: id.to_owned(),
        label: label.to_owned(),
        combo,
    }
}
