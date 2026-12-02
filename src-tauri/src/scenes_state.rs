//! Scene bookkeeping and application behind the scenes IPC commands.
//!
//! Scenes persist to `scenes.json`. Activating a scene while scenes are on applies every pillar it
//! overrides through [`serra_scenes::apply_scene`], which rolls back on failure, so the active scene
//! only changes once its settings really took.

use crate::settings_state::save_atomic;
use anyhow::{Context, Result};
use serra_scenes::{apply_scene, SceneEngine, SceneId, ScenePatch, ScenePillars, SceneState};
use std::path::PathBuf;

/// The built-in scene used while no game is running.
const DESKTOP: &str = "desktop";

#[derive(Debug, Default)]
pub struct ScenesShell {
    engine: SceneEngine,
    /// Where scenes persist. `None` keeps them in memory (tests).
    path: Option<PathBuf>,
    /// Set while the active scene was chosen by game detection rather than by the user, so leaving
    /// the game may switch back to Desktop without overriding a manual choice.
    auto_selected: bool,
}

impl ScenesShell {
    pub fn load(path: PathBuf) -> Result<Self> {
        let state = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<SceneState>(&bytes)
                .with_context(|| format!("invalid scenes file {}", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => SceneState::default(),
            Err(error) => {
                return Err(error).with_context(|| format!("could not read {}", path.display()))
            }
        };
        Ok(Self {
            engine: SceneEngine::new(state),
            path: Some(path),
            auto_selected: false,
        })
    }

    pub fn state(&self) -> SceneState {
        self.engine.state().clone()
    }

    /// Turns scenes on or off. Turning them on applies the active scene.
    pub fn toggle(
        &mut self,
        enabled: Option<bool>,
        pillars: &mut impl ScenePillars,
    ) -> Result<SceneState> {
        let was = self.engine.state().enabled;
        let now = enabled.unwrap_or(!was);
        if now && !was {
            if let Some(id) = self.engine.state().active.clone() {
                self.apply(&id, pillars)?;
            }
        }
        self.engine.toggle(Some(now));
        self.saved()
    }

    /// Makes a scene active, applying it first when scenes are on. If applying fails, nothing
    /// changes and the previous scene stays active.
    pub fn set_active(
        &mut self,
        id: Option<SceneId>,
        pillars: &mut impl ScenePillars,
    ) -> Result<SceneState> {
        if let Some(id) = &id {
            if self.engine.state().enabled {
                self.apply(id, pillars)?;
            }
        }
        self.engine.set_active(id)?;
        self.auto_selected = false;
        self.saved()
    }

    /// Follows game detection: switches to the scene bound to `game_id`, or back to Desktop when
    /// the game that picked the current scene is gone. Returns the new state if anything changed.
    pub fn follow_game(
        &mut self,
        game_id: Option<&str>,
        pillars: &mut impl ScenePillars,
    ) -> Result<Option<SceneState>> {
        if !self.engine.state().enabled {
            return Ok(None);
        }
        let target = match game_id {
            Some(game) => self
                .engine
                .resolve_for_game(game)
                .map(|scene| scene.id.clone()),
            None if self.auto_selected => {
                Some(SceneId::new(DESKTOP)).filter(|desktop| self.engine.scene(desktop).is_some())
            }
            None => None,
        };
        let Some(target) = target else {
            return Ok(None);
        };
        if self.engine.state().active.as_ref() == Some(&target) {
            return Ok(None);
        }
        self.apply(&target, pillars)?;
        self.engine.set_active(Some(target))?;
        self.auto_selected = game_id.is_some();
        self.saved().map(Some)
    }

    /// Saves the current settings of every pillar the scene overrides into the scene.
    pub fn capture(&mut self, id: SceneId, pillars: &mut impl ScenePillars) -> Result<SceneState> {
        let scene = self
            .engine
            .scene(&id)
            .with_context(|| format!("unknown scene: {}", id.0))?
            .clone();
        for pillar in scene.overrides {
            let snapshot = pillars.capture(pillar)?;
            self.engine.store_snapshot(&id, pillar, snapshot)?;
        }
        self.saved()
    }

    pub fn update(&mut self, id: SceneId, patch: ScenePatch) -> Result<SceneState> {
        self.engine.update(&id, patch)?;
        self.saved()
    }

    pub fn create(&mut self, name: String) -> Result<SceneState> {
        self.engine.create(name);
        self.saved()
    }

    pub fn delete(&mut self, id: SceneId) -> Result<SceneState> {
        self.engine.delete(&id)?;
        self.saved()
    }

    fn apply(&self, id: &SceneId, pillars: &mut impl ScenePillars) -> Result<()> {
        let scene = self
            .engine
            .scene(id)
            .with_context(|| format!("unknown scene: {}", id.0))?;
        apply_scene(scene, pillars)
    }

    fn saved(&self) -> Result<SceneState> {
        if let Some(path) = &self.path {
            save_atomic(path, self.engine.state())?;
        }
        Ok(self.state())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use serra_scenes::Pillar;
    use std::collections::BTreeMap;

    /// Pillars that ignore scenes, for tests that only change bookkeeping.
    struct NoPillars;

    impl ScenePillars for NoPillars {
        fn capture(&mut self, _pillar: Pillar) -> Result<serde_json::Value> {
            Ok(serde_json::Value::Null)
        }
        fn restore(&mut self, _pillar: Pillar, _snapshot: &serde_json::Value) -> Result<()> {
            Ok(())
        }
        fn apply_game_preset(&mut self, _preset_id: &str) -> Result<()> {
            Ok(())
        }
    }

    /// Live pillar values as JSON, with an optional failure.
    #[derive(Default)]
    struct Live {
        values: BTreeMap<Pillar, serde_json::Value>,
        fail: bool,
    }

    impl ScenePillars for Live {
        fn capture(&mut self, pillar: Pillar) -> Result<serde_json::Value> {
            Ok(self.values.get(&pillar).cloned().unwrap_or(json!(null)))
        }
        fn restore(&mut self, pillar: Pillar, snapshot: &serde_json::Value) -> Result<()> {
            if self.fail && snapshot != &json!("start") {
                anyhow::bail!("backend refused");
            }
            self.values.insert(pillar, snapshot.clone());
            Ok(())
        }
        fn apply_game_preset(&mut self, _preset_id: &str) -> Result<()> {
            Ok(())
        }
    }

    fn sound_scene(shell: &mut ScenesShell, live: &mut Live, value: &str) -> SceneId {
        shell.create(value.to_owned()).unwrap();
        let id = shell.state().scenes.last().unwrap().id.clone();
        shell
            .update(
                id.clone(),
                ScenePatch {
                    overrides: Some(vec![Pillar::Sound]),
                    ..ScenePatch::default()
                },
            )
            .unwrap();
        live.values.insert(Pillar::Sound, json!(value));
        shell.capture(id.clone(), live).unwrap();
        id
    }

    #[test]
    fn delegates_scene_bookkeeping_to_engine() {
        let mut shell = ScenesShell::default();
        let created = shell.create("Custom".to_owned()).unwrap();
        let id = created.scenes.last().unwrap().id.clone();
        assert_eq!(
            shell
                .set_active(Some(id.clone()), &mut NoPillars)
                .unwrap()
                .active,
            Some(id.clone())
        );
        assert!(shell.toggle(Some(true), &mut NoPillars).unwrap().enabled);
        let deleted = shell.delete(id).unwrap();
        assert!(deleted.active.is_none());
    }

    #[test]
    fn activating_applies_captured_settings_only_when_enabled() {
        let mut shell = ScenesShell::default();
        let mut live = Live::default();
        let ranked = sound_scene(&mut shell, &mut live, "ranked");
        live.values.insert(Pillar::Sound, json!("start"));

        shell.set_active(Some(ranked.clone()), &mut live).unwrap();
        assert_eq!(live.values[&Pillar::Sound], json!("start"));

        shell.toggle(Some(true), &mut live).unwrap();
        assert_eq!(live.values[&Pillar::Sound], json!("ranked"));
    }

    #[test]
    fn failed_apply_keeps_previous_scene_and_settings() {
        let mut shell = ScenesShell::default();
        let mut live = Live::default();
        let ranked = sound_scene(&mut shell, &mut live, "ranked");
        live.values.insert(Pillar::Sound, json!("start"));
        shell.toggle(Some(true), &mut NoPillars).unwrap();
        live.fail = true;
        assert!(shell.set_active(Some(ranked), &mut live).is_err());
        assert_eq!(shell.state().active, None);
        assert_eq!(live.values[&Pillar::Sound], json!("start"));
    }

    #[test]
    fn game_detection_switches_scenes_and_returns_to_desktop() {
        let mut shell = ScenesShell::default();
        let mut live = Live::default();
        let ranked = sound_scene(&mut shell, &mut live, "ranked");
        shell
            .update(
                ranked.clone(),
                ScenePatch {
                    auto_games: Some(vec!["valorant".into()]),
                    ..ScenePatch::default()
                },
            )
            .unwrap();
        assert!(shell
            .follow_game(Some("valorant"), &mut live)
            .unwrap()
            .is_none());
        shell.toggle(Some(true), &mut live).unwrap();
        let state = shell
            .follow_game(Some("valorant"), &mut live)
            .unwrap()
            .unwrap();
        assert_eq!(state.active, Some(ranked.clone()));
        let state = shell.follow_game(None, &mut live).unwrap().unwrap();
        assert_eq!(state.active, Some(SceneId::new(DESKTOP)));

        // A scene the user picked by hand isn't replaced when no game is running.
        shell.set_active(Some(ranked.clone()), &mut live).unwrap();
        assert!(shell.follow_game(None, &mut live).unwrap().is_none());
        assert_eq!(shell.state().active, Some(ranked));
    }

    #[test]
    fn scenes_persist_across_loads() {
        let directory = std::env::temp_dir().join(format!("serra-scenes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let path = directory.join("scenes.json");
        let mut shell = ScenesShell::load(path.clone()).unwrap();
        let mut live = Live::default();
        let ranked = sound_scene(&mut shell, &mut live, "ranked");
        let loaded = ScenesShell::load(path).unwrap();
        let scene = loaded.engine.scene(&ranked).unwrap();
        assert_eq!(scene.snapshots[&Pillar::Sound], json!("ranked"));
        std::fs::remove_dir_all(directory).unwrap();
    }
}
