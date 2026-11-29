//! Peripheral state behind the device IPC commands.

use serde::Deserialize;
use serra_devices::{Device, DeviceBackend, DeviceId, Lighting};

/// Object-safe shell seam over `DeviceBackend`, whose generic subscription method prevents using
/// the crate trait itself as a trait object.
trait DeviceDriver: Send {
    fn list_devices(&self) -> serra_devices::Result<Vec<Device>>;
    fn set_dpi(&mut self, id: &DeviceId, dpi: u32) -> serra_devices::Result<()>;
    fn set_polling_rate(&mut self, id: &DeviceId, hz: u32) -> serra_devices::Result<()>;
    fn set_lighting(&mut self, id: &DeviceId, lighting: Lighting) -> serra_devices::Result<()>;
    fn subscribe(
        &mut self,
        callback: Box<dyn Fn(DeviceId) + Send + 'static>,
    ) -> serra_devices::Result<()>;
}

impl<T: DeviceBackend + Send> DeviceDriver for T {
    fn list_devices(&self) -> serra_devices::Result<Vec<Device>> {
        DeviceBackend::list_devices(self)
    }
    fn set_dpi(&mut self, id: &DeviceId, dpi: u32) -> serra_devices::Result<()> {
        DeviceBackend::set_dpi(self, id, dpi)
    }
    fn set_polling_rate(&mut self, id: &DeviceId, hz: u32) -> serra_devices::Result<()> {
        DeviceBackend::set_polling_rate(self, id, hz)
    }
    fn set_lighting(&mut self, id: &DeviceId, lighting: Lighting) -> serra_devices::Result<()> {
        DeviceBackend::set_lighting(self, id, lighting)
    }
    fn subscribe(
        &mut self,
        callback: Box<dyn Fn(DeviceId) + Send + 'static>,
    ) -> serra_devices::Result<()> {
        self.subscribe_device_changes(callback)
    }
}

/// Writable members of the UI's `Partial<Device>` payload.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevicePatch {
    pub dpi: Option<u32>,
    pub polling_hz: Option<u32>,
    pub lighting: Option<Lighting>,
}

pub struct DevicesShell {
    driver: Box<dyn DeviceDriver>,
    #[cfg(windows)]
    open_rgb: Option<serra_devices::OpenRgbClient>,
}

impl DevicesShell {
    pub fn new(backend: impl DeviceBackend + Send + 'static) -> Self {
        Self {
            driver: Box::new(backend),
            #[cfg(windows)]
            open_rgb: serra_devices::OpenRgbClient::connect(serra_devices::DEFAULT_OPENRGB_ADDRESS)
                .ok(),
        }
    }

    pub fn subscribe(
        &mut self,
        callback: impl Fn(DeviceId) + Send + 'static,
    ) -> serra_devices::Result<()> {
        self.driver.subscribe(Box::new(callback))
    }

    pub fn list(&mut self) -> serra_devices::Result<Vec<Device>> {
        let mut devices = self.driver.list_devices()?;
        #[cfg(windows)]
        if let Some(client) = &mut self.open_rgb {
            devices.extend(
                client
                    .enumerate_controllers()?
                    .into_iter()
                    .map(|controller| Device {
                        id: DeviceId::new(format!("openrgb:{}", controller.id)),
                        name: controller.name,
                        vendor: controller.vendor,
                        kind: open_rgb_kind(controller.device_type),
                        connection: serra_devices::Connection::Wired,
                        battery: None,
                        charging: false,
                        protocol: serra_devices::Protocol::OpenRgb,
                        dpi: None,
                        dpi_stages: None,
                        polling_hz: None,
                        lighting: Some(Lighting {
                            enabled: true,
                            brightness: 1.0,
                            effect: serra_devices::LightingEffect::Static,
                        }),
                    }),
            );
        }
        devices.sort_by(|left, right| left.id.0.cmp(&right.id.0));
        Ok(devices)
    }

    pub fn update(
        &mut self,
        id: DeviceId,
        patch: DevicePatch,
    ) -> serra_devices::Result<Vec<Device>> {
        if let Some(dpi) = patch.dpi {
            self.driver.set_dpi(&id, dpi)?;
        }
        if let Some(hz) = patch.polling_hz {
            self.driver.set_polling_rate(&id, hz)?;
        }
        if let Some(lighting) = patch.lighting {
            #[cfg(windows)]
            if let Some(controller_id) = open_rgb_id(&id) {
                let client = self.open_rgb.as_mut().ok_or_else(|| {
                    serra_devices::Error::Unsupported("OpenRGB server is unavailable".into())
                })?;
                client.set_lighting(controller_id, &lighting)?;
            } else {
                self.driver.set_lighting(&id, lighting)?;
            }
            #[cfg(not(windows))]
            self.driver.set_lighting(&id, lighting)?;
        }
        self.list()
    }
}

#[cfg(windows)]
fn open_rgb_id(id: &DeviceId) -> Option<u32> {
    id.0.strip_prefix("openrgb:")?.parse().ok()
}

#[cfg(windows)]
fn open_rgb_kind(device_type: u32) -> serra_devices::DeviceKind {
    // OpenRGB's SDK device type values: motherboard=0, DRAM=1, GPU=2, cooler=3,
    // LED strip=4, keyboard=5, mouse=6, mouse mat=7, headset=8, headset stand=9.
    match device_type {
        5 => serra_devices::DeviceKind::Keyboard,
        6 | 7 => serra_devices::DeviceKind::Mouse,
        8 | 9 => serra_devices::DeviceKind::Headset,
        _ => serra_devices::DeviceKind::Dac,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_returns_the_backend_accepted_state() {
        let mut shell = DevicesShell::new(serra_devices::MockDeviceBackend::default());
        let devices = shell
            .update(
                DeviceId::new("mock-mouse"),
                DevicePatch {
                    dpi: Some(1_600),
                    polling_hz: Some(500),
                    ..DevicePatch::default()
                },
            )
            .unwrap();
        let mouse = devices
            .iter()
            .find(|device| device.id == DeviceId::new("mock-mouse"))
            .unwrap();
        assert_eq!(mouse.dpi, Some(1_600));
        assert_eq!(mouse.polling_hz, Some(500));
    }
}
