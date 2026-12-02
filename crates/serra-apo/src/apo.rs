//! The APO COM object.

use crate::region::{create_region, MappedRegion};
use crate::{CLSID_SERRA_APO, FRIENDLY_NAME};
use serra_dsp::shared::{endpoint_hash, ParamRead};
use serra_dsp::{Strip, StripParams};
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use windows::core::{implement, Interface, Result, GUID};
use windows::Win32::Foundation::{E_INVALIDARG, E_POINTER, HANDLE};
use windows::Win32::Media::Audio::Apo::*;
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::CoTaskMemAlloc;
use windows::Win32::System::SystemInformation::GetTickCount64;

/// One region per audiodg process, shared by every instance. `None` if creation failed, in
/// which case instances pass audio through.
fn region() -> Option<&'static MappedRegion> {
    static REGION: OnceLock<Option<MappedRegion>> = OnceLock::new();
    REGION.get_or_init(|| create_region().ok()).as_ref()
}

/// Unique-per-process instance ids, mixed with the process id so ids from a restarted audiodg
/// never collide with stale slots.
fn next_instance_id() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    (u64::from(std::process::id()) << 32) | COUNTER.fetch_add(1, Ordering::Relaxed)
}

/// Peak meter release: falls ~20 dB per second, so short peaks are still seen at 20 Hz polling.
const METER_RELEASE_PER_MS: f32 = 0.9977;

struct Locked {
    strip: Strip,
    rate: f32,
    channels: usize,
    slot: Option<usize>,
    meter: f32,
    last_ms: u64,
}

struct State {
    endpoint_hash: u64,
    discovery_only: bool,
    locked: Option<Locked>,
}

#[implement(
    IAudioProcessingObject,
    IAudioProcessingObjectRT,
    IAudioProcessingObjectConfiguration,
    IAudioSystemEffects,
    IAudioSystemEffects2
)]
pub struct SerraApo {
    id: u64,
    /// The audio engine serialises configuration calls and never calls APOProcess outside
    /// LockForProcess/UnlockForProcess, so this is only touched by one thread at a time.
    state: UnsafeCell<State>,
}

impl SerraApo {
    pub fn new() -> Self {
        Self {
            id: next_instance_id(),
            state: UnsafeCell::new(State {
                endpoint_hash: 0,
                discovery_only: false,
                locked: None,
            }),
        }
    }

    #[allow(clippy::mut_from_ref)]
    fn state(&self) -> &mut State {
        // SAFETY: see the field comment; the engine never calls us concurrently.
        unsafe { &mut *self.state.get() }
    }

    fn unlock(&self) {
        let state = self.state();
        if let Some(locked) = state.locked.take() {
            if let (Some(slot), Some(region)) = (locked.slot, region()) {
                region.region().release(slot, self.id);
            }
        }
    }
}

impl Drop for SerraApo {
    fn drop(&mut self) {
        self.unlock();
    }
}

fn float_format(media: &IAudioMediaType) -> Option<UNCOMPRESSEDAUDIOFORMAT> {
    let mut format = UNCOMPRESSEDAUDIOFORMAT::default();
    unsafe { media.GetUncompressedAudioFormat(&mut format).ok()? };
    (format.guidFormatType == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
        && format.dwBytesPerSampleContainer == 4
        && format.dwValidBitsPerSample == 32
        && format.dwSamplesPerFrame > 0)
        .then_some(format)
}

fn same_format(a: &UNCOMPRESSEDAUDIOFORMAT, b: &UNCOMPRESSEDAUDIOFORMAT) -> bool {
    a.dwSamplesPerFrame == b.dwSamplesPerFrame && a.fFramesPerSecond == b.fFramesPerSecond
}

/// We process 32-bit float only, in place, without changing the format: accept a requested
/// format exactly when it's float and matches the other side.
fn check_format(
    opposite: Option<&IAudioMediaType>,
    requested: Option<&IAudioMediaType>,
) -> Result<IAudioMediaType> {
    let requested = requested.ok_or(windows::core::Error::from(E_POINTER))?;
    let wanted =
        float_format(requested).ok_or(windows::core::Error::from(APOERR_FORMAT_NOT_SUPPORTED))?;
    if let Some(opposite) = opposite {
        let other = float_format(opposite)
            .ok_or(windows::core::Error::from(APOERR_FORMAT_NOT_SUPPORTED))?;
        if !same_format(&wanted, &other) {
            return Err(APOERR_FORMAT_NOT_SUPPORTED.into());
        }
    }
    Ok(requested.clone())
}

impl IAudioProcessingObject_Impl for SerraApo_Impl {
    fn Reset(&self) -> Result<()> {
        if let Some(locked) = self.state().locked.as_mut() {
            let params = *locked.strip.params();
            locked.strip = Strip::new(locked.rate, locked.channels);
            locked.strip.set_params(params);
            locked.meter = 0.0;
        }
        Ok(())
    }

    fn GetLatency(&self) -> Result<i64> {
        Ok(0)
    }

    fn GetRegistrationProperties(&self) -> Result<*mut APO_REG_PROPERTIES> {
        let props = unsafe { CoTaskMemAlloc(std::mem::size_of::<APO_REG_PROPERTIES>()) }
            as *mut APO_REG_PROPERTIES;
        if props.is_null() {
            return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into());
        }
        unsafe { props.write(registration_properties()) };
        Ok(props)
    }

    fn Initialize(&self, cbdatasize: u32, pbydata: *const u8) -> Result<()> {
        let state = self.state();
        if state.locked.is_some() {
            return Err(APOERR_ALREADY_INITIALIZED.into());
        }
        if pbydata.is_null() {
            return Ok(());
        }
        let size = cbdatasize as usize;
        if size >= std::mem::size_of::<APOInitSystemEffects2>() {
            // SAFETY: the engine passes an APOInitSystemEffects2 when cbSize says so; we only
            // borrow its interface pointers, never release them.
            let init = unsafe { &*(pbydata as *const APOInitSystemEffects2) };
            state.discovery_only = init.InitializeForDiscoveryOnly.as_bool();
            if let Some(devices) = init.pDeviceCollection.as_ref() {
                if let Ok(device) = unsafe { devices.Item(init.nSoftwareIoDeviceInCollection) } {
                    if let Ok(id) = unsafe { device.GetId() } {
                        let id_string = unsafe { id.to_string() }.unwrap_or_default();
                        state.endpoint_hash = endpoint_hash(&id_string);
                        unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(id.0 as _)) };
                    }
                }
            }
        } else if size < std::mem::size_of::<APOInitSystemEffects>() {
            return Err(E_INVALIDARG.into());
        }
        Ok(())
    }

    fn IsInputFormatSupported(
        &self,
        poppositeformat: Option<&IAudioMediaType>,
        prequestedinputformat: Option<&IAudioMediaType>,
    ) -> Result<IAudioMediaType> {
        check_format(poppositeformat, prequestedinputformat)
    }

    fn IsOutputFormatSupported(
        &self,
        poppositeformat: Option<&IAudioMediaType>,
        prequestedoutputformat: Option<&IAudioMediaType>,
    ) -> Result<IAudioMediaType> {
        check_format(poppositeformat, prequestedoutputformat)
    }

    fn GetInputChannelCount(&self) -> Result<u32> {
        Ok(self
            .state()
            .locked
            .as_ref()
            .map_or(0, |locked| locked.channels as u32))
    }
}

impl IAudioProcessingObjectConfiguration_Impl for SerraApo_Impl {
    fn LockForProcess(
        &self,
        u32numinputconnections: u32,
        ppinputconnections: *const *const APO_CONNECTION_DESCRIPTOR,
        u32numoutputconnections: u32,
        ppoutputconnections: *const *const APO_CONNECTION_DESCRIPTOR,
    ) -> Result<()> {
        if u32numinputconnections != 1 || u32numoutputconnections != 1 {
            return Err(E_INVALIDARG.into());
        }
        if ppinputconnections.is_null() || ppoutputconnections.is_null() {
            return Err(E_POINTER.into());
        }
        let state = self.state();
        if state.locked.is_some() {
            return Err(APOERR_ALREADY_INITIALIZED.into());
        }
        let input = unsafe { &**ppinputconnections };
        let format = input
            .pFormat
            .as_ref()
            .and_then(float_format)
            .ok_or(windows::core::Error::from(APOERR_FORMAT_NOT_SUPPORTED))?;
        let rate = format.fFramesPerSecond;
        let channels = format.dwSamplesPerFrame as usize;
        let now = unsafe { GetTickCount64() };
        let slot = if state.discovery_only {
            None
        } else {
            region().and_then(|region| {
                region.region().claim(
                    self.id,
                    state.endpoint_hash,
                    rate as u32,
                    channels as u32,
                    now,
                )
            })
        };
        state.locked = Some(Locked {
            strip: Strip::new(rate, channels),
            channels,
            slot,
            meter: 0.0,
            last_ms: now,
            rate,
        });
        Ok(())
    }

    fn UnlockForProcess(&self) -> Result<()> {
        if self.state().locked.is_none() {
            return Err(APOERR_ALREADY_UNLOCKED.into());
        }
        self.unlock();
        Ok(())
    }
}

impl IAudioProcessingObjectRT_Impl for SerraApo_Impl {
    fn APOProcess(
        &self,
        u32numinputconnections: u32,
        ppinputconnections: *const *const APO_CONNECTION_PROPERTY,
        u32numoutputconnections: u32,
        ppoutputconnections: *mut *mut APO_CONNECTION_PROPERTY,
    ) {
        if u32numinputconnections == 0
            || u32numoutputconnections == 0
            || ppinputconnections.is_null()
            || ppoutputconnections.is_null()
        {
            return;
        }
        let id = self.id;
        let Some(locked) = self.state().locked.as_mut() else {
            return;
        };
        // A panic here would take down every app's audio; contain it and pass audio through.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
            process(
                id,
                locked,
                &**ppinputconnections,
                &mut **ppoutputconnections,
            )
        }));
    }

    fn CalcInputFrames(&self, u32outputframecount: u32) -> u32 {
        u32outputframecount
    }

    fn CalcOutputFrames(&self, u32inputframecount: u32) -> u32 {
        u32inputframecount
    }
}

/// The real-time path: no allocation, no locks, no syscalls beyond reading the tick count.
unsafe fn process(
    id: u64,
    locked: &mut Locked,
    input: &APO_CONNECTION_PROPERTY,
    output: &mut APO_CONNECTION_PROPERTY,
) {
    let frames = input.u32ValidFrameCount as usize;
    let samples = frames * locked.channels;
    output.u32ValidFrameCount = input.u32ValidFrameCount;
    let now = GetTickCount64();

    let silent = input.u32BufferFlags == BUFFER_SILENT;
    if silent || samples == 0 || input.pBuffer == 0 || output.pBuffer == 0 {
        output.u32BufferFlags = input.u32BufferFlags;
        decay_and_publish(id, locked, 0.0, now);
        return;
    }
    let source = std::slice::from_raw_parts(input.pBuffer as *const f32, samples);
    let target = std::slice::from_raw_parts_mut(output.pBuffer as *mut f32, samples);
    if input.pBuffer != output.pBuffer {
        target.copy_from_slice(source);
    }

    if let (Some(slot), Some(region)) = (locked.slot, region()) {
        match region.region().read_params(slot, id, now) {
            ParamRead::Params(params) => locked.strip.set_params(params),
            ParamRead::Busy => {}
            ParamRead::Unassigned | ParamRead::HostAbsent => {
                if *locked.strip.params() != StripParams::default() {
                    locked.strip.set_params(StripParams::default());
                }
            }
        }
    }
    locked.strip.process(target);
    output.u32BufferFlags = BUFFER_VALID;
    let peak = locked.strip.meter().peak;
    decay_and_publish(id, locked, peak, now);
}

fn decay_and_publish(id: u64, locked: &mut Locked, peak: f32, now: u64) {
    let elapsed = now.saturating_sub(locked.last_ms).min(1_000) as i32;
    locked.last_ms = now;
    locked.meter = peak.max(locked.meter * METER_RELEASE_PER_MS.powi(elapsed));
    if let (Some(slot), Some(region)) = (locked.slot, region()) {
        region.region().publish_meter(slot, id, locked.meter, now);
    }
}

impl IAudioSystemEffects_Impl for SerraApo_Impl {}

impl IAudioSystemEffects2_Impl for SerraApo_Impl {
    fn GetEffectsList(
        &self,
        ppeffectsids: *mut *mut GUID,
        pceffects: *mut u32,
        _event: HANDLE,
    ) -> Result<()> {
        if ppeffectsids.is_null() || pceffects.is_null() {
            return Err(E_POINTER.into());
        }
        // Serra's processing is controlled from Serra, not listed as Windows "enhancements".
        unsafe {
            *ppeffectsids = std::ptr::null_mut();
            *pceffects = 0;
        }
        Ok(())
    }
}

fn wide<const N: usize>(text: &str) -> [u16; N] {
    let mut out = [0u16; N];
    for (slot, unit) in out.iter_mut().zip(text.encode_utf16().take(N - 1)) {
        *slot = unit;
    }
    out
}

pub(crate) fn registration_properties() -> APO_REG_PROPERTIES {
    APO_REG_PROPERTIES {
        clsid: CLSID_SERRA_APO,
        Flags: APO_FLAG_DEFAULT,
        szFriendlyName: wide(FRIENDLY_NAME),
        szCopyrightInfo: wide("Serra contributors, GPL-2.0-or-later"),
        u32MajorVersion: 1,
        u32MinorVersion: 0,
        u32MinInputConnections: 1,
        u32MaxInputConnections: 1,
        u32MinOutputConnections: 1,
        u32MaxOutputConnections: 1,
        u32MaxInstances: u32::MAX,
        u32NumAPOInterfaces: 1,
        iidAPOInterfaceList: [IAudioProcessingObject::IID],
    }
}
