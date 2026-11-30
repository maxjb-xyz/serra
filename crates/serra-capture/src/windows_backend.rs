//! Windows Graphics Capture backend.
//!
//! WGC surfaces are copied to CPU-readable staging textures and retained in a throttled rolling
//! buffer. The software fallback writes those real BGRA pixels as uncompressed AVI video.

use super::*;
use anyhow::anyhow;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::{IInspectable, Interface};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};

use crate::avi::{write_avi, FrameRing, VideoFrame, BUFFER_FPS};

trait FrameEncoder: Send {
    fn encode_frame(&mut self, frame: &Direct3D11CaptureFrame) -> Result<()>;
    fn flush(&mut self, path: &Path) -> Result<()>;
    fn frame_count(&self) -> usize;
    fn buffered_duration(&self) -> Duration;
}

struct SoftwareAviEncoder {
    context: ID3D11DeviceContext,
    started: Instant,
    last_readback: Option<Duration>,
    ring: FrameRing,
}

impl FrameEncoder for SoftwareAviEncoder {
    fn encode_frame(&mut self, frame: &Direct3D11CaptureFrame) -> Result<()> {
        let elapsed = self.started.elapsed();
        let minimum_gap = Duration::from_millis(1_000 / u64::from(BUFFER_FPS));
        if self
            .last_readback
            .is_some_and(|last| elapsed.saturating_sub(last) < minimum_gap)
        {
            return Ok(());
        }
        self.last_readback = Some(elapsed);
        let surface = frame.Surface()?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        let content = frame.ContentSize()?;
        let source_width = u32::try_from(content.Width).context("negative WGC frame width")?;
        let source_height = u32::try_from(content.Height).context("negative WGC frame height")?;
        if source_width == 0 || source_height == 0 {
            return Err(anyhow!("WGC returned an empty frame"));
        }
        let scale = (source_width as f64 / 960.0)
            .max(source_height as f64 / 540.0)
            .max(1.0);
        let width = (source_width as f64 / scale).floor() as u32;
        let height = (source_height as f64 / scale).floor() as u32;
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.MiscFlags = 0;
        let device = unsafe { self.context.GetDevice()? };
        let mut staging = None;
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut staging))? };
        let staging = staging.context("D3D11 did not create a staging texture")?;
        unsafe { self.context.CopyResource(&staging, &texture) };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?
        };
        let height_usize = usize::try_from(height)?;
        let width_usize = usize::try_from(width)?;
        let row_bytes = width_usize.checked_mul(4).context("frame row overflow")?;
        let mut bgra = Vec::with_capacity(
            row_bytes
                .checked_mul(height_usize)
                .context("frame size overflow")?,
        );
        let source_width_usize = usize::try_from(source_width)?;
        let source_height_usize = usize::try_from(source_height)?;
        for target_y in 0..height_usize {
            let source_y = target_y * source_height_usize / height_usize;
            let source_row =
                unsafe { (mapped.pData as *const u8).add(source_y * mapped.RowPitch as usize) };
            for target_x in 0..width_usize {
                let source_x = target_x * source_width_usize / width_usize;
                let pixel = unsafe { std::slice::from_raw_parts(source_row.add(source_x * 4), 4) };
                bgra.extend_from_slice(pixel);
            }
        }
        unsafe { self.context.Unmap(&staging, 0) };
        self.ring.push(VideoFrame {
            width,
            height,
            elapsed,
            bgra,
        });
        Ok(())
    }

    fn flush(&mut self, path: &Path) -> Result<()> {
        write_avi(path, self.ring.frames())?;
        Ok(())
    }

    fn frame_count(&self) -> usize {
        self.ring.frames().len()
    }
    fn buffered_duration(&self) -> Duration {
        self.ring.duration()
    }
}

impl SoftwareAviEncoder {
    fn new(context: ID3D11DeviceContext, length_secs: u32) -> Self {
        Self {
            context,
            started: Instant::now(),
            last_readback: None,
            ring: FrameRing::new(length_secs),
        }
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
    encoder: Option<Arc<Mutex<Box<dyn FrameEncoder>>>>,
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
            encoder: None,
            active: None,
        }
    }

    pub fn new(item: GraphicsCaptureItem, save_path: PathBuf, hotkey: String) -> Self {
        let mut backend = Self::new_unconfigured(save_path, hotkey);
        backend.item = Some(item);
        backend
    }

    fn d3d_device() -> Result<(IDirect3DDevice, ID3D11DeviceContext)> {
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
        let device = device.context("D3D11 did not return a device")?;
        let context = unsafe { device.GetImmediateContext()? };
        let dxgi: IDXGIDevice = device.cast()?;
        let inspectable: IInspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? };
        Ok((inspectable.cast()?, context))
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
        let (device, context) = Self::d3d_device()?;
        let sink: Arc<Mutex<Box<dyn FrameEncoder>>> = Arc::new(Mutex::new(Box::new(
            SoftwareAviEncoder::new(context, length_secs),
        )));
        let item = self
            .item
            .as_ref()
            .context("choose a capture source before starting the replay buffer")?;
        let size = item.Size()?;
        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            3,
            size,
        )?;
        let session = frame_pool.CreateCaptureSession(item)?;
        let callback_sink = Arc::clone(&sink);
        let frame_token = frame_pool.FrameArrived(&TypedEventHandler::new(
            move |pool: &Option<Direct3D11CaptureFramePool>, _: &Option<IInspectable>| {
                if let Some(pool) = pool {
                    if let Ok(frame) = pool.TryGetNextFrame() {
                        if let Ok(mut encoder) = callback_sink.lock() {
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
        self.encoder = Some(sink);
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
        self.encoder = None;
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
        let sink = self
            .encoder
            .as_ref()
            .context("replay buffer encoder is unavailable")?;
        let mut encoder = sink
            .lock()
            .map_err(|_| anyhow!("frame encoder lock was poisoned"))?;
        encoder.flush(&path)?;
        let frames = encoder.frame_count();
        let duration = encoder.buffered_duration();
        let clip = Clip {
            id,
            title: format!("Clip {now}"),
            game: None,
            scene: None,
            created_at: now,
            duration_ms: duration.as_millis() as u64,
            size_bytes: fs::metadata(&path)?.len(),
            path,
            trigger,
        };
        tracing::info!(frames, "saved WGC software AVI clip");
        write_clip_metadata(&clip)?;
        Ok(clip)
    }

    fn buffer_state(&self) -> BufferState {
        let mut state = self.state.clone();
        if let Some(encoder) = &self.encoder {
            if let Ok(encoder) = encoder.lock() {
                state.filled_secs = encoder
                    .buffered_duration()
                    .as_secs()
                    .min(u64::from(u32::MAX)) as u32;
            }
        }
        state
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
