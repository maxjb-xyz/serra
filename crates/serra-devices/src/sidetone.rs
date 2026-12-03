//! Sidetone ("hear yourself") for USB headsets, through Windows' standard audio topology.
//!
//! USB Audio Class headsets that support sidetone (the Razer BlackShark V2's USB sound card,
//! HyperX Cloud and most others) mix the microphone into the headphone path in hardware, behind a
//! standard feature unit. Windows exposes it as the "Microphone" slider on the playback device's
//! Levels tab. We find that control by walking the playback device's topology, so no vendor
//! protocol or vendor software is needed, and the sidetone itself adds zero latency because the
//! headset does the mixing.

use crate::{Connection, Device, DeviceId, DeviceKind, Error, Protocol, Result};
use std::collections::HashSet;
use windows::core::{Interface, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    eRender, IAudioMute, IAudioVolumeLevel, IConnector, IDeviceTopology, IMMDevice,
    IMMDeviceEnumerator, IPart, IPartsList, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};

/// Upper bound on parts visited per device, against malformed (cyclic) topologies.
const MAX_PARTS: usize = 128;

/// A headset's sidetone control.
struct Sidetone {
    volume: IAudioVolumeLevel,
    mute: Option<IAudioMute>,
    min_db: f32,
    max_db: f32,
}

impl Sidetone {
    fn level(&self) -> Option<f32> {
        if self
            .mute
            .as_ref()
            .and_then(|mute| unsafe { mute.GetMute() }.ok())
            .is_some_and(|muted| muted.as_bool())
        {
            return Some(0.0);
        }
        let db = unsafe { self.volume.GetLevel(0) }.ok()?;
        let span = (self.max_db - self.min_db).max(0.01);
        Some(((db - self.min_db) / span).clamp(0.0, 1.0))
    }

    fn set_level(&self, level: f32) -> Result<()> {
        let level = level.clamp(0.0, 1.0);
        let db = self.min_db + level * (self.max_db - self.min_db);
        unsafe {
            self.volume
                .SetLevelUniform(db, None)
                .map_err(|error| Error::Hid(format!("set sidetone level: {error}")))?;
            if let Some(mute) = &self.mute {
                mute.SetMute(level <= 0.001, None)
                    .map_err(|error| Error::Hid(format!("set sidetone mute: {error}")))?;
            }
        }
        Ok(())
    }
}

fn com_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn take_string(text: PWSTR) -> String {
    let value = unsafe { text.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(text.0 as _)) };
    value
}

fn parts(list: windows::core::Result<IPartsList>) -> Vec<IPart> {
    let Ok(list) = list else { return Vec::new() };
    let count = unsafe { list.GetCount() }.unwrap_or(0);
    (0..count)
        .filter_map(|index| unsafe { list.GetPart(index) }.ok())
        .collect()
}

fn part_key(part: &IPart) -> Option<String> {
    unsafe { part.GetGlobalId() }.ok().map(take_string)
}

fn activate<T: Interface>(part: &IPart) -> Option<T> {
    let mut raw = std::ptr::null_mut();
    unsafe {
        part.Activate(CLSCTX_ALL.0, &T::IID, Some(&mut raw)).ok()?;
        Some(T::from_raw(raw))
    }
}

/// Collects every part reachable from `start` by repeatedly following `next`.
fn reach(start: Vec<IPart>, next: impl Fn(&IPart) -> Vec<IPart>) -> Vec<IPart> {
    let mut seen = HashSet::new();
    let mut queue = start;
    let mut out = Vec::new();
    while let Some(part) = queue.pop() {
        if out.len() >= MAX_PARTS {
            break;
        }
        let Some(key) = part_key(&part) else { continue };
        if !seen.insert(key) {
            continue;
        }
        queue.extend(next(&part));
        out.push(part);
    }
    out
}

fn is_mic_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.contains("mic") || name.contains("sidetone") || name.contains("side tone")
}

/// Finds the playback device's mic-to-headphone control, if it has one.
fn find_sidetone(device: &IMMDevice) -> Option<Sidetone> {
    let topology: IDeviceTopology = unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;
    let connector: IConnector = unsafe { topology.GetConnector(0) }.ok()?;
    let hardware: IPart = unsafe { connector.GetConnectedTo() }.ok()?.cast().ok()?;
    // Everything downstream of where the playback stream enters the hardware (the mixer and
    // the headphone output), then everything feeding into those (including the mic branch).
    let downstream = reach(vec![hardware], |part| {
        parts(unsafe { part.EnumPartsOutgoing() })
    });
    let upstream = reach(downstream, |part| {
        parts(unsafe { part.EnumPartsIncoming() })
    });
    upstream.into_iter().find_map(|part| {
        let name = unsafe { part.GetName() }.ok().map(take_string)?;
        if !is_mic_name(&name) {
            return None;
        }
        let volume: IAudioVolumeLevel = activate(&part)?;
        let (mut min_db, mut max_db, mut step) = (0.0, 0.0, 0.0);
        unsafe { volume.GetLevelRange(0, &mut min_db, &mut max_db, &mut step) }.ok()?;
        Some(Sidetone {
            volume,
            mute: activate(&part),
            min_db,
            max_db,
        })
    })
}

fn endpoint_id(device: &IMMDevice) -> Option<String> {
    unsafe { device.GetId() }.ok().map(take_string)
}

fn friendly_name(device: &IMMDevice) -> String {
    unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .and_then(|value| PropVariantToStringAlloc(&value))
            .map(take_string)
            .unwrap_or_else(|_| "Headset".into())
    }
}

fn headset_id(endpoint: &str) -> DeviceId {
    let hash = endpoint.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
    DeviceId::new(format!("audio:{hash:016x}"))
}

fn render_devices() -> Vec<IMMDevice> {
    com_init();
    let Ok(enumerator) = (unsafe {
        CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }) else {
        return Vec::new();
    };
    let Ok(collection) = (unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) })
    else {
        return Vec::new();
    };
    let count = unsafe { collection.GetCount() }.unwrap_or(0);
    (0..count)
        .filter_map(|index| unsafe { collection.Item(index) }.ok())
        .collect()
}

/// Headsets whose sidetone Serra can control.
pub fn headsets() -> Vec<Device> {
    render_devices()
        .into_iter()
        .filter_map(|device| {
            let sidetone = find_sidetone(&device)?;
            let endpoint = endpoint_id(&device)?;
            let name = friendly_name(&device);
            let vendor = if name.to_ascii_lowercase().contains("razer") {
                "Razer"
            } else if name.to_ascii_lowercase().contains("hyperx") {
                "HyperX"
            } else {
                "USB audio"
            };
            Some(Device {
                id: headset_id(&endpoint),
                name,
                vendor: vendor.into(),
                kind: DeviceKind::Headset,
                connection: Connection::Wired,
                battery: None,
                charging: false,
                protocol: Protocol::Hid,
                dpi: None,
                dpi_stages: None,
                polling_rates: None,
                polling_hz: None,
                lighting: None,
                sidetone: sidetone.level(),
            })
        })
        .collect()
}

/// Sets a headset's sidetone (0 = off, 1 = loudest). Returns `Ok(false)` if `id` isn't one of
/// ours, so callers can try other backends.
pub fn set_sidetone(id: &DeviceId, level: f32) -> Result<bool> {
    if !id.0.starts_with("audio:") {
        return Ok(false);
    }
    for device in render_devices() {
        let Some(endpoint) = endpoint_id(&device) else {
            continue;
        };
        if headset_id(&endpoint) != *id {
            continue;
        }
        let sidetone = find_sidetone(&device)
            .ok_or_else(|| Error::Unsupported("this headset has no sidetone control".into()))?;
        sidetone.set_level(level)?;
        return Ok(true);
    }
    Err(Error::DeviceNotFound(id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_mic_branches_by_name() {
        assert!(is_mic_name("Microphone"));
        assert!(is_mic_name("Mic Monitoring"));
        assert!(is_mic_name("Sidetone"));
        assert!(!is_mic_name("Speakers"));
        assert_eq!(headset_id("{0.0.0}.{a}"), headset_id("{0.0.0}.{a}"));
    }
}
