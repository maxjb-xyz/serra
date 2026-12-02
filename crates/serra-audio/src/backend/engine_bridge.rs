//! Serra's side of the audio engine: connects to the APO's shared region, figures out which app
//! each APO stream carries, and publishes that channel's EQ to it.
//!
//! Runs on its own thread at 20 Hz so the matcher gets evenly spaced meter readings and nothing
//! here ever blocks the UI or the mixer worker.

use super::sessions::{session_meters, SessionMeter};
use crate::stream_match::StreamMatcher;
use crate::Channel;
use serra_dsp::shared::{endpoint_hash, SharedRegion, REGION_BYTES, SECTION_NAME};
use serra_dsp::StripParams;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE,
    MEMORY_MAPPED_VIEW_ADDRESS,
};
use windows::Win32::System::SystemInformation::GetTickCount64;

const TICK: Duration = Duration::from_millis(50);
/// Sessions come and go slowly; re-enumerate them once a second.
const SESSION_REFRESH_TICKS: u32 = 20;
/// Look for the APO's region every 2 s until it appears.
const CONNECT_RETRY_TICKS: u32 = 40;

#[derive(Default)]
struct Shared {
    /// 0 = no game.
    game_pid: AtomicU32,
    eq: Mutex<HashMap<Channel, StripParams>>,
    eq_version: AtomicU64,
    active: AtomicBool,
    stop: AtomicBool,
}

pub struct EngineBridge {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for EngineBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineBridge")
            .field("active", &self.is_active())
            .finish_non_exhaustive()
    }
}

impl EngineBridge {
    pub fn spawn() -> Self {
        let shared = Arc::new(Shared::default());
        let worker = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("serra-engine-bridge".into())
            .spawn(move || run(&worker))
            .map_err(|error| tracing::warn!("audio engine bridge did not start: {error}"))
            .ok();
        Self { shared, handle }
    }

    pub fn set_game_pid(&self, pid: Option<u32>) {
        self.shared
            .game_pid
            .store(pid.unwrap_or(0), Ordering::Relaxed);
    }

    pub fn set_eq(&self, eq: HashMap<Channel, StripParams>) {
        if let Ok(mut current) = self.shared.eq.lock() {
            *current = eq;
        }
        self.shared.eq_version.fetch_add(1, Ordering::Relaxed);
    }

    pub fn is_active(&self) -> bool {
        self.shared.active.load(Ordering::Relaxed)
    }
}

impl Drop for EngineBridge {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Serra's mapping of the region the APO created.
struct Region {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

impl Region {
    fn open() -> Option<Self> {
        let name = HSTRING::from(SECTION_NAME);
        let handle = unsafe {
            OpenFileMappingW(
                (FILE_MAP_READ | FILE_MAP_WRITE).0,
                false,
                PCWSTR(name.as_ptr()),
            )
        }
        .ok()?;
        let view =
            unsafe { MapViewOfFile(handle, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, REGION_BYTES) };
        if view.Value.is_null() {
            unsafe {
                let _ = CloseHandle(handle);
            }
            return None;
        }
        let region = Self { handle, view };
        region.get().is_valid().then_some(region)
    }

    fn get(&self) -> &SharedRegion {
        // SAFETY: page-aligned view of at least REGION_BYTES; SharedRegion is all atomics.
        unsafe { &*(self.view.Value as *const SharedRegion) }
    }
}

impl Drop for Region {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.handle);
        }
    }
}

/// Session identity for matching: which device it plays on and which process owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SessionKey {
    endpoint: u64,
    pid: u32,
}

struct Tracked {
    key: SessionKey,
    channel: Option<Channel>,
    session: SessionMeter,
}

fn run(shared: &Shared) {
    if let Err(error) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() } {
        tracing::warn!("audio engine bridge: COM init failed: {error}");
        return;
    }
    let enumerator: IMMDeviceEnumerator =
        match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            Ok(enumerator) => enumerator,
            Err(error) => {
                tracing::warn!("audio engine bridge: no device enumerator: {error}");
                return;
            }
        };

    let mut region: Option<Region> = None;
    let mut matcher = StreamMatcher::<u64, SessionKey>::new();
    let mut sessions: Vec<Tracked> = Vec::new();
    let mut written: HashMap<u64, (u64, Option<StripParams>)> = HashMap::new();
    let mut tick: u32 = 0;

    while !shared.stop.load(Ordering::Relaxed) {
        std::thread::sleep(TICK);
        tick = tick.wrapping_add(1);

        if region.is_none() {
            if tick % CONNECT_RETRY_TICKS == 1 {
                region = Region::open();
                if region.is_some() {
                    tracing::info!("connected to Serra's audio engine");
                }
            }
            shared.active.store(region.is_some(), Ordering::Relaxed);
            if region.is_none() {
                continue;
            }
        }
        let Some(mapped) = region.as_ref() else {
            continue;
        };
        let shared_region = mapped.get();
        let now = unsafe { GetTickCount64() };
        shared_region.host_heartbeat(now);

        let game_pid = match shared.game_pid.load(Ordering::Relaxed) {
            0 => None,
            pid => Some(pid),
        };
        if tick % SESSION_REFRESH_TICKS == 1 {
            sessions = refresh_sessions(&enumerator, game_pid);
        }

        let instances = shared_region.instances(now);
        let mut session_peaks: HashMap<SessionKey, f32> = HashMap::new();
        for tracked in &sessions {
            let peak = unsafe { tracked.session.meter.GetPeakValue() }.unwrap_or(0.0);
            let entry = session_peaks.entry(tracked.key).or_insert(0.0);
            *entry = entry.max(peak);
        }
        let session_list: Vec<(SessionKey, f32)> = session_peaks.into_iter().collect();
        let instance_list: Vec<(u64, f32)> = instances.iter().map(|i| (i.id, i.peak)).collect();
        let endpoints: HashMap<u64, u64> =
            instances.iter().map(|i| (i.id, i.endpoint_hash)).collect();
        matcher.observe(&instance_list, &session_list, |id, key| {
            endpoints.get(id).is_some_and(|hash| *hash == key.endpoint)
        });

        let version = shared.eq_version.load(Ordering::Relaxed);
        let eq = shared.eq.lock().map(|eq| eq.clone()).unwrap_or_default();
        written.retain(|id, _| endpoints.contains_key(id));
        for instance in &instances {
            let channel = matcher.session_for(&instance.id).and_then(|key| {
                sessions
                    .iter()
                    .find(|tracked| tracked.key == *key)
                    .and_then(|tracked| tracked.channel)
            });
            let desired = channel.and_then(|channel| eq.get(&channel).copied());
            let stale = written
                .get(&instance.id)
                .is_none_or(|(at, last)| *at != version || *last != desired);
            if stale {
                shared_region.write_params(instance.slot, instance.id, desired.as_ref());
                if let Some(channel) = channel {
                    tracing::debug!(instance = instance.id, ?channel, "audio stream matched");
                }
                written.insert(instance.id, (version, desired));
            }
        }
    }
}

fn refresh_sessions(enumerator: &IMMDeviceEnumerator, game_pid: Option<u32>) -> Vec<Tracked> {
    let mut tracked = Vec::new();
    let Ok(collection) = (unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) })
    else {
        return tracked;
    };
    let count = unsafe { collection.GetCount() }.unwrap_or(0);
    for index in 0..count {
        let Ok(device) = (unsafe { collection.Item(index) }) else {
            continue;
        };
        let Ok(id) = (unsafe { device.GetId() }) else {
            continue;
        };
        let id_string = unsafe { id.to_string() }.unwrap_or_default();
        unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(id.0 as _)) };
        let endpoint = endpoint_hash(&id_string);
        for session in session_meters(&device, game_pid).unwrap_or_default() {
            tracked.push(Tracked {
                key: SessionKey {
                    endpoint,
                    pid: session.pid,
                },
                channel: session.channel,
                session,
            });
        }
    }
    tracked
}
