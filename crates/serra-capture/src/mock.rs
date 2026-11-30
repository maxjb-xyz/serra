use super::*;

#[derive(Debug, Clone)]
pub struct MockCaptureBackend {
    state: BufferState,
    clips: Vec<Clip>,
    next_id: u64,
}

impl Default for MockCaptureBackend {
    fn default() -> Self {
        Self {
            state: BufferState {
                armed: false,
                length_secs: 30,
                encoder: Encoder::Software,
                filled_secs: 0,
                hotkey: "Ctrl+Shift+F10".to_owned(),
                save_path: PathBuf::from("mock-clips"),
            },
            clips: Vec::new(),
            next_id: 1,
        }
    }
}

impl MockCaptureBackend {
    /// Simulates captured time for deterministic consumers and tests.
    pub fn advance_buffer(&mut self, elapsed_secs: u32) {
        if self.state.armed {
            self.state.filled_secs = self
                .state
                .filled_secs
                .saturating_add(elapsed_secs)
                .min(self.state.length_secs);
        }
    }
    pub fn set_clip_context(&mut self, id: &ClipId, game: Option<String>, scene: Option<String>) {
        if let Some(clip) = self.clips.iter_mut().find(|clip| &clip.id == id) {
            clip.game = game;
            clip.scene = scene;
        }
    }
    fn clip(&self, id: &ClipId) -> Result<&Clip> {
        self.clips
            .iter()
            .find(|clip| &clip.id == id)
            .ok_or_else(|| CaptureError::UnknownClip(id.0.clone()).into())
    }
}

impl CaptureBackend for MockCaptureBackend {
    fn start_buffer(&mut self, length_secs: u32, encoder: Encoder) -> Result<()> {
        if length_secs == 0 {
            return Err(CaptureError::InvalidBufferLength.into());
        }
        self.state.armed = true;
        self.state.length_secs = length_secs;
        self.state.encoder = encoder;
        self.state.filled_secs = 0;
        Ok(())
    }
    fn stop_buffer(&mut self) -> Result<()> {
        self.state.armed = false;
        self.state.filled_secs = 0;
        Ok(())
    }
    fn save_clip(&mut self, trigger: ClipTrigger) -> Result<Clip> {
        if !self.state.armed {
            return Err(CaptureError::BufferNotArmed.into());
        }
        let id = ClipId::new(format!("mock-{:04}", self.next_id));
        let sequence = self.next_id;
        self.next_id += 1;
        let clip = Clip {
            id: id.clone(),
            title: format!("Clip {sequence}"),
            game: None,
            scene: None,
            created_at: 1_700_000_000_000 + sequence,
            duration_ms: u64::from(self.state.filled_secs) * 1_000,
            size_bytes: u64::from(self.state.filled_secs) * 1024,
            path: self.state.save_path.join(format!("{}.mp4", id.0)),
            trigger,
        };
        self.clips.push(clip.clone());
        Ok(clip)
    }
    fn buffer_state(&self) -> BufferState {
        self.state.clone()
    }
    fn list_clips(&self, _library_dir: &Path) -> Result<Vec<Clip>> {
        let mut clips = self.clips.clone();
        clips.sort_by_key(|clip| std::cmp::Reverse(clip.created_at));
        Ok(clips)
    }
    fn delete_clip(&mut self, id: &ClipId) -> Result<()> {
        let before = self.clips.len();
        self.clips.retain(|clip| &clip.id != id);
        if self.clips.len() == before {
            Err(CaptureError::UnknownClip(id.0.clone()).into())
        } else {
            Ok(())
        }
    }
    fn rename_clip(&mut self, id: &ClipId, title: String) -> Result<()> {
        self.clips
            .iter_mut()
            .find(|clip| &clip.id == id)
            .ok_or_else(|| CaptureError::UnknownClip(id.0.clone()))?
            .title = title;
        Ok(())
    }
    fn export_clip(&self, id: &ClipId, format: ExportFormat, dest: &Path) -> Result<PathBuf> {
        Ok(export_path(self.clip(id)?, format, dest))
    }
}
