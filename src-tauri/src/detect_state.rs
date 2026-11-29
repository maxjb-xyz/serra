//! Game-detection state and the UI-facing preset/catalog projection.

use crate::dto::{preset_to_graphic, GamePreset, PresetSource, SpatialMode};
use anyhow::{Context, Result};
use serde::Serialize;
use serra_detect::{DetectionEvent, GameCatalog, GameDetector, GameId};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

trait DetectDriver: Send {
    fn current_foreground_game(&self) -> Result<Option<GameId>>;
    fn subscribe(&self, callback: Box<dyn Fn(DetectionEvent) + Send + 'static>) -> Result<()>;
}

// `GameDetector::subscribe` is generic, so the crate trait is not object-safe. This small seam is
// the same adapter pattern DevicesShell uses around DeviceBackend.
impl<T: GameDetector + Send> DetectDriver for T {
    fn current_foreground_game(&self) -> Result<Option<GameId>> {
        GameDetector::current_foreground_game(self)
    }

    fn subscribe(&self, callback: Box<dyn Fn(DetectionEvent) + Send + 'static>) -> Result<()> {
        GameDetector::subscribe(self, callback)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum MatchKind {
    Exe,
    SteamAppId,
    WindowTitle,
}

/// The existing TypeScript `DetectedGame` shape is also used for `detect_catalog`. For catalog
/// rows, `matchedBy` therefore means the preferred catalog identifier, not an observed process
/// match; active-game rows use the same stable projection after the detector resolves a game id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedGameDto {
    pub id: String,
    pub name: String,
    pub exe: String,
    pub steam_app_id: Option<u32>,
    pub matched_by: MatchKind,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveGamePreset {
    pub game: DetectedGameDto,
    pub preset: Option<GamePreset>,
    pub auto_applied: bool,
}

pub struct DetectShell {
    driver: Box<dyn DetectDriver>,
    catalog: GameCatalog,
    presets_dir: PathBuf,
    active: Option<ActiveGamePreset>,
    dismissed: HashSet<GameId>,
}

impl DetectShell {
    pub fn new(
        detector: impl GameDetector + Send + 'static,
        catalog: GameCatalog,
        presets_dir: PathBuf,
    ) -> Self {
        Self {
            driver: Box::new(detector),
            catalog,
            presets_dir,
            active: None,
            dismissed: HashSet::new(),
        }
    }

    pub fn subscribe(&self, callback: impl Fn(DetectionEvent) + Send + 'static) -> Result<()> {
        self.driver.subscribe(Box::new(callback))
    }

    pub fn catalog(&self) -> Vec<DetectedGameDto> {
        self.catalog.iter().map(catalog_dto).collect()
    }

    pub fn active_game(&mut self) -> Result<Option<ActiveGamePreset>> {
        let game_id = self.driver.current_foreground_game()?;
        match game_id {
            Some(game_id) => self.resolve_active(&game_id),
            None => {
                self.active = None;
                Ok(None)
            }
        }
    }

    pub fn dismiss(&mut self) -> Result<Option<ActiveGamePreset>> {
        let Some(mut active) = self.active_game()? else {
            return Ok(None);
        };
        self.dismissed.insert(GameId::new(active.game.id.clone()));
        active.preset = None;
        active.auto_applied = false;
        self.active = Some(active.clone());
        Ok(Some(active))
    }

    /// Updates detection state and returns the preset that should be auto-applied, if any.
    pub fn handle_event(
        &mut self,
        event: DetectionEvent,
    ) -> Result<(Option<ActiveGamePreset>, Option<GamePreset>)> {
        let game_id = match event {
            DetectionEvent::GameLaunched(game) => game.game_id,
            DetectionEvent::ForegroundChanged(game_id) => game_id,
            DetectionEvent::GameExited(game_id) => {
                self.dismissed.remove(&game_id);
                if self
                    .active
                    .as_ref()
                    .is_some_and(|active| active.game.id == game_id.0)
                {
                    self.active = None;
                }
                return Ok((self.active.clone(), None));
            }
        };
        let active = self.resolve_active(&game_id)?;
        let preset = active
            .as_ref()
            .filter(|active| !active.auto_applied && !self.dismissed.contains(&game_id))
            .and_then(|active| active.preset.clone());
        Ok((active, preset))
    }

    pub fn mark_auto_applied(&mut self, game_id: &str) -> Option<ActiveGamePreset> {
        if let Some(active) = &mut self.active {
            if active.game.id == game_id && active.preset.is_some() {
                active.auto_applied = true;
            }
        }
        self.active.clone()
    }

    fn resolve_active(&mut self, game_id: &GameId) -> Result<Option<ActiveGamePreset>> {
        let Some(entry) = self.catalog.iter().find(|entry| entry.game_id == *game_id) else {
            self.active = None;
            return Ok(None);
        };
        let dismissed = self.dismissed.contains(game_id);
        let preset = if dismissed {
            None
        } else {
            load_preset(game_id, &self.presets_dir)?
        };
        let auto_applied = self
            .active
            .as_ref()
            .is_some_and(|active| active.game.id == game_id.0 && active.auto_applied)
            && preset.is_some();
        let active = ActiveGamePreset {
            game: catalog_dto(entry),
            preset,
            auto_applied,
        };
        self.active = Some(active.clone());
        Ok(Some(active))
    }
}

fn catalog_dto(entry: &serra_detect::GameCatalogEntry) -> DetectedGameDto {
    DetectedGameDto {
        id: entry.game_id.0.clone(),
        name: entry.display_name.clone(),
        exe: entry.exe_names.first().cloned().unwrap_or_default(),
        steam_app_id: entry.steam_app_id.map(|id| id.0),
        matched_by: if entry.steam_app_id.is_some() {
            MatchKind::SteamAppId
        } else {
            MatchKind::Exe
        },
    }
}

fn load_preset(game_id: &GameId, presets_dir: &Path) -> Result<Option<GamePreset>> {
    let Some(path) = serra_detect::preset_path_for_game(game_id, presets_dir) else {
        return Ok(None);
    };
    let bytes = std::fs::read(&path)
        .with_context(|| format!("failed to read game preset {}", path.display()))?;
    let preset: serra_audio::PerGamePreset = serde_json::from_slice(&bytes)
        .with_context(|| format!("failed to parse game preset {}", path.display()))?;
    let game_eq = preset.channel_eq.get(&serra_audio::Channel::Game);
    let name = game_eq
        .map(|eq| eq.name.clone())
        .unwrap_or_else(|| format!("{} preset", game_id.0));
    Ok(Some(GamePreset {
        id: format!("{}-factory", game_id.0),
        game_id: preset.game_id,
        name,
        description: "Factory per-game audio preset".to_owned(),
        source: PresetSource::Factory,
        levels: BTreeMap::new(),
        game_eq: game_eq
            .map(preset_to_graphic)
            .unwrap_or_else(|| vec![0.0; 10]),
        spatial: if preset.spatial_enabled {
            SpatialMode::OpenHrtf
        } else {
            SpatialMode::Off
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serra_detect::DetectedGame;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

    fn fixture() -> (DetectShell, serra_detect::MockProcessWatcher, PathBuf) {
        let watcher = serra_detect::MockProcessWatcher::new(vec![DetectedGame {
            game_id: GameId::new("cs2"),
            pid: 7,
            window_title: None,
        }]);
        watcher.set_foreground_pid(Some(7));
        let dir = std::env::temp_dir().join(format!(
            "serra-detect-shell-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("cs2.json"),
            r#"{"game_id":"cs2","channel_eq":{"game":{"name":"Footsteps","bands":[{"freq_hz":2000.0,"gain_db":3.0,"q":1.0}]}},"spatial_enabled":false}"#,
        )
        .unwrap();
        (
            DetectShell::new(
                watcher.clone(),
                serra_detect::starter_catalog(),
                dir.clone(),
            ),
            watcher,
            dir,
        )
    }

    #[test]
    fn resolves_catalog_game_and_factory_preset() {
        let (mut shell, _, dir) = fixture();
        let active = shell.active_game().unwrap().unwrap();
        assert_eq!(active.game.id, "cs2");
        assert_eq!(active.preset.unwrap().id, "cs2-factory");
        assert!(!active.auto_applied);
        let (_, preset) = shell
            .handle_event(DetectionEvent::ForegroundChanged(GameId::new("cs2")))
            .unwrap();
        assert!(preset.is_some());
        assert!(shell.mark_auto_applied("cs2").unwrap().auto_applied);
        let (_, duplicate) = shell
            .handle_event(DetectionEvent::ForegroundChanged(GameId::new("cs2")))
            .unwrap();
        assert!(duplicate.is_none(), "an applied preset is not pushed twice");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dismiss_keeps_game_and_suppresses_reapply_until_exit() {
        let (mut shell, _, dir) = fixture();
        shell.active_game().unwrap();
        let dismissed = shell.dismiss().unwrap().unwrap();
        assert_eq!(dismissed.game.id, "cs2");
        assert!(dismissed.preset.is_none());
        let (_, preset) = shell
            .handle_event(DetectionEvent::ForegroundChanged(GameId::new("cs2")))
            .unwrap();
        assert!(preset.is_none());
        shell
            .handle_event(DetectionEvent::GameExited(GameId::new("cs2")))
            .unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
