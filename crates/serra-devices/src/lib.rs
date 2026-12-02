//! Narrow peripheral support for Serra.
//!
//! The Windows backend enumerates standard HID mouse and keyboard collections.
//! Microsoft Basic Optical Mouse v2.0 (`045e:00cb`) is the first named family;
//! it uses the standard mouse collection for input and has no documented HID
//! feature report for changing DPI or polling rate, so those writes deliberately
//! return [`Error::Unsupported`]. This avoids guessing at vendor protocols.

pub mod hidpp;
mod mock;
mod openrgb;

#[cfg(windows)]
mod sidetone;
#[cfg(windows)]
mod windows;

use serde::{Deserialize, Serialize};
use std::fmt;

pub use mock::MockDeviceBackend;
pub use openrgb::{OpenRgbClient, OpenRgbController, DEFAULT_OPENRGB_ADDRESS};
#[cfg(windows)]
pub use windows::WindowsHidBackend;

/// Result type used by device backends.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors returned while discovering or controlling peripherals.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("device {0} was not found")]
    DeviceNotFound(DeviceId),
    #[error("{0}")]
    InvalidValue(String),
    #[error("operation is unsupported: {0}")]
    Unsupported(String),
    #[error("HID error: {0}")]
    Hid(String),
    #[error("OpenRGB protocol error: {0}")]
    OpenRgbProtocol(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Stable identifier used by the UI and profiles.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DeviceId(pub String);

impl DeviceId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceKind {
    Mouse,
    Keyboard,
    Headset,
    Dac,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Connection {
    Wired,
    Wireless,
    Disconnected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Protocol {
    Hid,
    Via,
    OpenRgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightingEffect {
    Static,
    Breathing,
    Wave,
    Off,
}

/// Lighting state. `brightness` is normalized to `0.0..=1.0`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lighting {
    pub enabled: bool,
    pub brightness: f32,
    pub effect: LightingEffect,
}

impl Lighting {
    pub fn validate(&self) -> Result<()> {
        if self.brightness.is_finite() && (0.0..=1.0).contains(&self.brightness) {
            Ok(())
        } else {
            Err(Error::InvalidValue(
                "lighting brightness must be in 0.0..=1.0".into(),
            ))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: DeviceId,
    pub name: String,
    pub vendor: String,
    pub kind: DeviceKind,
    pub connection: Connection,
    pub battery: Option<u8>,
    pub charging: bool,
    pub protocol: Protocol,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dpi: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dpi_stages: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub polling_hz: Option<u32>,
    /// Polling rates the device accepts, highest first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polling_rates: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lighting: Option<Lighting>,
    /// Headset sidetone (hearing your own mic), `0.0..=1.0`, when the headset supports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidetone: Option<f32>,
}

/// Backend seam used by the future Tauri `devices_list`/`devices_update` commands.
pub trait DeviceBackend {
    fn list_devices(&self) -> Result<Vec<Device>>;
    fn set_dpi(&mut self, id: &DeviceId, dpi: u32) -> Result<()>;
    fn set_polling_rate(&mut self, id: &DeviceId, hz: u32) -> Result<()>;
    fn set_lighting(&mut self, id: &DeviceId, lighting: Lighting) -> Result<()>;
    fn read_battery(&self, id: &DeviceId) -> Result<Option<u8>>;
    /// Sets headset sidetone, `0.0..=1.0`.
    fn set_sidetone(&mut self, id: &DeviceId, _level: f32) -> Result<()> {
        Err(Error::Unsupported(format!("{id} has no sidetone control")))
    }
    fn subscribe_device_changes(
        &mut self,
        callback: impl Fn(DeviceId) + Send + 'static,
    ) -> Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_wire_format_matches_typescript_contract() {
        let device = Device {
            id: DeviceId::new("mouse-1"),
            name: "Mouse".into(),
            vendor: "Serra".into(),
            kind: DeviceKind::Mouse,
            connection: Connection::Wired,
            battery: None,
            charging: false,
            protocol: Protocol::Hid,
            dpi: Some(800),
            dpi_stages: Some(vec![400, 800]),
            polling_rates: None,
            polling_hz: Some(1_000),
            sidetone: None,
            lighting: Some(Lighting {
                enabled: true,
                brightness: 0.5,
                effect: LightingEffect::Static,
            }),
        };
        let value = serde_json::to_value(&device).unwrap();
        assert_eq!(value["id"], "mouse-1");
        assert_eq!(value["kind"], "Mouse");
        assert_eq!(value["protocol"], "Hid");
        assert_eq!(value["dpiStages"], serde_json::json!([400, 800]));
        assert_eq!(value["pollingHz"], 1_000);
        assert_eq!(value["lighting"]["effect"], "Static");
        assert_eq!(serde_json::from_value::<Device>(value).unwrap(), device);
    }

    #[test]
    fn optional_controls_are_omitted_but_battery_is_nullable() {
        let device = MockDeviceBackend::default()
            .list_devices()
            .unwrap()
            .into_iter()
            .find(|device| device.kind == DeviceKind::Dac)
            .unwrap();
        let value = serde_json::to_value(device).unwrap();
        assert_eq!(value["battery"], serde_json::Value::Null);
        assert!(value.get("dpi").is_none());
        assert!(value.get("dpiStages").is_none());
        assert!(value.get("pollingHz").is_none());
        assert!(value.get("lighting").is_none());
    }

    #[test]
    fn all_unit_enums_round_trip_as_pascal_case() {
        for (value, expected) in [
            (
                serde_json::to_value(DeviceKind::Keyboard).unwrap(),
                "Keyboard",
            ),
            (
                serde_json::to_value(Connection::Wireless).unwrap(),
                "Wireless",
            ),
            (serde_json::to_value(Protocol::OpenRgb).unwrap(), "OpenRgb"),
            (
                serde_json::to_value(LightingEffect::Breathing).unwrap(),
                "Breathing",
            ),
        ] {
            assert_eq!(value, expected);
        }
    }

    #[test]
    fn lighting_rejects_out_of_range_brightness() {
        assert!(Lighting {
            enabled: true,
            brightness: 1.1,
            effect: LightingEffect::Static,
        }
        .validate()
        .is_err());
    }
}
