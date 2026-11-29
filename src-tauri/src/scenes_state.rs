//! Scene bookkeeping behind the scenes IPC commands.

use anyhow::Result;
use serra_scenes::{SceneEngine, SceneId, ScenePatch, SceneState};

#[derive(Debug, Default)]
pub struct ScenesShell {
    engine: SceneEngine,
}

impl ScenesShell {
    pub fn state(&self) -> SceneState {
        self.engine.state().clone()
    }

    pub fn toggle(&mut self, enabled: Option<bool>) -> SceneState {
        self.engine.toggle(enabled).clone()
    }

    pub fn set_active(&mut self, id: Option<SceneId>) -> Result<SceneState> {
        // TODO: apply the active scene's selected profiles across Sound/Clips/Devices once the
        // independently wired pillars have a coordinated, transactional apply layer.
        Ok(self.engine.set_active(id)?.clone())
    }

    pub fn update(&mut self, id: SceneId, patch: ScenePatch) -> Result<SceneState> {
        Ok(self.engine.update(&id, patch)?.clone())
    }

    pub fn create(&mut self, name: String) -> SceneState {
        self.engine.create(name).clone()
    }

    pub fn delete(&mut self, id: SceneId) -> Result<SceneState> {
        Ok(self.engine.delete(&id)?.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delegates_scene_bookkeeping_to_engine() {
        let mut shell = ScenesShell::default();
        let created = shell.create("Custom".to_owned());
        let id = created.scenes.last().unwrap().id.clone();
        assert_eq!(
            shell.set_active(Some(id.clone())).unwrap().active,
            Some(id.clone())
        );
        assert!(shell.toggle(Some(true)).enabled);
        let deleted = shell.delete(id).unwrap();
        assert!(deleted.active.is_none());
    }
}
