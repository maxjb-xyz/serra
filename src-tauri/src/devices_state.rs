//! Peripheral state behind the device IPC commands.

use serde::{Deserialize, Serialize};
use serra_devices::{Device, DeviceBackend, DeviceId, Lighting};
use std::collections::{HashMap, HashSet};

/// Object-safe shell seam over `DeviceBackend`, whose generic subscription method prevents using
/// the crate trait itself as a trait object.
trait DeviceDriver: Send {
    fn list_devices(&self) -> serra_devices::Result<Vec<Device>>;
    fn set_dpi(&mut self, id: &DeviceId, dpi: u32) -> serra_devices::Result<()>;
    fn set_polling_rate(&mut self, id: &DeviceId, hz: u32) -> serra_devices::Result<()>;
    fn set_lighting(&mut self, id: &DeviceId, lighting: Lighting) -> serra_devices::Result<()>;
    fn set_sidetone(&mut self, id: &DeviceId, level: f32) -> serra_devices::Result<()>;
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
    fn set_sidetone(&mut self, id: &DeviceId, level: f32) -> serra_devices::Result<()> {
        DeviceBackend::set_sidetone(self, id, level)
    }
    fn subscribe(
        &mut self,
        callback: Box<dyn Fn(DeviceId) + Send + 'static>,
    ) -> serra_devices::Result<()> {
        self.subscribe_device_changes(callback)
    }
}

/// Writable members of the UI's `Partial<Device>` payload.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevicePatch {
    pub dpi: Option<u32>,
    pub polling_hz: Option<u32>,
    pub lighting: Option<Lighting>,
    pub sidetone: Option<f32>,
}

/// The Devices settings a scene saves: each device's writable controls, by stable id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevicesScene {
    pub devices: Vec<SavedDevice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedDevice {
    pub id: DeviceId,
    pub controls: DevicePatch,
}

pub struct DevicesShell {
    driver: Box<dyn DeviceDriver>,
    remembered: HashMap<DeviceId, DevicePatch>,
    present: HashSet<DeviceId>,
    #[cfg(windows)]
    open_rgb: Option<serra_devices::OpenRgbClient>,
    /// When to try reaching the OpenRGB server again. Serra starts its bundled copy at launch and
    /// the server takes a few seconds to come up, and it may be restarted later.
    #[cfg(windows)]
    open_rgb_retry: std::time::Instant,
}

impl DevicesShell {
    pub fn new(backend: impl DeviceBackend + Send + 'static) -> Self {
        Self {
            driver: Box::new(backend),
            remembered: HashMap::new(),
            present: HashSet::new(),
            #[cfg(windows)]
            open_rgb: serra_devices::OpenRgbClient::connect(serra_devices::DEFAULT_OPENRGB_ADDRESS)
                .ok(),
            #[cfg(windows)]
            open_rgb_retry: std::time::Instant::now(),
        }
    }

    /// Connects to OpenRGB if we aren't connected, at most every few seconds.
    #[cfg(windows)]
    fn ensure_open_rgb(&mut self) {
        let now = std::time::Instant::now();
        if self.open_rgb.is_some() || now < self.open_rgb_retry {
            return;
        }
        self.open_rgb_retry = now + std::time::Duration::from_secs(5);
        self.open_rgb =
            serra_devices::OpenRgbClient::connect(serra_devices::DEFAULT_OPENRGB_ADDRESS).ok();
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
        self.ensure_open_rgb();
        #[cfg(windows)]
        let controllers = match self
            .open_rgb
            .as_mut()
            .map(|client| client.enumerate_controllers())
        {
            Some(Ok(controllers)) => controllers,
            Some(Err(error)) => {
                // The server went away; keep the other devices and reconnect later.
                tracing::warn!("OpenRGB disconnected: {error}");
                self.open_rgb = None;
                Vec::new()
            }
            None => Vec::new(),
        };
        #[cfg(windows)]
        {
            devices.extend(controllers.into_iter().map(|controller| Device {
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
                polling_rates: None,
                polling_hz: None,
                sidetone: None,
                lighting: Some(Lighting {
                    enabled: true,
                    brightness: 1.0,
                    effect: serra_devices::LightingEffect::Static,
                }),
            }));
        }
        devices.sort_by(|left, right| left.id.0.cmp(&right.id.0));
        self.present = devices.iter().map(|device| device.id.clone()).collect();
        Ok(devices)
    }

    /// Refreshes hotplug state and reapplies the last accepted controls to devices that returned
    /// with the same stable id.
    pub fn refresh_and_rebind(&mut self) -> serra_devices::Result<Vec<Device>> {
        let previous = self.present.clone();
        self.list()?;
        let returned: Vec<_> = self.present.difference(&previous).cloned().collect();
        for id in returned {
            if let Some(patch) = self.remembered.get(&id).cloned() {
                self.apply_patch(&id, &patch)?;
            }
        }
        self.list()
    }

    pub fn update(
        &mut self,
        id: DeviceId,
        patch: DevicePatch,
    ) -> serra_devices::Result<Vec<Device>> {
        self.apply_patch(&id, &patch)?;
        self.remembered
            .entry(id)
            .and_modify(|saved| merge_patch(saved, &patch))
            .or_insert(patch);
        self.list()
    }

    /// Reads every connected device's controls. OpenRGB can't report lighting back, so lighting is
    /// only saved once Serra has set it.
    pub fn scene_snapshot(&mut self) -> serra_devices::Result<DevicesScene> {
        let devices = self.list()?;
        Ok(DevicesScene {
            devices: devices
                .into_iter()
                .map(|device| {
                    let remembered = self.remembered.get(&device.id);
                    let lighting = if device.protocol == serra_devices::Protocol::OpenRgb {
                        remembered.and_then(|patch| patch.lighting.clone())
                    } else {
                        device.lighting
                    };
                    SavedDevice {
                        controls: DevicePatch {
                            dpi: device.dpi,
                            polling_hz: device.polling_hz,
                            lighting,
                            sidetone: device.sidetone,
                        },
                        id: device.id,
                    }
                })
                .collect(),
        })
    }

    /// Applies saved controls to the devices that are connected now. Devices that aren't are
    /// remembered and get the controls when they reconnect.
    pub fn restore_scene(&mut self, scene: &DevicesScene) -> serra_devices::Result<Vec<Device>> {
        self.list()?;
        for saved in &scene.devices {
            if self.present.contains(&saved.id) {
                self.apply_patch(&saved.id, &saved.controls)?;
            }
            self.remembered
                .entry(saved.id.clone())
                .and_modify(|current| merge_patch(current, &saved.controls))
                .or_insert_with(|| saved.controls.clone());
        }
        self.list()
    }

    fn apply_patch(&mut self, id: &DeviceId, patch: &DevicePatch) -> serra_devices::Result<()> {
        if let Some(dpi) = patch.dpi {
            self.driver.set_dpi(id, dpi)?;
        }
        if let Some(hz) = patch.polling_hz {
            self.driver.set_polling_rate(id, hz)?;
        }
        if let Some(level) = patch.sidetone {
            self.driver.set_sidetone(id, level)?;
        }
        if let Some(lighting) = patch.lighting.clone() {
            #[cfg(windows)]
            if let Some(controller_id) = open_rgb_id(id) {
                let client = self.open_rgb.as_mut().ok_or_else(|| {
                    serra_devices::Error::Unsupported("OpenRGB server is unavailable".into())
                })?;
                client.set_lighting(controller_id, &lighting)?;
            } else {
                self.driver.set_lighting(id, lighting)?;
            }
            #[cfg(not(windows))]
            self.driver.set_lighting(id, lighting)?;
        }
        Ok(())
    }
}

fn merge_patch(saved: &mut DevicePatch, update: &DevicePatch) {
    if update.dpi.is_some() {
        saved.dpi = update.dpi;
    }
    if update.polling_hz.is_some() {
        saved.polling_hz = update.polling_hz;
    }
    if update.lighting.is_some() {
        saved.lighting = update.lighting.clone();
    }
    if update.sidetone.is_some() {
        saved.sidetone = update.sidetone;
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
    #[cfg(not(windows))]
    use std::sync::{Arc, Mutex};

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

    #[cfg(not(windows))]
    #[test]
    fn reconnect_reapplies_remembered_controls() {
        let device = Device {
            id: DeviceId::new("stable-mouse"),
            name: "Mouse".into(),
            vendor: "Serra".into(),
            kind: serra_devices::DeviceKind::Mouse,
            connection: serra_devices::Connection::Wired,
            battery: None,
            charging: false,
            protocol: serra_devices::Protocol::Hid,
            dpi: Some(800),
            dpi_stages: None,
            polling_rates: None,
            polling_hz: Some(1_000),
            sidetone: None,
            lighting: None,
        };
        let present = Arc::new(Mutex::new(Some(device)));
        let writes = Arc::new(Mutex::new(Vec::new()));
        let driver = ReplayDriver {
            present: Arc::clone(&present),
            writes: Arc::clone(&writes),
        };
        let mut shell = DevicesShell {
            driver: Box::new(driver),
            remembered: HashMap::new(),
            present: HashSet::new(),
        };
        shell.list().unwrap();
        shell
            .update(
                DeviceId::new("stable-mouse"),
                DevicePatch {
                    dpi: Some(1_600),
                    ..DevicePatch::default()
                },
            )
            .unwrap();
        *present.lock().unwrap() = None;
        shell.refresh_and_rebind().unwrap();
        writes.lock().unwrap().clear();
        *present.lock().unwrap() = Some(Device {
            id: DeviceId::new("stable-mouse"),
            name: "Mouse".into(),
            vendor: "Serra".into(),
            kind: serra_devices::DeviceKind::Mouse,
            connection: serra_devices::Connection::Wired,
            battery: None,
            charging: false,
            protocol: serra_devices::Protocol::Hid,
            dpi: Some(800),
            dpi_stages: None,
            polling_rates: None,
            polling_hz: Some(1_000),
            sidetone: None,
            lighting: None,
        });
        shell.refresh_and_rebind().unwrap();
        assert_eq!(
            *writes.lock().unwrap(),
            vec![(DeviceId::new("stable-mouse"), 1_600)]
        );
    }

    #[cfg(not(windows))]
    struct ReplayDriver {
        present: Arc<Mutex<Option<Device>>>,
        writes: Arc<Mutex<Vec<(DeviceId, u32)>>>,
    }

    #[cfg(not(windows))]
    impl DeviceDriver for ReplayDriver {
        fn list_devices(&self) -> serra_devices::Result<Vec<Device>> {
            Ok(self.present.lock().unwrap().clone().into_iter().collect())
        }
        fn set_dpi(&mut self, id: &DeviceId, dpi: u32) -> serra_devices::Result<()> {
            self.writes.lock().unwrap().push((id.clone(), dpi));
            Ok(())
        }
        fn set_polling_rate(&mut self, _id: &DeviceId, _hz: u32) -> serra_devices::Result<()> {
            Ok(())
        }
        fn set_lighting(
            &mut self,
            _id: &DeviceId,
            _lighting: Lighting,
        ) -> serra_devices::Result<()> {
            Ok(())
        }
        fn set_sidetone(&mut self, _id: &DeviceId, _level: f32) -> serra_devices::Result<()> {
            Ok(())
        }
        fn subscribe(
            &mut self,
            _callback: Box<dyn Fn(DeviceId) + Send + 'static>,
        ) -> serra_devices::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn scene_snapshot_restores_controls() {
        let mut shell = DevicesShell::new(serra_devices::MockDeviceBackend::default());
        let mouse = DeviceId::new("mock-mouse");
        shell
            .update(
                mouse.clone(),
                DevicePatch {
                    dpi: Some(3_200),
                    ..DevicePatch::default()
                },
            )
            .unwrap();
        let saved = shell.scene_snapshot().unwrap();
        let value = serde_json::to_value(&saved).unwrap();
        let saved: DevicesScene = serde_json::from_value(value).unwrap();
        shell
            .update(
                mouse.clone(),
                DevicePatch {
                    dpi: Some(800),
                    ..DevicePatch::default()
                },
            )
            .unwrap();
        let devices = shell.restore_scene(&saved).unwrap();
        let dpi = devices
            .iter()
            .find(|device| device.id == mouse)
            .unwrap()
            .dpi;
        assert_eq!(dpi, Some(3_200));
    }
}
