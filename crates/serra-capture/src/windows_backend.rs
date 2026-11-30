//! Windows Graphics Capture backend.
//!
//! WGC session and frame delivery are live. GPU encoding is deliberately isolated behind
//! `FrameEncoder`; the current software implementation records frame timing and emits a valid,
//! empty AVI stream on save. It is a functional fallback artifact, not the final media pipeline.

use super::*;
use anyhow::anyhow;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{IInspectable, Interface};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;

trait FrameEncoder: Send {
    fn encode_frame(&mut self, frame: &Direct3D11CaptureFrame) -> Result<()>;
    fn flush(&mut self, path: &Path) -> Result<()>;
    fn frame_count(&self) -> u64;
}

#[derive(Default)]
struct SoftwareAviEncoder {
    frames_seen: u64,
}

impl FrameEncoder for SoftwareAviEncoder {
    fn encode_frame(&mut self, _frame: &Direct3D11CaptureFrame) -> Result<()> {
        self.frames_seen += 1;
        Ok(())
    }

    fn flush(&mut self, path: &Path) -> Result<()> {
        // A minimal RIFF AVI container. Frame pixel readback/encoding is the future encoder seam;
        // this remains playable as a zero-frame AVI rather than creating a fake MP4 payload.
        let mut file = fs::File::create(path)?;
        file.write_all(b"RIFF\x18\x00\x00\x00AVI LIST\x0c\x00\x00\x00moviidx1\x00\x00\x00\x00")?;
        Ok(())
    }

    fn frame_count(&self) -> u64 {
        self.frames_seen
    }
}

struct ActiveCapture {
    frame_pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_token: EventRegistrationToken,
}

pub struct WgcCaptureBackend {
    item: Option<GraphicsCaptureItem>,
    state: BufferState,
    encoder: Arc<Mutex<Box<dyn FrameEncoder>>>,
    active: Option<ActiveCapture>,
}

impl std::fmt::Debug for WgcCaptureBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WgcCaptureBackend")
            .field("state", &self.state)
            .field("active", &self.active.is_some())
            .finish_non_exhaustive()
    }
}

impl WgcCaptureBackend {
    /// Creates a backend without opening a capture picker. The shell supplies a source when the
    /// user first arms the replay buffer.
    pub fn new_unconfigured(save_path: PathBuf, hotkey: String) -> Self {
        Self {
            item: None,
            state: BufferState {
                armed: false,
                length_secs: 30,
                encoder: Encoder::Software,
                filled_secs: 0,
                hotkey,
                save_path,
            },
            encoder: Arc::new(Mutex::new(Box::<SoftwareAviEncoder>::default())),
            active: None,
        }
    }

    fn d3d_device() -> Result<IDirect3DDevice> {
        let mut device: Option<ID3D11Device> = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        let dxgi: IDXGIDevice = device.context("D3D11 did not return a device")?.cast()?;
        let inspectable: IInspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? };
        Ok(inspectable.cast()?)
    }

    fn find_clip(&self, id: &ClipId) -> Result<Clip> {
        scan_library(&self.state.save_path)?
            .into_iter()
            .find(|clip| &clip.id == id)
            .ok_or_else(|| anyhow!("unknown clip {}", id.0))
    }
}

impl Drop for WgcCaptureBackend {
    fn drop(&mut self) {
        let _ = self.stop_buffer();
    }
}

impl CaptureBackend for WgcCaptureBackend {
    fn capture_source_configured(&self) -> bool {
        self.item.is_some()
    }

    fn set_capture_source(&mut self, source: CaptureSource) -> Result<()> {
        if self.active.is_some() {
            self.stop_buffer()?;
        }
        self.item = Some(source.0);
        Ok(())
    }

    fn start_buffer(&mut self, length_secs: u32, encoder: Encoder) -> Result<()> {
        if length_secs == 0 {
            return Err(anyhow!("replay buffer length must be greater than zero"));
        }
        if self.active.is_some() {
            self.stop_buffer()?;
        }
        let item = self
            .item
            .as_ref()
            .context("choose a capture source before starting the replay buffer")?;
        let device = Self::d3d_device()?;
        let size = item.Size()?;
        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            3,
            size,
        )?;
        let session = frame_pool.CreateCaptureSession(item)?;
        let sink = Arc::clone(&self.encoder);
        let frame_token = frame_pool.FrameArrived(&TypedEventHandler::new(
            move |pool: &Option<Direct3D11CaptureFramePool>, _: &Option<IInspectable>| {
                if let Some(pool) = pool {
                    if let Ok(frame) = pool.TryGetNextFrame() {
                        if let Ok(mut encoder) = sink.lock() {
                            if let Err(error) = encoder.encode_frame(&frame) {
                                tracing::error!(%error, "failed to process WGC frame");
                            }
                        }
                    }
                }
                Ok(())
            },
        ))?;
        session.StartCapture()?;
        self.active = Some(ActiveCapture {
            frame_pool,
            session,
            frame_token,
        });
        self.state.armed = true;
        self.state.length_secs = length_secs;
        self.state.encoder = encoder;
        self.state.filled_secs = 0;
        Ok(())
    }

    fn stop_buffer(&mut self) -> Result<()> {
        if let Some(active) = self.active.take() {
            active.frame_pool.RemoveFrameArrived(active.frame_token)?;
            active.session.Close()?;
            active.frame_pool.Close()?;
        }
        self.state.armed = false;
        self.state.filled_secs = 0;
        Ok(())
    }

    fn save_clip(&mut self, trigger: ClipTrigger) -> Result<Clip> {
        if !self.state.armed {
            return Err(anyhow!("replay buffer is not armed"));
        }
        fs::create_dir_all(&self.state.save_path)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
        let id = ClipId::new(format!("clip-{now}"));
        let path = self.state.save_path.join(format!("{}.avi", id.0));
        let mut encoder = self
            .encoder
            .lock()
            .map_err(|_| anyhow!("frame encoder lock was poisoned"))?;
        encoder.flush(&path)?;
        let frames = encoder.frame_count();
        let clip = Clip {
            id,
            title: format!("Clip {now}"),
            game: None,
            scene: None,
            created_at: now,
            duration_ms: u64::from(self.state.length_secs) * 1_000,
            size_bytes: fs::metadata(&path)?.len(),
            path,
            trigger,
        };
        tracing::info!(frames, "saved WGC capture artifact");
        write_clip_metadata(&clip)?;
        Ok(clip)
    }

    fn buffer_state(&self) -> BufferState {
        self.state.clone()
    }
    fn list_clips(&self, library_dir: &Path) -> Result<Vec<Clip>> {
        scan_library(library_dir)
    }
    fn delete_clip(&mut self, id: &ClipId) -> Result<()> {
        let clip = self.find_clip(id)?;
        if clip.path.exists() {
            fs::remove_file(&clip.path)?;
        }
        let metadata = sidecar_path(&clip.path);
        if metadata.exists() {
            fs::remove_file(metadata)?;
        }
        Ok(())
    }
    fn rename_clip(&mut self, id: &ClipId, title: String) -> Result<()> {
        let mut clip = self.find_clip(id)?;
        clip.title = title;
        write_clip_metadata(&clip)?;
        Ok(())
    }
    fn export_clip(&self, id: &ClipId, format: ExportFormat, dest: &Path) -> Result<PathBuf> {
        let clip = self.find_clip(id)?;
        let output = export_path(&clip, format, dest);
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        // Container transcoding belongs to the pending encoder integration. Refuse to disguise AVI bytes as MP4/WebM.
        Err(anyhow!(
            "{} export requires the pending media encoder integration (planned output: {})",
            format.extension(),
            output.display()
        ))
    }
}
