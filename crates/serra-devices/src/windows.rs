use crate::{
    Connection, Device, DeviceBackend, DeviceId, DeviceKind, Error, Lighting, Protocol, Result,
};
use hidapi::{DeviceInfo, HidApi};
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
        api.device_list().filter_map(device_from_info).collect()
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

    fn set_dpi(&mut self, id: &DeviceId, _dpi: u32) -> Result<()> {
        self.ensure_present(id)?;
        Err(Error::Unsupported(
            "standard HID mouse reports do not define a DPI write".into(),
        ))
    }

    fn set_polling_rate(&mut self, id: &DeviceId, _hz: u32) -> Result<()> {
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

    fn read_battery(&self, id: &DeviceId) -> Result<Option<u8>> {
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
        polling_hz: None,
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
