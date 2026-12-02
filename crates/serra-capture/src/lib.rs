//! Capture, replay-buffer, and clip-library primitives for Serra.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

const SIDECAR_SUFFIX: &str = ".serra.json";
pub mod media;
#[cfg(windows)]
mod windows_encode;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("replay buffer length must be greater than zero")]
    InvalidBufferLength,
    #[error("replay buffer is not armed")]
    BufferNotArmed,
    #[error("unknown clip {0}")]
    UnknownClip(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClipId(pub String);

impl ClipId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoder {
    Nvenc,
    Amf,
    Qsv,
    Software,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    Mp4,
    Webm,
}

impl ExportFormat {
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Webm => "webm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipTrigger {
    Hotkey,
    AudioPeak,
    SceneChange,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: ClipId,
    pub title: String,
    pub game: Option<String>,
    pub scene: Option<String>,
    pub created_at: u64,
    pub duration_ms: u64,
    pub size_bytes: u64,
    pub path: PathBuf,
    pub trigger: ClipTrigger,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferState {
    pub armed: bool,
    pub length_secs: u32,
    pub encoder: Encoder,
    pub filled_secs: u32,
    pub hotkey: String,
    pub save_path: PathBuf,
}

#[cfg(windows)]
pub struct CaptureSource(pub windows::Graphics::Capture::GraphicsCaptureItem);

pub trait CaptureBackend {
    #[cfg(windows)]
    fn capture_source_configured(&self) -> bool {
        true
    }
    #[cfg(windows)]
    fn set_capture_source(&mut self, _source: CaptureSource) -> Result<()> {
        Err(anyhow::anyhow!(
            "this capture backend does not accept a WGC source"
        ))
    }
    fn start_buffer(&mut self, length_secs: u32, encoder: Encoder) -> Result<()>;
    fn stop_buffer(&mut self) -> Result<()>;
    fn save_clip(&mut self, trigger: ClipTrigger) -> Result<Clip>;
    fn buffer_state(&self) -> BufferState;
    fn list_clips(&self, library_dir: &Path) -> Result<Vec<Clip>>;
    fn delete_clip(&mut self, id: &ClipId) -> Result<()>;
    fn rename_clip(&mut self, id: &ClipId, title: String) -> Result<()>;
    fn export_clip(&self, id: &ClipId, format: ExportFormat, dest: &Path) -> Result<PathBuf>;
}

#[derive(Debug)]
pub struct ReplayBuffer<B> {
    backend: B,
}

impl<B: CaptureBackend> ReplayBuffer<B> {
    pub fn new(backend: B) -> Self {
        Self { backend }
    }
    pub fn backend(&self) -> &B {
        &self.backend
    }
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }
    pub fn start(&mut self, length_secs: u32, encoder: Encoder) -> Result<()> {
        if length_secs == 0 {
            return Err(CaptureError::InvalidBufferLength.into());
        }
        self.backend.start_buffer(length_secs, encoder)
    }
    pub fn stop(&mut self) -> Result<()> {
        self.backend.stop_buffer()
    }
    pub fn save(&mut self, trigger: ClipTrigger) -> Result<Clip> {
        self.backend.save_clip(trigger)
    }
    pub fn state(&self) -> BufferState {
        self.backend.buffer_state()
    }
}

pub fn sidecar_path(video_path: &Path) -> PathBuf {
    let mut value = video_path.as_os_str().to_owned();
    value.push(SIDECAR_SUFFIX);
    PathBuf::from(value)
}

pub fn write_clip_metadata(clip: &Clip) -> Result<PathBuf> {
    let path = sidecar_path(&clip.path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create clip directory {}", parent.display()))?;
    }
    fs::write(
        &path,
        serde_json::to_vec_pretty(clip).context("failed to serialize clip metadata")?,
    )
    .with_context(|| format!("failed to write clip metadata {}", path.display()))?;
    Ok(path)
}

pub fn read_clip_metadata(path: &Path) -> Result<Clip> {
    let bytes = fs::read(path)
        .with_context(|| format!("failed to read clip metadata {}", path.display()))?;
    serde_json::from_slice(&bytes)
        .with_context(|| format!("failed to parse clip metadata {}", path.display()))
}

pub fn scan_library(library_dir: &Path) -> Result<Vec<Clip>> {
    if !library_dir.exists() {
        return Ok(Vec::new());
    }
    let mut clips = Vec::new();
    for entry in fs::read_dir(library_dir)
        .with_context(|| format!("failed to scan clip library {}", library_dir.display()))?
    {
        let path = entry?.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(SIDECAR_SUFFIX))
        {
            clips.push(read_clip_metadata(&path)?);
        }
    }
    clips.sort_by_key(|clip| std::cmp::Reverse(clip.created_at));
    tracing::debug!(directory = %library_dir.display(), count = clips.len(), "scanned clip library");
    Ok(clips)
}

pub fn filter_by_game<'a>(clips: &'a [Clip], game: &str) -> Vec<&'a Clip> {
    clips
        .iter()
        .filter(|clip| clip.game.as_deref() == Some(game))
        .collect()
}

pub fn filter_by_scene<'a>(clips: &'a [Clip], scene: &str) -> Vec<&'a Clip> {
    clips
        .iter()
        .filter(|clip| clip.scene.as_deref() == Some(scene))
        .collect()
}

/// Filters using an inclusive Unix-epoch-millisecond range.
pub fn filter_by_date_range(clips: &[Clip], start_ms: u64, end_ms: u64) -> Vec<&Clip> {
    clips
        .iter()
        .filter(|clip| (start_ms..=end_ms).contains(&clip.created_at))
        .collect()
}

pub fn export_path(clip: &Clip, format: ExportFormat, dest: &Path) -> PathBuf {
    let stem = clip
        .path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or(&clip.id.0);
    if dest.extension().is_some() {
        dest.to_path_buf()
    } else {
        dest.join(format!("{stem}.{}", format.extension()))
    }
}

// Unconditional (not test-gated): downstream crates (the Tauri shell) need MockCaptureBackend
// in their own tests too, and `cfg(test)` only activates for this crate's own test builds.
mod mock;
pub use mock::MockCaptureBackend;
#[cfg(windows)]
mod windows_backend;
#[cfg(windows)]
pub use windows_backend::WgcCaptureBackend;

#[cfg(test)]
mod tests;
