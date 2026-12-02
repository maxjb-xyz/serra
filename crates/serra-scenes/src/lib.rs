//! Optional scene bundles for Serra.
//!
//! This crate stores which pillars a scene may override and an opaque snapshot of each pillar's
//! settings, but deliberately does not apply pillar settings itself: the shell owns the pillars and
//! applies a scene transactionally (see [`apply_scene`]). Pillars remain usable without
//! constructing a [`SceneEngine`], and an engine's default state is disabled and inactive.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Stable scene identifier used by the UI and persistence layer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SceneId(pub String);

impl SceneId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

/// A standalone Serra pillar that a scene can opt into overriding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Pillar {
    Sound,
    Clips,
    Devices,
}

/// A lean bundle of pillar selections and references to independently owned profiles.
///
/// Preset and game identifiers remain strings here because the wire contract defines both as
/// strings. This avoids coupling the optional scene layer to a pillar merely to share a wrapper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub id: SceneId,
    pub name: String,
    pub builtin: bool,
    pub overrides: Vec<Pillar>,
    pub game_preset_id: Option<String>,
    pub auto_games: Vec<String>,
    /// Each overridden pillar's saved settings, in a shape only the shell understands. A pillar
    /// without a snapshot is left as it is when the scene applies (Sound still gets its preset).
    #[serde(default)]
    pub snapshots: BTreeMap<Pillar, serde_json::Value>,
}

/// Complete scene-layer state. When disabled, no scene has authority over any pillar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneState {
    pub enabled: bool,
    pub active: Option<SceneId>,
    pub scenes: Vec<Scene>,
}

impl Default for SceneState {
    fn default() -> Self {
        Self {
            enabled: false,
            active: None,
            scenes: builtin_scenes(),
        }
    }
}

/// Mutable fields accepted by a partial scene update.
///
/// `game_preset_id` is nested so `None` means "not supplied" and `Some(None)` clears the pointer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenePatch {
    pub name: Option<String>,
    pub overrides: Option<Vec<Pillar>>,
    #[serde(default, deserialize_with = "deserialize_optional_field")]
    pub game_preset_id: Option<Option<String>>,
    pub auto_games: Option<Vec<String>>,
}

fn deserialize_optional_field<'de, D, T>(
    deserializer: D,
) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SceneError {
    #[error("unknown scene: {0}")]
    UnknownScene(String),
    #[error("built-in scene cannot be deleted: {0}")]
    BuiltinDeletion(String),
}

/// Pure state engine for creating, selecting, and resolving scene bundles.
#[derive(Debug, Clone, Default)]
pub struct SceneEngine {
    state: SceneState,
}

impl SceneEngine {
    pub fn new(state: SceneState) -> Self {
        Self { state }
    }

    pub fn state(&self) -> &SceneState {
        &self.state
    }

    pub fn toggle(&mut self, enabled: Option<bool>) -> &SceneState {
        self.state.enabled = enabled.unwrap_or(!self.state.enabled);
        &self.state
    }

    pub fn set_active(&mut self, id: Option<SceneId>) -> Result<&SceneState> {
        if let Some(candidate) = &id {
            self.find(candidate)?;
        }
        self.state.active = id;
        Ok(&self.state)
    }

    pub fn create(&mut self, name: String) -> &SceneState {
        let id = self.next_user_id();
        self.state.scenes.push(Scene {
            id,
            name,
            builtin: false,
            overrides: Vec::new(),
            game_preset_id: None,
            auto_games: Vec::new(),
            snapshots: BTreeMap::new(),
        });
        &self.state
    }

    pub fn scene(&self, id: &SceneId) -> Option<&Scene> {
        self.state.scenes.iter().find(|scene| scene.id == *id)
    }

    /// Saves a pillar's current settings into a scene.
    pub fn store_snapshot(
        &mut self,
        id: &SceneId,
        pillar: Pillar,
        snapshot: serde_json::Value,
    ) -> Result<&SceneState> {
        let scene = self
            .state
            .scenes
            .iter_mut()
            .find(|scene| scene.id == *id)
            .ok_or_else(|| SceneError::UnknownScene(id.0.clone()))?;
        scene.snapshots.insert(pillar, snapshot);
        Ok(&self.state)
    }

    pub fn update(&mut self, id: &SceneId, patch: ScenePatch) -> Result<&SceneState> {
        let scene = self
            .state
            .scenes
            .iter_mut()
            .find(|scene| scene.id == *id)
            .ok_or_else(|| SceneError::UnknownScene(id.0.clone()))?;
        if let Some(name) = patch.name {
            scene.name = name;
        }
        if let Some(overrides) = patch.overrides {
            scene.overrides = overrides;
        }
        if let Some(game_preset_id) = patch.game_preset_id {
            scene.game_preset_id = game_preset_id;
        }
        if let Some(auto_games) = patch.auto_games {
            scene.auto_games = auto_games;
        }
        Ok(&self.state)
    }

    pub fn delete(&mut self, id: &SceneId) -> Result<&SceneState> {
        let index = self
            .state
            .scenes
            .iter()
            .position(|scene| scene.id == *id)
            .ok_or_else(|| SceneError::UnknownScene(id.0.clone()))?;
        if self.state.scenes[index].builtin {
            return Err(SceneError::BuiltinDeletion(id.0.clone()).into());
        }
        self.state.scenes.remove(index);
        if self.state.active.as_ref() == Some(id) {
            self.state.active = None;
        }
        Ok(&self.state)
    }

    /// Finds the first scene explicitly bound to a detected game.
    ///
    /// This lookup is independent of `enabled`: detection/inheritance policy belongs to the
    /// caller, which can decide whether to apply the match, use a default, or prompt the user.
    pub fn resolve_for_game(&self, game_id: &str) -> Option<&Scene> {
        self.state
            .scenes
            .iter()
            .find(|scene| scene.auto_games.iter().any(|id| id == game_id))
    }

    fn find(&self, id: &SceneId) -> Result<&Scene> {
        self.state
            .scenes
            .iter()
            .find(|scene| scene.id == *id)
            .ok_or_else(|| SceneError::UnknownScene(id.0.clone()).into())
    }

    fn next_user_id(&self) -> SceneId {
        let mut suffix = 1;
        loop {
            let candidate = SceneId::new(format!("scene-{suffix}"));
            if self.state.scenes.iter().all(|scene| scene.id != candidate) {
                return candidate;
            }
            suffix += 1;
        }
    }
}

/// Starter scenes. They have no automatic game bindings, so users explicitly choose automation.
pub fn builtin_scenes() -> Vec<Scene> {
    vec![
        builtin("playing", "Playing", vec![Pillar::Sound, Pillar::Clips]),
        builtin("in-queue", "In Queue", vec![Pillar::Sound]),
        builtin(
            "stream-record",
            "Stream/Record",
            vec![Pillar::Sound, Pillar::Clips],
        ),
        builtin("desktop", "Desktop", Vec::new()),
    ]
}

fn builtin(id: &str, name: &str, overrides: Vec<Pillar>) -> Scene {
    Scene {
        id: SceneId::new(id),
        name: name.to_owned(),
        builtin: true,
        overrides,
        game_preset_id: None,
        auto_games: Vec::new(),
        snapshots: BTreeMap::new(),
    }
}

/// The pillars a scene is applied through. Implemented by the shell over its live pillar state.
pub trait ScenePillars {
    /// Reads a pillar's current settings.
    fn capture(&mut self, pillar: Pillar) -> Result<serde_json::Value>;
    /// Puts a pillar back to previously captured settings.
    fn restore(&mut self, pillar: Pillar, snapshot: &serde_json::Value) -> Result<()>;
    /// Applies a game preset to the Sound pillar.
    fn apply_game_preset(&mut self, preset_id: &str) -> Result<()>;
}

/// Applies every pillar a scene overrides, all or nothing: if any step fails, the pillars already
/// changed are put back to how they were before the scene started applying, in reverse order.
pub fn apply_scene(scene: &Scene, pillars: &mut impl ScenePillars) -> Result<()> {
    let mut before = Vec::new();
    for &pillar in &scene.overrides {
        let touches = scene.snapshots.contains_key(&pillar)
            || (pillar == Pillar::Sound && scene.game_preset_id.is_some());
        if !touches || before.iter().any(|(done, _)| *done == pillar) {
            continue;
        }
        let previous = pillars.capture(pillar)?;
        before.push((pillar, previous));
        let result = apply_pillar(scene, pillar, pillars);
        if let Err(error) = result {
            let mut failures = Vec::new();
            for (done, snapshot) in before.iter().rev() {
                if let Err(rollback) = pillars.restore(*done, snapshot) {
                    failures.push(format!("{done:?}: {rollback:#}"));
                }
            }
            return Err(if failures.is_empty() {
                error.context(format!(
                    "scene \"{}\" could not apply {pillar:?}; nothing was changed",
                    scene.name
                ))
            } else {
                error.context(format!(
                    "scene \"{}\" could not apply {pillar:?}, and rolling back failed for {}",
                    scene.name,
                    failures.join("; ")
                ))
            });
        }
    }
    Ok(())
}

fn apply_pillar(scene: &Scene, pillar: Pillar, pillars: &mut impl ScenePillars) -> Result<()> {
    if let Some(snapshot) = scene.snapshots.get(&pillar) {
        pillars.restore(pillar, snapshot)?;
    }
    if pillar == Pillar::Sound {
        if let Some(preset) = &scene.game_preset_id {
            pillars.apply_game_preset(preset)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn domain_types_round_trip_with_camel_case_fields() {
        let scene = Scene {
            id: SceneId::new("ranked"),
            name: "Ranked".to_owned(),
            builtin: false,
            overrides: vec![Pillar::Sound, Pillar::Devices],
            game_preset_id: Some("valorant-competitive".to_owned()),
            auto_games: vec!["valorant".to_owned()],
            snapshots: BTreeMap::from([(Pillar::Devices, json!({ "dpi": 1600 }))]),
        };
        let state = SceneState {
            enabled: true,
            active: Some(scene.id.clone()),
            scenes: vec![scene],
        };
        let value = serde_json::to_value(&state).unwrap();
        assert_eq!(value["active"], json!("ranked"));
        assert_eq!(value["scenes"][0]["gamePresetId"], "valorant-competitive");
        assert_eq!(value["scenes"][0]["autoGames"], json!(["valorant"]));
        assert_eq!(value["scenes"][0]["overrides"], json!(["Sound", "Devices"]));
        assert_eq!(value["scenes"][0]["snapshots"]["Devices"]["dpi"], 1600);
        assert_eq!(serde_json::from_value::<SceneState>(value).unwrap(), state);
    }

    #[test]
    fn toggle_supports_explicit_values_and_flip() {
        let mut engine = SceneEngine::default();
        assert!(engine.toggle(Some(true)).enabled);
        assert!(!engine.toggle(None).enabled);
        assert!(!engine.toggle(Some(false)).enabled);
    }

    #[test]
    fn set_active_selects_a_real_scene_and_clears_it() {
        let mut engine = SceneEngine::default();
        let id = SceneId::new("playing");
        assert_eq!(
            engine.set_active(Some(id.clone())).unwrap().active,
            Some(id)
        );
        assert_eq!(engine.set_active(None).unwrap().active, None);
        assert!(engine.set_active(Some(SceneId::new("missing"))).is_err());
    }

    #[test]
    fn create_makes_a_no_op_user_scene() {
        let mut engine = SceneEngine::default();
        engine.create("Custom".to_owned());
        let scene = engine.state().scenes.last().unwrap();
        assert_eq!(scene.name, "Custom");
        assert!(!scene.builtin);
        assert!(scene.overrides.is_empty());
        assert!(scene.game_preset_id.is_none());
        assert!(scene.auto_games.is_empty());
    }

    #[test]
    fn update_changes_only_supplied_fields_and_can_clear_preset() {
        let mut engine = SceneEngine::default();
        engine.create("Original".to_owned());
        let id = engine.state().scenes.last().unwrap().id.clone();
        engine
            .update(
                &id,
                ScenePatch {
                    overrides: Some(vec![Pillar::Clips]),
                    game_preset_id: Some(Some("preset-a".to_owned())),
                    ..ScenePatch::default()
                },
            )
            .unwrap();
        let scene = engine.find(&id).unwrap();
        assert_eq!(scene.name, "Original");
        assert_eq!(scene.overrides, vec![Pillar::Clips]);
        assert_eq!(scene.game_preset_id.as_deref(), Some("preset-a"));
        assert!(scene.auto_games.is_empty());
        engine
            .update(
                &id,
                ScenePatch {
                    game_preset_id: Some(None),
                    ..ScenePatch::default()
                },
            )
            .unwrap();
        assert!(engine.find(&id).unwrap().game_preset_id.is_none());
    }

    #[test]
    fn patch_wire_format_distinguishes_omitted_from_null_preset() {
        let omitted: ScenePatch = serde_json::from_value(json!({})).unwrap();
        let cleared: ScenePatch = serde_json::from_value(json!({ "gamePresetId": null })).unwrap();
        assert_eq!(omitted.game_preset_id, None);
        assert_eq!(cleared.game_preset_id, Some(None));
    }

    #[test]
    fn delete_rejects_builtins_and_removes_user_scenes() {
        let mut engine = SceneEngine::default();
        assert!(engine.delete(&SceneId::new("playing")).is_err());
        engine.create("Temporary".to_owned());
        let id = engine.state().scenes.last().unwrap().id.clone();
        engine.set_active(Some(id.clone())).unwrap();
        engine.delete(&id).unwrap();
        assert!(engine.find(&id).is_err());
        assert!(engine.state().active.is_none());
    }

    #[test]
    fn resolves_explicit_game_binding_only() {
        let mut engine = SceneEngine::default();
        engine.create("Valorant".to_owned());
        let id = engine.state().scenes.last().unwrap().id.clone();
        engine
            .update(
                &id,
                ScenePatch {
                    auto_games: Some(vec!["valorant".to_owned()]),
                    ..ScenePatch::default()
                },
            )
            .unwrap();
        assert_eq!(engine.resolve_for_game("valorant").unwrap().id, id);
        assert!(engine.resolve_for_game("unknown").is_none());
    }

    #[test]
    fn default_state_cannot_hijack_standalone_pillars() {
        let state = SceneState::default();
        assert!(!state.enabled);
        assert!(state.active.is_none());
        assert!(state.scenes.iter().all(|scene| scene.auto_games.is_empty()));
    }

    #[test]
    fn builtins_match_the_manual_switch_list() {
        let names: Vec<_> = builtin_scenes()
            .into_iter()
            .map(|scene| scene.name)
            .collect();
        assert_eq!(names, ["Playing", "In Queue", "Stream/Record", "Desktop"]);
    }

    /// Records every pillar write and can be told to fail one.
    #[derive(Default)]
    struct FakePillars {
        live: BTreeMap<Pillar, serde_json::Value>,
        preset: Option<String>,
        fail_restore: Option<Pillar>,
        fail_preset: bool,
    }

    impl ScenePillars for FakePillars {
        fn capture(&mut self, pillar: Pillar) -> Result<serde_json::Value> {
            Ok(self.live.get(&pillar).cloned().unwrap_or(json!(null)))
        }
        fn restore(&mut self, pillar: Pillar, snapshot: &serde_json::Value) -> Result<()> {
            if self.fail_restore == Some(pillar) && snapshot != &json!("before") {
                anyhow::bail!("device unplugged");
            }
            self.live.insert(pillar, snapshot.clone());
            Ok(())
        }
        fn apply_game_preset(&mut self, preset_id: &str) -> Result<()> {
            if self.fail_preset {
                anyhow::bail!("preset missing");
            }
            self.preset = Some(preset_id.to_owned());
            Ok(())
        }
    }

    fn scene_with(overrides: Vec<Pillar>) -> Scene {
        let mut scene = builtin("test", "Test", overrides);
        scene.snapshots = BTreeMap::from([
            (Pillar::Sound, json!("scene")),
            (Pillar::Clips, json!("scene")),
            (Pillar::Devices, json!("scene")),
        ]);
        scene
    }

    fn live_before() -> FakePillars {
        FakePillars {
            live: BTreeMap::from([
                (Pillar::Sound, json!("before")),
                (Pillar::Clips, json!("before")),
                (Pillar::Devices, json!("before")),
            ]),
            ..FakePillars::default()
        }
    }

    #[test]
    fn apply_touches_only_overridden_pillars() {
        let mut scene = scene_with(vec![Pillar::Sound, Pillar::Devices]);
        scene.game_preset_id = Some("valorant".into());
        let mut pillars = live_before();
        apply_scene(&scene, &mut pillars).unwrap();
        assert_eq!(pillars.live[&Pillar::Sound], json!("scene"));
        assert_eq!(pillars.live[&Pillar::Clips], json!("before"));
        assert_eq!(pillars.live[&Pillar::Devices], json!("scene"));
        assert_eq!(pillars.preset.as_deref(), Some("valorant"));
    }

    #[test]
    fn failure_rolls_back_pillars_already_applied() {
        let scene = scene_with(vec![Pillar::Sound, Pillar::Clips, Pillar::Devices]);
        let mut pillars = FakePillars {
            fail_restore: Some(Pillar::Devices),
            ..live_before()
        };
        let error = apply_scene(&scene, &mut pillars).unwrap_err();
        assert!(format!("{error:#}").contains("nothing was changed"));
        for pillar in [Pillar::Sound, Pillar::Clips, Pillar::Devices] {
            assert_eq!(pillars.live[&pillar], json!("before"), "{pillar:?}");
        }
    }

    #[test]
    fn preset_failure_rolls_back_sound() {
        let mut scene = scene_with(vec![Pillar::Sound]);
        scene.game_preset_id = Some("missing".into());
        let mut pillars = FakePillars {
            fail_preset: true,
            ..live_before()
        };
        assert!(apply_scene(&scene, &mut pillars).is_err());
        assert_eq!(pillars.live[&Pillar::Sound], json!("before"));
    }

    #[test]
    fn pillars_without_snapshot_are_left_alone() {
        let mut scene = builtin("bare", "Bare", vec![Pillar::Clips, Pillar::Devices]);
        scene.snapshots.clear();
        let mut pillars = live_before();
        apply_scene(&scene, &mut pillars).unwrap();
        assert_eq!(pillars.live[&Pillar::Clips], json!("before"));
    }
}
