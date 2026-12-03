//! Replay-buffer and clip-library state behind the capture IPC commands.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serra_capture::{
    BufferState, CaptureBackend, Clip, ClipId, ClipTrigger, Encoder, ExportFormat,
};
use std::path::{Path, PathBuf};

/// The UI's clip contract has one presentation-only thumbnail seed that capture does not model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDto {
    pub id: ClipId,
    pub title: String,
    pub game: Option<String>,
    pub scene: Option<String>,
    pub created_at: u64,
    pub duration_ms: u64,
    pub size_bytes: u64,
    pub path: PathBuf,
    pub trigger: ClipTrigger,
    pub thumb_seed: u32,
}

impl From<Clip> for ClipDto {
    fn from(clip: Clip) -> Self {
        let thumb_seed = clip.id.0.bytes().fold(2_166_136_261_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
        });
        Self {
            id: clip.id,
            title: clip.title,
            game: clip.game,
            scene: clip.scene,
            created_at: clip.created_at,
            duration_ms: clip.duration_ms,
            size_bytes: clip.size_bytes,
            path: clip.path,
            trigger: clip.trigger,
            thumb_seed,
        }
    }
}

/// `Partial<BufferState>` from TypeScript. `filledSecs` is read-only telemetry.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferPatch {
    pub armed: Option<bool>,
    pub length_secs: Option<u32>,
    pub encoder: Option<Encoder>,
    pub filled_secs: Option<u32>,
    pub hotkey: Option<String>,
    pub save_path: Option<PathBuf>,
}

/// The Clips settings a scene saves. The hotkey and save folder stay global.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipsScene {
    pub armed: bool,
    pub length_secs: u32,
    pub encoder: Encoder,
}

pub struct CaptureShell {
    backend: Box<dyn CaptureBackend + Send>,
    hotkey: String,
}

impl CaptureShell {
    pub fn new(backend: impl CaptureBackend + Send + 'static) -> Self {
        let hotkey = backend.buffer_state().hotkey;
        Self {
            backend: Box::new(backend),
            hotkey,
        }
    }

    pub fn list_clips(&self) -> Result<Vec<ClipDto>> {
        self.backend
            .list_clips(&self.backend.buffer_state().save_path)
            .map(|clips| clips.into_iter().map(ClipDto::from).collect())
    }

    pub fn save_clip(&mut self, trigger: ClipTrigger) -> Result<ClipDto> {
        self.backend.save_clip(trigger).map(ClipDto::from)
    }

    pub fn delete_clip(&mut self, id: ClipId) -> Result<Vec<ClipDto>> {
        self.backend.delete_clip(&id)?;
        self.list_clips()
    }

    pub fn rename_clip(&mut self, id: ClipId, title: String) -> Result<Vec<ClipDto>> {
        self.backend.rename_clip(&id, title)?;
        self.list_clips()
    }

    pub fn export_clip(&self, id: ClipId, format: ExportFormat) -> Result<PathBuf> {
        let destination = self.backend.buffer_state().save_path.join("exports");
        self.backend.export_clip(&id, format, &destination)
    }

    pub fn clip_path(&self, id: &ClipId) -> Result<PathBuf> {
        self.list_clips()?
            .into_iter()
            .find(|clip| &clip.id == id)
            .map(|clip| clip.path)
            .with_context(|| format!("unknown clip {}", id.0))
    }

    pub fn buffer_state(&self) -> BufferState {
        let mut state = self.backend.buffer_state();
        state.hotkey.clone_from(&self.hotkey);
        state
    }

    pub fn set_buffer(&mut self, patch: BufferPatch) -> Result<BufferState> {
        let current = self.buffer_state();
        if patch.filled_secs.is_some() {
            bail!("filledSecs is read-only");
        }
        if patch
            .save_path
            .as_ref()
            .is_some_and(|value| value != Path::new(&current.save_path))
        {
            bail!("changing the capture save path is not supported by serra-capture yet");
        }

        let length = patch.length_secs.unwrap_or(current.length_secs);
        let encoder = patch.encoder.unwrap_or(current.encoder);
        let armed = patch.armed.unwrap_or(current.armed);
        if let Some(hotkey) = patch.hotkey {
            self.hotkey = hotkey;
        }
        let configuration_changed = length != current.length_secs || encoder != current.encoder;
        if armed {
            if !current.armed || configuration_changed {
                self.backend.start_buffer(length, encoder)?;
            }
        } else if current.armed {
            self.backend.stop_buffer()?;
        } else if configuration_changed {
            // The backend has no configure-while-stopped method. Start/stop commits the requested
            // configuration without leaving capture armed.
            self.backend.start_buffer(length, encoder)?;
            self.backend.stop_buffer()?;
        }
        Ok(self.buffer_state())
    }

    pub fn scene_snapshot(&self) -> ClipsScene {
        let state = self.buffer_state();
        ClipsScene {
            armed: state.armed,
            length_secs: state.length_secs,
            encoder: state.encoder,
        }
    }

    pub fn restore_scene(&mut self, scene: &ClipsScene) -> Result<BufferState> {
        self.set_buffer(BufferPatch {
            armed: Some(scene.armed),
            length_secs: Some(scene.length_secs),
            encoder: Some(scene.encoder),
            ..BufferPatch::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serra_capture::MockCaptureBackend;

    #[test]
    fn configures_and_lists_saved_clips() {
        let mut shell = CaptureShell::new(MockCaptureBackend::default());
        let state = shell
            .set_buffer(BufferPatch {
                armed: Some(true),
                length_secs: Some(45),
                ..BufferPatch::default()
            })
            .unwrap();
        assert!(state.armed);
        assert_eq!(state.length_secs, 45);
        let clip = shell.save_clip(ClipTrigger::Manual).unwrap();
        assert_eq!(shell.list_clips().unwrap(), vec![clip]);
    }

    #[test]
    fn scene_snapshot_round_trips() {
        let mut shell = CaptureShell::new(MockCaptureBackend::default());
        let saved = ClipsScene {
            armed: true,
            length_secs: 90,
            encoder: shell.buffer_state().encoder,
        };
        shell.restore_scene(&saved).unwrap();
        assert_eq!(shell.scene_snapshot(), saved);
        let value = serde_json::to_value(&saved).unwrap();
        assert_eq!(serde_json::from_value::<ClipsScene>(value).unwrap(), saved);
    }
}
