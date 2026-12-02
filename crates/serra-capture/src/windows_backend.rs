//! Windows replay buffer: Windows Graphics Capture → GPU NV12 → hardware H.264, plus WASAPI
//! loopback → AAC, kept as encoded packets in memory and muxed to MP4 on save.
//!
//! Nothing touches the CPU per frame: WGC hands us a D3D11 texture, the video processor scales and
//! converts it to NV12 on the GPU, and the hardware encoder MFT reads that texture directly. The
//! ring holds compressed packets only (a 30 s 1080p60 buffer is ~75 MB), so saving a clip is just
//! writing the last N seconds of packets into an MP4 container.

use super::*;
use crate::media::{write_mp4, AudioFormat, PacketRing, VideoFormat, TICKS_PER_SEC};
use crate::windows_encode::{
    create_video_device, AudioCaptureThread, EncodeSettings, NvConverter, VideoEncoderThread,
    VideoInput, AUDIO_CHANNELS, AUDIO_RATE,
};
use anyhow::anyhow;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{IInspectable, Interface};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIDevice};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

/// Frames per second the replay buffer records at. WGC delivers at the display's refresh rate;
/// extra frames are skipped.
const CAPTURE_FPS: u32 = 60;

/// The per-frame work done on WGC's callback thread. Lives behind a mutex shared with the
/// FrameArrived handler; `stop_buffer` takes it out so the encoder threads shut down promptly
/// even if WinRT holds on to the delegate a little longer.
struct FramePipeline {
    converter: NvConverter,
    video: VideoEncoderThread,
    /// QPC time (100 ns) of the last frame sent to the encoder.
    last_pts: Option<i64>,
    frame_interval: i64,
    dropped: u64,
}

// The converter's D3D11 objects live on a multithread-protected device.
unsafe impl Send for FramePipeline {}

impl FramePipeline {
    fn on_frame(&mut self, frame: &Direct3D11CaptureFrame) -> Result<()> {
        let pts = frame.SystemRelativeTime()?.Duration;
        // Pace to CAPTURE_FPS, allowing a little jitter so a 60 Hz display isn't halved.
        if let Some(last) = self.last_pts {
            if pts - last < self.frame_interval * 9 / 10 {
                return Ok(());
            }
        }
        let surface = frame.Surface()?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        // Windows can be smaller than the pool's surface after a resize: only read the content.
        let content = frame.ContentSize()?;
        let (source_w, source_h) = self.converter.source_size();
        let width = u32::try_from(content.Width).unwrap_or(0).min(source_w);
        let height = u32::try_from(content.Height).unwrap_or(0).min(source_h);
        if width == 0 || height == 0 {
            return Ok(());
        }
        self.converter.set_source_rect(width, height);
        let nv12 = self.converter.convert(&texture)?;
        if self.video.submit(VideoInput { texture: nv12, pts }) {
            self.last_pts = Some(pts);
        } else {
            self.dropped += 1;
            if self.dropped.is_power_of_two() {
                tracing::warn!(
                    dropped = self.dropped,
                    "video encoder is behind; dropping frames"
                );
            }
        }
        Ok(())
    }
}

struct ActiveCapture {
    frame_pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_token: EventRegistrationToken,
    pipeline: Arc<Mutex<Option<FramePipeline>>>,
    audio: Option<AudioCaptureThread>,
    ring: Arc<Mutex<PacketRing>>,
    video_format: VideoFormat,
}

pub struct WgcCaptureBackend {
    /// An explicit source (for example a single window). `None` records the primary monitor.
    item: Option<GraphicsCaptureItem>,
    state: BufferState,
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
    /// Creates a backend that records the primary monitor once armed.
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
            active: None,
        }
    }

    pub fn new(item: GraphicsCaptureItem, save_path: PathBuf, hotkey: String) -> Self {
        let mut backend = Self::new_unconfigured(save_path, hotkey);
        backend.item = Some(item);
        backend
    }

    fn primary_monitor_item() -> Result<GraphicsCaptureItem> {
        let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
        Ok(item)
    }

    fn winrt_device(device: &ID3D11Device) -> Result<IDirect3DDevice> {
        let dxgi: IDXGIDevice = device.cast()?;
        let inspectable: IInspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? };
        Ok(inspectable.cast()?)
    }

    /// Names the hardware encoder family from the GPU vendor the device was created on.
    fn encoder_for_device(device: &ID3D11Device) -> Encoder {
        let vendor = (|| -> Result<u32> {
            let dxgi: IDXGIDevice = device.cast()?;
            let adapter: IDXGIAdapter = unsafe { dxgi.GetAdapter()? };
            let desc = unsafe { adapter.GetDesc()? };
            Ok(desc.VendorId)
        })();
        match vendor {
            Ok(0x10DE) => Encoder::Nvenc,
            Ok(0x1002) | Ok(0x1022) => Encoder::Amf,
            Ok(0x8086) => Encoder::Qsv,
            _ => Encoder::Software,
        }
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

/// Upper bound on buffered bytes: twice the nominal bitrate plus audio, so a burst of complex
/// frames never trims the ring early but a runaway encoder can't eat all memory either.
fn ring_byte_cap(settings: &EncodeSettings, length_secs: u32) -> usize {
    let per_sec = u64::from(settings.bitrate) / 8 * 2 + 20_000;
    usize::try_from(per_sec * u64::from(length_secs + 5)).unwrap_or(usize::MAX)
}

impl CaptureBackend for WgcCaptureBackend {
    fn capture_source_configured(&self) -> bool {
        // The primary monitor is always available, so arming never needs a picker.
        true
    }

    fn set_capture_source(&mut self, source: CaptureSource) -> Result<()> {
        let was_armed = self.active.is_some();
        if was_armed {
            self.stop_buffer()?;
        }
        self.item = Some(source.0);
        if was_armed {
            self.start_buffer(self.state.length_secs, self.state.encoder)?;
        }
        Ok(())
    }

    fn start_buffer(&mut self, length_secs: u32, _requested: Encoder) -> Result<()> {
        if length_secs == 0 {
            return Err(anyhow!("replay buffer length must be greater than zero"));
        }
        if self.active.is_some() {
            self.stop_buffer()?;
        }
        let item = match &self.item {
            Some(item) => item.clone(),
            None => Self::primary_monitor_item().context("open the primary monitor for capture")?,
        };
        let size = item.Size()?;
        let source = (
            u32::try_from(size.Width).context("negative capture width")?,
            u32::try_from(size.Height).context("negative capture height")?,
        );
        let settings = EncodeSettings::for_source(source.0, source.1, CAPTURE_FPS);
        let (device, context) = create_video_device()?;
        let encoder = Self::encoder_for_device(&device);

        let ring = Arc::new(Mutex::new(PacketRing::new(
            length_secs,
            ring_byte_cap(&settings, length_secs),
        )));
        let video = VideoEncoderThread::spawn(&device, settings, Arc::clone(&ring))
            .context("start the hardware H.264 encoder (is your GPU driver up to date?)")?;
        let converter = NvConverter::new(&device, &context, source, settings)?;
        let audio = match AudioCaptureThread::spawn(Arc::clone(&ring)) {
            Ok(audio) => Some(audio),
            Err(error) => {
                tracing::warn!("recording clips without audio: {error:#}");
                None
            }
        };
        let pipeline = Arc::new(Mutex::new(Some(FramePipeline {
            converter,
            video,
            last_pts: None,
            frame_interval: TICKS_PER_SEC / i64::from(CAPTURE_FPS),
            dropped: 0,
        })));

        let winrt_device = Self::winrt_device(&device)?;
        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )?;
        let session = frame_pool.CreateCaptureSession(&item)?;
        // Windows 11 lets us hide the yellow capture border; older builds just keep it.
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(true);
        let handler_pipeline = Arc::clone(&pipeline);
        let frame_token = frame_pool.FrameArrived(&TypedEventHandler::new(
            move |pool: &Option<Direct3D11CaptureFramePool>, _: &Option<IInspectable>| {
                let Some(pool) = pool else { return Ok(()) };
                let Ok(frame) = pool.TryGetNextFrame() else {
                    return Ok(());
                };
                if let Ok(mut guard) = handler_pipeline.lock() {
                    if let Some(pipeline) = guard.as_mut() {
                        if let Err(error) = pipeline.on_frame(&frame) {
                            tracing::error!("failed to process captured frame: {error:#}");
                        }
                    }
                }
                let _ = frame.Close();
                Ok(())
            },
        ))?;
        session.StartCapture()?;
        tracing::info!(
            width = settings.width,
            height = settings.height,
            fps = settings.fps,
            bitrate = settings.bitrate,
            ?encoder,
            audio = audio.is_some(),
            length_secs,
            "replay buffer armed"
        );

        self.active = Some(ActiveCapture {
            frame_pool,
            session,
            frame_token,
            pipeline,
            audio,
            ring,
            video_format: VideoFormat {
                width: settings.width,
                height: settings.height,
            },
        });
        self.state.armed = true;
        self.state.length_secs = length_secs;
        self.state.encoder = encoder;
        self.state.filled_secs = 0;
        Ok(())
    }

    fn stop_buffer(&mut self) -> Result<()> {
        if let Some(active) = self.active.take() {
            let _ = active.frame_pool.RemoveFrameArrived(active.frame_token);
            let _ = active.session.Close();
            let _ = active.frame_pool.Close();
            // Dropping the pipeline joins the video encoder thread; dropping audio stops loopback.
            if let Ok(mut guard) = active.pipeline.lock() {
                guard.take();
            }
            drop(active.audio);
            tracing::info!("replay buffer stopped");
        }
        self.state.armed = false;
        self.state.filled_secs = 0;
        Ok(())
    }

    fn save_clip(&mut self, trigger: ClipTrigger) -> Result<Clip> {
        let active = self
            .active
            .as_ref()
            .ok_or_else(|| anyhow!("replay buffer is not armed"))?;
        let packets = active
            .ring
            .lock()
            .map_err(|_| anyhow!("replay buffer lock was poisoned"))?
            .snapshot(self.state.length_secs)
            .ok_or_else(|| anyhow!("the replay buffer has no video yet; try again in a second"))?;
        let audio = (!packets.audio.is_empty()).then_some(AudioFormat {
            sample_rate: AUDIO_RATE,
            channels: AUDIO_CHANNELS,
        });
        fs::create_dir_all(&self.state.save_path)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
        let id = ClipId::new(format!("clip-{now}"));
        let path = self.state.save_path.join(format!("{}.mp4", id.0));
        let duration_ms = write_mp4(&path, active.video_format, audio, &packets)?;
        let clip = Clip {
            id,
            title: format!("Clip {now}"),
            game: None,
            scene: None,
            created_at: now,
            duration_ms,
            size_bytes: fs::metadata(&path)?.len(),
            path,
            trigger,
        };
        tracing::info!(
            path = %clip.path.display(),
            duration_ms,
            video_packets = packets.video.len(),
            audio_packets = packets.audio.len(),
            "saved clip"
        );
        write_clip_metadata(&clip)?;
        Ok(clip)
    }

    fn buffer_state(&self) -> BufferState {
        let mut state = self.state.clone();
        if let Some(active) = &self.active {
            if let Ok(ring) = active.ring.lock() {
                let secs = ring.buffered_ticks().max(0) / TICKS_PER_SEC;
                state.filled_secs = u32::try_from(secs)
                    .unwrap_or(u32::MAX)
                    .min(state.length_secs);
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
        match format {
            // Clips are already MP4: exporting is a copy.
            ExportFormat::Mp4 if clip.path.extension().is_some_and(|ext| ext == "mp4") => {
                fs::copy(&clip.path, &output).with_context(|| {
                    format!("copy {} to {}", clip.path.display(), output.display())
                })?;
                Ok(output)
            }
            _ => Err(anyhow!(
                "{} export isn't supported yet; clips are saved as MP4",
                format.extension()
            )),
        }
    }
}
