//! Windows media pipeline for the replay buffer.
//!
//! * Video: WGC BGRA frames are converted to NV12 on the GPU by the D3D11 video processor and fed
//!   to a hardware H.264 encoder MFT (NVENC/AMF/Quick Sync through Media Foundation) without ever
//!   touching the CPU.
//! * Audio: WASAPI loopback of the default output, converted to 16-bit stereo at 48 kHz and
//!   encoded to AAC-LC by Media Foundation's AAC encoder. Gaps (silence, where loopback delivers
//!   nothing) are filled with zeros so audio stays aligned with video.
//!
//! Both streams are timestamped on the QPC clock (100 ns units) and pushed into a shared
//! [`PacketRing`]; saving a clip muxes a snapshot of it to MP4.

use crate::media::{EncodedPacket, PacketRing, StreamKind, TICKS_PER_SEC};
use anyhow::{anyhow, Context, Result};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::core::{Interface, GUID};
use windows::Win32::Foundation::{BOOL, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Fixed output audio format (what AAC-LC and the MP4 muxer expect).
pub const AUDIO_RATE: u32 = 48_000;
pub const AUDIO_CHANNELS: u16 = 2;
const AAC_FRAME: i64 = 1024;

/// Replay-buffer encode settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodeSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}

impl EncodeSettings {
    /// Fits the source into at most 1080 lines (keeping aspect), even dimensions for NV12, and
    /// scales the bitrate with pixel count (20 Mbps at 1080p60).
    pub fn for_source(source_width: u32, source_height: u32, fps: u32) -> Self {
        let scale = (1080.0 / f64::from(source_height.max(1))).min(1.0);
        let even = |v: f64| ((v as u32) & !1).max(2);
        let width = even(f64::from(source_width) * scale);
        let height = even(f64::from(source_height) * scale);
        let pixels = f64::from(width) * f64::from(height) * f64::from(fps);
        let bitrate = (pixels / (1920.0 * 1080.0 * 60.0) * 20_000_000.0) as u32;
        Self {
            width,
            height,
            fps,
            bitrate: bitrate.clamp(4_000_000, 40_000_000),
        }
    }
}

/// Current QPC time in 100 ns ticks (the clock WGC frames and WASAPI positions use).
pub fn qpc_now() -> i64 {
    let mut counter = 0_i64;
    let mut frequency = 0_i64;
    unsafe {
        let _ = QueryPerformanceCounter(&mut counter);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    (i128::from(counter) * i128::from(TICKS_PER_SEC) / i128::from(frequency.max(1))) as i64
}

fn mf_startup() -> Result<()> {
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.context("start Media Foundation")
}

// ───────────────────────────── D3D11 device ─────────────────────────────

/// A D3D11 device usable by WGC, the video processor and a hardware MFT at the same time.
pub fn create_video_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
        .context("create D3D11 video device")?;
    }
    let device: ID3D11Device = device.context("D3D11 returned no device")?;
    let context = context.context("D3D11 returned no context")?;
    // The WGC callback thread, the video processor and the encoder MFT share the context.
    let multithread: ID3D11Multithread = device.cast()?;
    unsafe {
        let _ = multithread.SetMultithreadProtected(true);
    }
    Ok((device, context))
}

// ───────────────────────────── GPU colour conversion ─────────────────────────────

/// BGRA → NV12 (with scaling) on the GPU, into a small pool of encoder input textures.
pub struct NvConverter {
    video_device: ID3D11VideoDevice,
    video_context: ID3D11VideoContext,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    pool: Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>,
    next: usize,
    source_size: (u32, u32),
}

const NV12_POOL: usize = 16;

impl NvConverter {
    pub fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        source: (u32, u32),
        settings: EncodeSettings,
    ) -> Result<Self> {
        let video_device: ID3D11VideoDevice = device.cast()?;
        let video_context: ID3D11VideoContext = context.cast()?;
        let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: DXGI_RATIONAL {
                Numerator: settings.fps,
                Denominator: 1,
            },
            InputWidth: source.0,
            InputHeight: source.1,
            OutputFrameRate: DXGI_RATIONAL {
                Numerator: settings.fps,
                Denominator: 1,
            },
            OutputWidth: settings.width,
            OutputHeight: settings.height,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        };
        let enumerator = unsafe { video_device.CreateVideoProcessorEnumerator(&desc)? };
        let processor = unsafe { video_device.CreateVideoProcessor(&enumerator, 0)? };
        let mut pool = Vec::with_capacity(NV12_POOL);
        for _ in 0..NV12_POOL {
            let texture_desc = D3D11_TEXTURE2D_DESC {
                Width: settings.width,
                Height: settings.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut texture = None;
            unsafe { device.CreateTexture2D(&texture_desc, None, Some(&mut texture))? };
            let texture = texture.context("no NV12 texture")?;
            let view_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                },
            };
            let mut view = None;
            unsafe {
                video_device.CreateVideoProcessorOutputView(
                    &texture,
                    &enumerator,
                    &view_desc,
                    Some(&mut view),
                )?
            };
            pool.push((texture, view.context("no output view")?));
        }
        // Letterbox nothing: the whole source maps onto the whole output.
        unsafe {
            video_context.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            video_context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
        }
        Ok(Self {
            video_device,
            video_context,
            enumerator,
            processor,
            pool,
            next: 0,
            source_size: source,
        })
    }

    pub fn source_size(&self) -> (u32, u32) {
        self.source_size
    }

    /// Converts one BGRA frame and returns the NV12 texture holding it.
    pub fn convert(&mut self, source: &ID3D11Texture2D) -> Result<ID3D11Texture2D> {
        let input_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: 0,
                },
            },
        };
        let mut input = None;
        unsafe {
            self.video_device.CreateVideoProcessorInputView(
                source,
                &self.enumerator,
                &input_desc,
                Some(&mut input),
            )?
        };
        let (texture, output) = self.pool[self.next].clone();
        self.next = (self.next + 1) % self.pool.len();
        let stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            OutputIndex: 0,
            InputFrameOrField: 0,
            PastFrames: 0,
            FutureFrames: 0,
            ppPastSurfaces: std::ptr::null_mut(),
            pInputSurface: ManuallyDrop::new(input),
            ppFutureSurfaces: std::ptr::null_mut(),
            ppPastSurfacesRight: std::ptr::null_mut(),
            pInputSurfaceRight: ManuallyDrop::new(None),
            ppFutureSurfacesRight: std::ptr::null_mut(),
        };
        let streams = [stream];
        let result = unsafe {
            self.video_context
                .VideoProcessorBlt(&self.processor, &output, 0, &streams)
        };
        // Release the input view we handed over through ManuallyDrop.
        let [mut stream] = streams;
        unsafe { ManuallyDrop::drop(&mut stream.pInputSurface) };
        result.context("GPU BGRA→NV12 conversion")?;
        Ok(texture)
    }

    /// Sets the source rectangle when WGC content is smaller than its surface.
    pub fn set_source_rect(&self, width: u32, height: u32) {
        let rect = RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        unsafe {
            self.video_context.VideoProcessorSetStreamSourceRect(
                &self.processor,
                0,
                true,
                Some(&rect),
            );
        }
    }
}

// ───────────────────────────── H.264 hardware encoder ─────────────────────────────

/// One NV12 frame queued for the encoder.
pub struct VideoInput {
    pub texture: ID3D11Texture2D,
    pub pts: i64,
}

// D3D11 textures on a multithread-protected device may be handed between threads.
unsafe impl Send for VideoInput {}

/// Runs a hardware H.264 MFT on its own thread, pulling NV12 frames from a bounded queue.
pub struct VideoEncoderThread {
    sender: Option<SyncSender<VideoInput>>,
    handle: Option<JoinHandle<()>>,
}

impl VideoEncoderThread {
    pub fn spawn(
        device: &ID3D11Device,
        settings: EncodeSettings,
        ring: Arc<Mutex<PacketRing>>,
    ) -> Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<VideoInput>(4);
        let device = SendDevice(device.clone());
        let (ready_tx, ready_rx) = mpsc::channel::<Result<()>>();
        let handle = std::thread::Builder::new()
            .name("serra-video-encoder".into())
            .spawn(move || {
                let device = device;
                if let Err(error) =
                    run_video_encoder(&device.0, settings, &receiver, &ring, &ready_tx)
                {
                    tracing::error!("video encoder stopped: {error:#}");
                    let _ = ready_tx.send(Err(error));
                }
            })?;
        ready_rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| anyhow!("video encoder did not start"))??;
        Ok(Self {
            sender: Some(sender),
            handle: Some(handle),
        })
    }

    /// Queues a frame; drops it (and returns false) if the encoder is behind.
    pub fn submit(&self, input: VideoInput) -> bool {
        match self.sender.as_ref().map(|s| s.try_send(input)) {
            Some(Ok(())) => true,
            Some(Err(TrySendError::Full(_))) => false,
            _ => false,
        }
    }
}

impl Drop for VideoEncoderThread {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct SendDevice(ID3D11Device);
unsafe impl Send for SendDevice {}

fn find_hardware_h264() -> Result<IMFTransform> {
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let mut activates: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0_u32;
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            None,
            Some(&output),
            &mut activates,
            &mut count,
        )?;
    }
    if count == 0 || activates.is_null() {
        return Err(anyhow!(
            "no hardware H.264 encoder found (NVENC, AMF or Quick Sync is required)"
        ));
    }
    let list = unsafe { std::slice::from_raw_parts_mut(activates, count as usize) };
    let transform = list[0]
        .as_ref()
        .context("empty encoder activation")
        .and_then(|activate| {
            unsafe { activate.ActivateObject::<IMFTransform>() }.map_err(Into::into)
        });
    for entry in list.iter_mut() {
        entry.take();
    }
    unsafe { CoTaskMemFree(Some(activates as *const _)) };
    transform
}

fn pack(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn run_video_encoder(
    device: &ID3D11Device,
    settings: EncodeSettings,
    frames: &Receiver<VideoInput>,
    ring: &Arc<Mutex<PacketRing>>,
    ready: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    mf_startup()?;
    let transform = find_hardware_h264()?;
    unsafe {
        let attributes = transform.GetAttributes()?;
        attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
        let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);

        let mut reset_token = 0_u32;
        let mut manager = None;
        MFCreateDXGIDeviceManager(&mut reset_token, &mut manager)?;
        let manager = manager.context("no DXGI device manager")?;
        manager.ResetDevice(device, reset_token)?;
        transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;

        let output = MFCreateMediaType()?;
        output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
        output.SetUINT32(&MF_MT_AVG_BITRATE, settings.bitrate)?;
        output.SetUINT64(&MF_MT_FRAME_SIZE, pack(settings.width, settings.height))?;
        output.SetUINT64(&MF_MT_FRAME_RATE, pack(settings.fps, 1))?;
        output.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        output.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        transform.SetOutputType(0, &output, 0)?;

        let input = MFCreateMediaType()?;
        input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        input.SetUINT64(&MF_MT_FRAME_SIZE, pack(settings.width, settings.height))?;
        input.SetUINT64(&MF_MT_FRAME_RATE, pack(settings.fps, 1))?;
        input.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        transform.SetInputType(0, &input, 0)?;

        if let Ok(codec) = transform.cast::<ICodecAPI>() {
            let set = |api: &GUID, value: u32| {
                let value = windows::core::VARIANT::from(value);
                if let Err(error) = codec.SetValue(api, &value) {
                    tracing::debug!(?api, %error, "encoder ignored a codec setting");
                }
            };
            set(
                &CODECAPI_AVEncCommonRateControlMode,
                eAVEncCommonRateControlMode_CBR.0 as u32,
            );
            set(&CODECAPI_AVEncCommonMeanBitRate, settings.bitrate);
            // One keyframe per second keeps saves tight and seeking snappy.
            set(&CODECAPI_AVEncMPVGOPSize, settings.fps);
            set(&CODECAPI_AVEncMPVDefaultBPictureCount, 0);
            let low_latency = windows::core::VARIANT::from(true);
            let _ = codec.SetValue(&CODECAPI_AVLowLatencyMode, &low_latency);
        }

        transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
    }
    let _ = ready.send(Ok(()));
    tracing::info!(?settings, "hardware H.264 encoder started");

    let events: IMFMediaEventGenerator = transform.cast()?;
    let provides_samples = unsafe { transform.GetOutputStreamInfo(0)? }.dwFlags
        & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32
            | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0 as u32)
        != 0;
    let frame_duration = TICKS_PER_SEC / i64::from(settings.fps.max(1));
    loop {
        let event = unsafe { events.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0))? };
        let kind = unsafe { event.GetType()? };
        if kind == METransformNeedInput.0 as u32 {
            let frame = loop {
                match frames.recv_timeout(Duration::from_millis(500)) {
                    Ok(frame) => break Some(frame),
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => break None,
                }
            };
            let Some(frame) = frame else {
                break;
            };
            unsafe {
                let buffer =
                    MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &frame.texture, 0, BOOL(0))?;
                let sample = MFCreateSample()?;
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(frame.pts)?;
                sample.SetSampleDuration(frame_duration)?;
                transform.ProcessInput(0, &sample, 0)?;
            }
        } else if kind == METransformHaveOutput.0 as u32 {
            if let Some(packet) = pull_video_output(&transform, provides_samples, frame_duration)? {
                if let Ok(mut ring) = ring.lock() {
                    ring.push(packet);
                }
            }
        }
    }
    unsafe {
        let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
        let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        let _ = transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, 0);
    }
    tracing::info!("hardware H.264 encoder stopped");
    Ok(())
}

fn pull_video_output(
    transform: &IMFTransform,
    provides_samples: bool,
    frame_duration: i64,
) -> Result<Option<EncodedPacket>> {
    let sample = if provides_samples {
        None
    } else {
        let info = unsafe { transform.GetOutputStreamInfo(0)? };
        let sample = unsafe { MFCreateSample()? };
        let buffer = unsafe { MFCreateMemoryBuffer(info.cbSize.max(4 * 1024 * 1024))? };
        unsafe { sample.AddBuffer(&buffer)? };
        Some(sample)
    };
    let mut output = [MFT_OUTPUT_DATA_BUFFER {
        dwStreamID: 0,
        pSample: ManuallyDrop::new(sample),
        dwStatus: 0,
        pEvents: ManuallyDrop::new(None),
    }];
    let mut status = 0_u32;
    let result = unsafe { transform.ProcessOutput(0, &mut output, &mut status) };
    let [mut output] = output;
    let sample = unsafe { ManuallyDrop::take(&mut output.pSample) };
    unsafe { ManuallyDrop::drop(&mut output.pEvents) };
    match result {
        Ok(()) => {}
        Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
            // The encoder renegotiated its output type; re-apply its preferred one.
            unsafe {
                let preferred = transform.GetOutputAvailableType(0, 0)?;
                transform.SetOutputType(0, &preferred, 0)?;
            }
            return Ok(None);
        }
        Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let Some(sample) = sample else {
        return Ok(None);
    };
    sample_to_packet(&sample, StreamKind::Video, frame_duration).map(Some)
}

fn sample_to_packet(
    sample: &IMFSample,
    kind: StreamKind,
    default_duration: i64,
) -> Result<EncodedPacket> {
    unsafe {
        let pts = sample.GetSampleTime().unwrap_or(0);
        let duration = sample.GetSampleDuration().unwrap_or(default_duration);
        let keyframe = kind == StreamKind::Audio
            || sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
        let buffer = sample.ConvertToContiguousBuffer()?;
        let mut data_ptr = std::ptr::null_mut();
        let mut length = 0_u32;
        buffer.Lock(&mut data_ptr, None, Some(&mut length))?;
        let data = std::slice::from_raw_parts(data_ptr, length as usize).to_vec();
        buffer.Unlock()?;
        Ok(EncodedPacket {
            kind,
            pts,
            duration,
            keyframe,
            data,
        })
    }
}

// ───────────────────────────── Audio: WASAPI loopback → AAC ─────────────────────────────

/// Captures the default output device and pushes AAC packets into the ring until stopped.
pub struct AudioCaptureThread {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl AudioCaptureThread {
    pub fn spawn(ring: Arc<Mutex<PacketRing>>) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("serra-audio-capture".into())
            .spawn(move || {
                if let Err(error) = run_audio_capture(&ring, &thread_stop) {
                    tracing::error!("clip audio capture stopped: {error:#}");
                }
            })?;
        Ok(Self {
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for AudioCaptureThread {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Source format details needed to convert loopback buffers.
#[derive(Debug, Clone, Copy)]
struct SourceFormat {
    rate: u32,
    channels: usize,
    float: bool,
    bits: u16,
}

unsafe fn source_format(format: *const WAVEFORMATEX) -> Result<SourceFormat> {
    let base = &*format;
    let (float, bits) = if u32::from(base.wFormatTag) == WAVE_FORMAT_EXTENSIBLE {
        let ext = &*(format as *const WAVEFORMATEXTENSIBLE);
        let sub = ext.SubFormat;
        if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
            (true, base.wBitsPerSample)
        } else if sub == KSDATAFORMAT_SUBTYPE_PCM {
            (false, base.wBitsPerSample)
        } else {
            return Err(anyhow!("unsupported loopback sub-format"));
        }
    } else {
        // WAVE_FORMAT_IEEE_FLOAT = 3, WAVE_FORMAT_PCM = 1
        (base.wFormatTag == 3, base.wBitsPerSample)
    };
    Ok(SourceFormat {
        rate: base.nSamplesPerSec,
        channels: usize::from(base.nChannels.max(1)),
        float,
        bits,
    })
}

/// Converts interleaved source frames to stereo f32.
fn to_stereo_f32(bytes: &[u8], format: SourceFormat, frames: usize, out: &mut Vec<[f32; 2]>) {
    let read = |frame: usize, channel: usize| -> f32 {
        let index = frame * format.channels + channel.min(format.channels - 1);
        match (format.float, format.bits) {
            (true, 32) => {
                let o = index * 4;
                f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
            }
            (false, 16) => {
                let o = index * 2;
                f32::from(i16::from_le_bytes([bytes[o], bytes[o + 1]])) / 32768.0
            }
            (false, 24) => {
                let o = index * 3;
                let v = i32::from_le_bytes([0, bytes[o], bytes[o + 1], bytes[o + 2]]) >> 8;
                v as f32 / 8_388_608.0
            }
            (false, 32) => {
                let o = index * 4;
                i32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]) as f32
                    / 2_147_483_648.0
            }
            _ => 0.0,
        }
    };
    for frame in 0..frames {
        out.push([read(frame, 0), read(frame, 1)]);
    }
}

/// Streaming linear resampler to 48 kHz (loopback devices are usually 48 kHz already).
struct Resampler {
    ratio: f64,
    position: f64,
    last: [f32; 2],
}

impl Resampler {
    fn new(source_rate: u32) -> Self {
        Self {
            ratio: f64::from(source_rate) / f64::from(AUDIO_RATE),
            position: 0.0,
            last: [0.0; 2],
        }
    }

    fn process(&mut self, input: &[[f32; 2]], out: &mut Vec<i16>) {
        let to_i16 = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16;
        if (self.ratio - 1.0).abs() < f64::EPSILON {
            for frame in input {
                out.push(to_i16(frame[0]));
                out.push(to_i16(frame[1]));
            }
            return;
        }
        while self.position < input.len() as f64 {
            let index = self.position.floor() as isize;
            let frac = (self.position - index as f64) as f32;
            let a = if index == 0 {
                self.last
            } else {
                input[(index - 1) as usize]
            };
            let b = input[index as usize];
            out.push(to_i16(a[0] + (b[0] - a[0]) * frac));
            out.push(to_i16(a[1] + (b[1] - a[1]) * frac));
            self.position += self.ratio;
        }
        self.position -= input.len() as f64;
        if let Some(last) = input.last() {
            self.last = *last;
        }
    }
}

struct AacEncoder {
    transform: IMFTransform,
    output_size: u32,
}

impl AacEncoder {
    fn new() -> Result<Self> {
        let output = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Audio,
            guidSubtype: MFAudioFormat_AAC,
        };
        let mut activates: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0_u32;
        unsafe {
            MFTEnumEx(
                MFT_CATEGORY_AUDIO_ENCODER,
                MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER,
                None,
                Some(&output),
                &mut activates,
                &mut count,
            )?;
        }
        if count == 0 || activates.is_null() {
            return Err(anyhow!("Media Foundation AAC encoder is unavailable"));
        }
        let list = unsafe { std::slice::from_raw_parts_mut(activates, count as usize) };
        let transform = list[0]
            .as_ref()
            .context("empty AAC activation")
            .and_then(|a| unsafe { a.ActivateObject::<IMFTransform>() }.map_err(Into::into));
        for entry in list.iter_mut() {
            entry.take();
        }
        unsafe { CoTaskMemFree(Some(activates as *const _)) };
        let transform = transform?;
        unsafe {
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            input.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_RATE)?;
            input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(AUDIO_CHANNELS))?;
            let output = MFCreateMediaType()?;
            output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            output.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            output.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            output.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_RATE)?;
            output.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(AUDIO_CHANNELS))?;
            // 160 kbps; payload type 0 = raw AAC frames (no ADTS), as MP4 wants.
            output.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 20_000)?;
            output.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
            transform.SetOutputType(0, &output, 0)?;
            transform.SetInputType(0, &input, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        }
        let output_size = unsafe { transform.GetOutputStreamInfo(0)? }
            .cbSize
            .max(8192);
        Ok(Self {
            transform,
            output_size,
        })
    }

    /// Encodes 16-bit stereo PCM that starts at `pts` and returns finished AAC frames.
    fn encode(&mut self, pcm: &[i16], pts: i64) -> Result<Vec<EncodedPacket>> {
        let bytes = pcm.len() * 2;
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes as u32)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            std::ptr::copy_nonoverlapping(pcm.as_ptr() as *const u8, data, bytes);
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(pts)?;
            let frames = (pcm.len() / usize::from(AUDIO_CHANNELS)) as i64;
            sample.SetSampleDuration(frames * TICKS_PER_SEC / i64::from(AUDIO_RATE))?;
            self.transform.ProcessInput(0, &sample, 0)?;
        }
        let mut packets = Vec::new();
        loop {
            let sample = unsafe {
                let sample = MFCreateSample()?;
                sample.AddBuffer(&MFCreateMemoryBuffer(self.output_size)?)?;
                sample
            };
            let mut output = [MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: ManuallyDrop::new(Some(sample)),
                dwStatus: 0,
                pEvents: ManuallyDrop::new(None),
            }];
            let mut status = 0;
            let result = unsafe { self.transform.ProcessOutput(0, &mut output, &mut status) };
            let [mut output] = output;
            let sample = unsafe { ManuallyDrop::take(&mut output.pSample) };
            unsafe { ManuallyDrop::drop(&mut output.pEvents) };
            match result {
                Ok(()) => {
                    if let Some(sample) = sample {
                        let packet = sample_to_packet(
                            &sample,
                            StreamKind::Audio,
                            AAC_FRAME * TICKS_PER_SEC / i64::from(AUDIO_RATE),
                        )?;
                        if !packet.data.is_empty() {
                            packets.push(packet);
                        }
                    }
                }
                Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => break,
                Err(error) => return Err(error.into()),
            }
        }
        Ok(packets)
    }
}

fn run_audio_capture(ring: &Arc<Mutex<PacketRing>>, stop: &AtomicBool) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    mf_startup()?;
    let mut encoder = AacEncoder::new()?;
    let (client, capture, format) = unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let mix = client.GetMixFormat()?;
        let format = source_format(mix);
        // 100 ms shared-mode loopback buffer.
        let init = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            1_000_000,
            0,
            mix,
            None,
        );
        CoTaskMemFree(Some(mix as *const _));
        init?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        (client, capture, format?)
    };
    tracing::info!(?format, "clip audio capture started");
    let mut resampler = Resampler::new(format.rate);
    let mut stereo = Vec::new();
    let mut pcm: Vec<i16> = Vec::new();
    // `clock` is the QPC time of the next PCM frame we hand to the encoder.
    let mut clock: Option<i64> = None;
    let frame_ticks = |frames: i64| frames * TICKS_PER_SEC / i64::from(AUDIO_RATE);
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(10));
        loop {
            let available = unsafe { capture.GetNextPacketSize()? };
            if available == 0 {
                break;
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0_u32;
            let mut flags = 0_u32;
            let mut qpc = 0_u64;
            unsafe {
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc))?;
            }
            stereo.clear();
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                stereo.resize(frames as usize, [0.0; 2]);
            } else {
                let bytes = unsafe {
                    std::slice::from_raw_parts(
                        data,
                        frames as usize * format.channels * usize::from(format.bits / 8),
                    )
                };
                to_stereo_f32(bytes, format, frames as usize, &mut stereo);
            }
            unsafe { capture.ReleaseBuffer(frames)? };
            let packet_time = qpc as i64;
            let next = *clock.get_or_insert(packet_time);
            // Loopback goes quiet when nothing plays; pad the gap so audio stays on the clock.
            let gap = packet_time - next;
            if gap > frame_ticks(480) {
                let silent = (gap * i64::from(AUDIO_RATE) / TICKS_PER_SEC) as usize;
                pcm.resize(pcm.len() + silent * usize::from(AUDIO_CHANNELS), 0);
            }
            resampler.process(&stereo, &mut pcm);
            let start = clock.unwrap_or(packet_time);
            flush_pcm(&mut encoder, &mut pcm, &mut clock, start, ring)?;
        }
        // Nothing playing at all: keep the clock moving with silence, 50 ms behind real time.
        if let Some(next) = clock {
            let behind = qpc_now() - frame_ticks(2_400) - next;
            if behind > frame_ticks(2_400) {
                let silent = (behind * i64::from(AUDIO_RATE) / TICKS_PER_SEC) as usize;
                pcm.resize(pcm.len() + silent * usize::from(AUDIO_CHANNELS), 0);
                flush_pcm(&mut encoder, &mut pcm, &mut clock, next, ring)?;
            }
        }
    }
    unsafe {
        let _ = client.Stop();
    }
    tracing::info!("clip audio capture stopped");
    Ok(())
}

/// Encodes whole AAC frames' worth of buffered PCM, advancing the audio clock.
fn flush_pcm(
    encoder: &mut AacEncoder,
    pcm: &mut Vec<i16>,
    clock: &mut Option<i64>,
    start: i64,
    ring: &Arc<Mutex<PacketRing>>,
) -> Result<()> {
    let per_frame = AAC_FRAME as usize * usize::from(AUDIO_CHANNELS);
    let whole = pcm.len() / per_frame * per_frame;
    if whole == 0 {
        return Ok(());
    }
    let packets = encoder.encode(&pcm[..whole], start)?;
    pcm.drain(..whole);
    let frames = (whole / usize::from(AUDIO_CHANNELS)) as i64;
    *clock = Some(start + frames * TICKS_PER_SEC / i64::from(AUDIO_RATE));
    if let Ok(mut ring) = ring.lock() {
        for packet in packets {
            ring.push(packet);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_fit_1080p_and_stay_even() {
        let s = EncodeSettings::for_source(2560, 1440, 60);
        assert_eq!((s.width, s.height), (1920, 1080));
        assert_eq!(s.bitrate, 20_000_000);
        let s = EncodeSettings::for_source(1366, 767, 60);
        assert_eq!((s.width % 2, s.height % 2), (0, 0));
        let s = EncodeSettings::for_source(3440, 1440, 60);
        assert_eq!(s.height, 1080);
        assert_eq!(s.width, 2580);
    }
}
