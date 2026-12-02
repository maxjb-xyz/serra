use crate::hidpp::{
    HidppDevice, Transport, DIRECT_INDEX, G502_FAMILY, HIDPP_LONG_USAGE, HIDPP_USAGE_PAGE,
    LOGITECH_VENDOR_ID, RECEIVER_PRODUCT_IDS, REPORT_LEN,
};
use crate::{
    Connection, Device, DeviceBackend, DeviceId, DeviceKind, Error, Lighting, Protocol, Result,
};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::collections::HashSet;
use std::thread;
use std::time::Duration;

const GENERIC_DESKTOP_PAGE: u16 = 0x01;
const MOUSE_USAGE: u16 = 0x02;
const KEYBOARD_USAGE: u16 = 0x06;
const MICROSOFT_VENDOR_ID: u16 = 0x045e;
const BASIC_OPTICAL_MOUSE_V2_PRODUCT_ID: u16 = 0x00cb;

/// Real Windows HID enumeration backend.
pub struct WindowsHidBackend {
    api: HidApi,
}

impl WindowsHidBackend {
    pub fn new() -> Result<Self> {
        Ok(Self {
            api: HidApi::new().map_err(hid_error)?,
        })
    }

    fn enumerate(api: &HidApi) -> Vec<Device> {
        let logitech = logitech_devices(api);
        // Logitech mice are listed once, through HID++, instead of as generic HID collections.
        let handled: HashSet<(u16, u16)> = logitech.iter().map(|(_, vid_pid)| *vid_pid).collect();
        let mut devices: Vec<Device> = logitech.into_iter().map(|(device, _)| device).collect();
        devices.extend(crate::sidetone::headsets());
        devices.extend(
            api.device_list()
                .filter(|info| !handled.contains(&(info.vendor_id(), info.product_id())))
                .filter_map(device_from_info),
        );
        devices
    }

    fn ensure_present(&self, id: &DeviceId) -> Result<()> {
        if Self::enumerate(&self.api)
            .iter()
            .any(|device| &device.id == id)
        {
            Ok(())
        } else {
            Err(Error::DeviceNotFound(id.clone()))
        }
    }
}

impl DeviceBackend for WindowsHidBackend {
    fn list_devices(&self) -> Result<Vec<Device>> {
        Ok(Self::enumerate(&self.api))
    }

    fn set_dpi(&mut self, id: &DeviceId, dpi: u32) -> Result<()> {
        if let Some(mut device) = open_hidpp(&self.api, id)? {
            device.set_dpi(dpi)?;
            return Ok(());
        }
        self.ensure_present(id)?;
        Err(Error::Unsupported(
            "standard HID mouse reports do not define a DPI write".into(),
        ))
    }

    fn set_polling_rate(&mut self, id: &DeviceId, hz: u32) -> Result<()> {
        if let Some(mut device) = open_hidpp(&self.api, id)? {
            device.set_report_rate(hz)?;
            return Ok(());
        }
        self.ensure_present(id)?;
        Err(Error::Unsupported(
            "USB HID polling is selected by the endpoint descriptor, not a standard feature report"
                .into(),
        ))
    }

    fn set_lighting(&mut self, id: &DeviceId, _lighting: Lighting) -> Result<()> {
        self.ensure_present(id)?;
        Err(Error::Unsupported(
            "generic HID mouse/keyboard lighting has no standard output report; use OpenRGB".into(),
        ))
    }

    fn set_sidetone(&mut self, id: &DeviceId, level: f32) -> Result<()> {
        if crate::sidetone::set_sidetone(id, level)? {
            Ok(())
        } else {
            Err(Error::Unsupported(format!("{id} has no sidetone control")))
        }
    }

    fn read_battery(&self, id: &DeviceId) -> Result<Option<u8>> {
        if let Some(mut device) = open_hidpp(&self.api, id)? {
            return Ok(device.battery()?.map(|battery| battery.percent));
        }
        self.ensure_present(id)?;
        // Battery System usages are not guaranteed to appear on the mouse/keyboard
        // top-level collection. Family-specific parsers can extend this seam.
        Ok(None)
    }

    fn subscribe_device_changes(
        &mut self,
        callback: impl Fn(DeviceId) + Send + 'static,
    ) -> Result<()> {
        let mut known: HashSet<_> = Self::enumerate(&self.api)
            .into_iter()
            .map(|device| device.id)
            .collect();
        thread::Builder::new()
            .name("serra-hid-hotplug".into())
            .spawn(move || loop {
                thread::sleep(Duration::from_secs(2));
                let Ok(api) = HidApi::new() else {
                    continue;
                };
                let current: HashSet<_> = WindowsHidBackend::enumerate(&api)
                    .into_iter()
                    .map(|device| device.id)
                    .collect();
                for id in known.symmetric_difference(&current) {
                    callback(id.clone());
                }
                known = current;
            })?;
        Ok(())
    }
}

fn device_from_info(info: &DeviceInfo) -> Option<Device> {
    if info.usage_page() != GENERIC_DESKTOP_PAGE {
        return None;
    }
    let kind = match info.usage() {
        MOUSE_USAGE => DeviceKind::Mouse,
        KEYBOARD_USAGE => DeviceKind::Keyboard,
        _ => return None,
    };
    let known_basic_mouse = info.vendor_id() == MICROSOFT_VENDOR_ID
        && info.product_id() == BASIC_OPTICAL_MOUSE_V2_PRODUCT_ID;
    let name = if known_basic_mouse {
        "Microsoft Basic Optical Mouse v2.0".into()
    } else {
        info.product_string()
            .unwrap_or(match kind {
                DeviceKind::Mouse => "Generic HID Mouse",
                DeviceKind::Keyboard => "Generic HID Keyboard",
                _ => unreachable!("filtered above"),
            })
            .to_owned()
    };
    let path_key = info.path().to_string_lossy();
    Some(Device {
        id: DeviceId::new(format!(
            "hid:{:04x}:{:04x}:{}",
            info.vendor_id(),
            info.product_id(),
            stable_hash(path_key.as_bytes())
        )),
        name,
        vendor: info.manufacturer_string().unwrap_or("Unknown").to_owned(),
        kind,
        connection: Connection::Wired,
        battery: None,
        charging: false,
        protocol: Protocol::Hid,
        dpi: None,
        dpi_stages: None,
        polling_rates: None,
        polling_hz: None,
        sidetone: None,
        lighting: None,
    })
}

fn stable_hash(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

fn hid_error(error: hidapi::HidError) -> Error {
    Error::Hid(error.to_string())
}

// ───────────────────────────── Logitech HID++ ─────────────────────────────

/// A HID++ long-report collection opened through hidapi.
struct HidTransport(HidDevice);

impl Transport for HidTransport {
    fn write(&mut self, report: &[u8; REPORT_LEN]) -> Result<()> {
        self.0.write(report).map_err(hid_error)?;
        Ok(())
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<[u8; REPORT_LEN]>> {
        let mut buffer = [0u8; REPORT_LEN];
        let millis = i32::try_from(timeout.as_millis())
            .unwrap_or(i32::MAX)
            .max(1);
        let read = self
            .0
            .read_timeout(&mut buffer, millis)
            .map_err(hid_error)?;
        Ok((read > 0).then_some(buffer))
    }
}

/// Stable id for a HID++ device: vendor, product (of the collection it's reached through) and
/// its index on that collection.
fn hidpp_id(vendor: u16, product: u16, index: u8) -> DeviceId {
    DeviceId::new(format!("hidpp:{vendor:04x}:{product:04x}:{index:02x}"))
}

fn parse_hidpp_id(id: &DeviceId) -> Option<(u16, u16, u8)> {
    let mut parts = id.0.strip_prefix("hidpp:")?.split(':');
    let vendor = u16::from_str_radix(parts.next()?, 16).ok()?;
    let product = u16::from_str_radix(parts.next()?, 16).ok()?;
    let index = u8::from_str_radix(parts.next()?, 16).ok()?;
    Some((vendor, product, index))
}

fn hidpp_collections(api: &HidApi) -> impl Iterator<Item = &DeviceInfo> {
    api.device_list().filter(|info| {
        info.vendor_id() == LOGITECH_VENDOR_ID
            && info.usage_page() == HIDPP_USAGE_PAGE
            && info.usage() == HIDPP_LONG_USAGE
    })
}

fn open_at(api: &HidApi, info: &DeviceInfo, index: u8) -> Option<HidppDevice<HidTransport>> {
    let handle = api.open_path(info.path()).ok()?;
    Some(HidppDevice::new(HidTransport(handle), index))
}

fn open_hidpp(api: &HidApi, id: &DeviceId) -> Result<Option<HidppDevice<HidTransport>>> {
    let Some((vendor, product, index)) = parse_hidpp_id(id) else {
        return Ok(None);
    };
    let info = hidpp_collections(api)
        .find(|info| info.vendor_id() == vendor && info.product_id() == product)
        .ok_or_else(|| Error::DeviceNotFound(id.clone()))?;
    open_at(api, info, index)
        .map(Some)
        .ok_or_else(|| Error::DeviceNotFound(id.clone()))
}

/// Preset DPI stages offered in the UI, limited to what the sensor supports.
const STAGE_LADDER: [u32; 5] = [400, 800, 1_600, 3_200, 6_400];

fn logitech_devices(api: &HidApi) -> Vec<(Device, (u16, u16))> {
    let mut out = Vec::new();
    for info in hidpp_collections(api) {
        let product = info.product_id();
        let indices: Vec<u8> = if RECEIVER_PRODUCT_IDS.contains(&product) {
            (1..=6).collect()
        } else {
            vec![DIRECT_INDEX]
        };
        let wireless = RECEIVER_PRODUCT_IDS.contains(&product);
        for index in indices {
            let Some(mut device) = open_at(api, info, index) else {
                continue;
            };
            // Protocol 2.0+ only; a missing device or HID++ 1.0 answers with an error.
            if !device.ping().is_ok_and(|major| major >= 2) {
                continue;
            }
            let fallback_name = G502_FAMILY
                .iter()
                .find(|(pid, _)| *pid == product)
                .map_or("Logitech mouse", |(_, name)| name);
            let name = device
                .name()
                .ok()
                .flatten()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| fallback_name.to_owned());
            let dpi_list = device.dpi_list().unwrap_or_default();
            let dpi = device.dpi().ok();
            let kind = if dpi.is_some() || !dpi_list.is_empty() {
                DeviceKind::Mouse
            } else {
                DeviceKind::Keyboard
            };
            let stages: Vec<u32> = STAGE_LADDER
                .iter()
                .copied()
                .filter(|stage| dpi_list.contains(stage))
                .collect();
            let battery = device.battery().ok().flatten();
            out.push((
                Device {
                    id: hidpp_id(info.vendor_id(), product, index),
                    name,
                    vendor: "Logitech".into(),
                    kind,
                    connection: if wireless {
                        Connection::Wireless
                    } else {
                        Connection::Wired
                    },
                    battery: battery.map(|b| b.percent),
                    charging: battery.is_some_and(|b| b.charging),
                    protocol: Protocol::Hid,
                    dpi,
                    dpi_stages: (!stages.is_empty()).then_some(stages),
                    polling_rates: device.report_rates().ok().filter(|rates| !rates.is_empty()),
                    polling_hz: device.report_rate().ok(),
                    sidetone: None,
                    lighting: None,
                },
                (info.vendor_id(), product),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidpp_ids_round_trip() {
        let id = hidpp_id(0x046d, 0xc539, 1);
        assert_eq!(parse_hidpp_id(&id), Some((0x046d, 0xc539, 1)));
        assert_eq!(parse_hidpp_id(&DeviceId::new("hid:046d:c08b:x")), None);
    }
}
