use crate::{
    Connection, Device, DeviceBackend, DeviceId, DeviceKind, Error, Lighting, LightingEffect,
    Protocol, Result,
};
use std::collections::HashMap;

/// Deterministic in-memory backend for development and tests on every platform.
pub struct MockDeviceBackend {
    devices: HashMap<DeviceId, Device>,
    subscribers: Vec<Box<dyn Fn(DeviceId) + Send>>,
}

impl Default for MockDeviceBackend {
    fn default() -> Self {
        let devices = [
            Device {
                id: DeviceId::new("mock-mouse"),
                name: "Mock Mouse".into(),
                vendor: "Serra".into(),
                kind: DeviceKind::Mouse,
                connection: Connection::Wired,
                battery: None,
                charging: false,
                protocol: Protocol::Hid,
                dpi: Some(800),
                dpi_stages: Some(vec![400, 800, 1_600]),
                polling_rates: None,
                polling_hz: Some(1_000),
                sidetone: None,
                lighting: Some(default_lighting()),
            },
            Device {
                id: DeviceId::new("mock-keyboard"),
                name: "Mock Keyboard".into(),
                vendor: "Serra".into(),
                kind: DeviceKind::Keyboard,
                connection: Connection::Wired,
                battery: None,
                charging: false,
                protocol: Protocol::Via,
                dpi: None,
                dpi_stages: None,
                polling_rates: None,
                polling_hz: Some(1_000),
                sidetone: None,
                lighting: Some(default_lighting()),
            },
            Device {
                id: DeviceId::new("mock-headset"),
                name: "Mock Wireless Headset".into(),
                vendor: "Serra".into(),
                kind: DeviceKind::Headset,
                connection: Connection::Wireless,
                battery: Some(72),
                charging: false,
                protocol: Protocol::Hid,
                dpi: None,
                dpi_stages: None,
                polling_rates: None,
                polling_hz: None,
                sidetone: None,
                lighting: Some(default_lighting()),
            },
            Device {
                id: DeviceId::new("mock-dac"),
                name: "Mock DAC".into(),
                vendor: "Serra".into(),
                kind: DeviceKind::Dac,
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
            },
        ];
        Self {
            devices: devices.into_iter().map(|d| (d.id.clone(), d)).collect(),
            subscribers: Vec::new(),
        }
    }
}

fn default_lighting() -> Lighting {
    Lighting {
        enabled: true,
        brightness: 0.75,
        effect: LightingEffect::Static,
    }
}

impl MockDeviceBackend {
    fn device_mut(&mut self, id: &DeviceId) -> Result<&mut Device> {
        self.devices
            .get_mut(id)
            .ok_or_else(|| Error::DeviceNotFound(id.clone()))
    }

    fn notify(&self, id: &DeviceId) {
        for callback in &self.subscribers {
            callback(id.clone());
        }
    }
}

impl DeviceBackend for MockDeviceBackend {
    fn list_devices(&self) -> Result<Vec<Device>> {
        let mut devices: Vec<_> = self.devices.values().cloned().collect();
        devices.sort_by(|a, b| a.id.0.cmp(&b.id.0));
        Ok(devices)
    }

    fn set_dpi(&mut self, id: &DeviceId, dpi: u32) -> Result<()> {
        if dpi == 0 {
            return Err(Error::InvalidValue("DPI must be greater than zero".into()));
        }
        self.device_mut(id)?.dpi = Some(dpi);
        self.notify(id);
        Ok(())
    }

    fn set_polling_rate(&mut self, id: &DeviceId, hz: u32) -> Result<()> {
        if hz == 0 {
            return Err(Error::InvalidValue(
                "polling rate must be greater than zero".into(),
            ));
        }
        self.device_mut(id)?.polling_hz = Some(hz);
        self.notify(id);
        Ok(())
    }

    fn set_lighting(&mut self, id: &DeviceId, lighting: Lighting) -> Result<()> {
        lighting.validate()?;
        self.device_mut(id)?.lighting = Some(lighting);
        self.notify(id);
        Ok(())
    }

    fn read_battery(&self, id: &DeviceId) -> Result<Option<u8>> {
        self.devices
            .get(id)
            .map(|device| device.battery)
            .ok_or_else(|| Error::DeviceNotFound(id.clone()))
    }

    fn subscribe_device_changes(
        &mut self,
        callback: impl Fn(DeviceId) + Send + 'static,
    ) -> Result<()> {
        self.subscribers.push(Box::new(callback));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn lists_one_of_every_kind() {
        let devices = MockDeviceBackend::default().list_devices().unwrap();
        for kind in [
            DeviceKind::Mouse,
            DeviceKind::Keyboard,
            DeviceKind::Headset,
            DeviceKind::Dac,
        ] {
            assert!(devices.iter().any(|device| device.kind == kind));
        }
    }

    #[test]
    fn updates_controls_and_reads_battery() {
        let mut backend = MockDeviceBackend::default();
        let mouse = DeviceId::new("mock-mouse");
        backend.set_dpi(&mouse, 1_600).unwrap();
        backend.set_polling_rate(&mouse, 500).unwrap();
        let lighting = Lighting {
            enabled: false,
            brightness: 0.25,
            effect: LightingEffect::Off,
        };
        backend.set_lighting(&mouse, lighting.clone()).unwrap();
        let updated = backend
            .list_devices()
            .unwrap()
            .into_iter()
            .find(|device| device.id == mouse)
            .unwrap();
        assert_eq!(updated.dpi, Some(1_600));
        assert_eq!(updated.polling_hz, Some(500));
        assert_eq!(updated.lighting, Some(lighting));
        assert_eq!(
            backend
                .read_battery(&DeviceId::new("mock-headset"))
                .unwrap(),
            Some(72)
        );
    }

    #[test]
    fn subscription_fires_after_change() {
        let mut backend = MockDeviceBackend::default();
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&events);
        backend
            .subscribe_device_changes(move |id| captured.lock().unwrap().push(id))
            .unwrap();
        backend
            .set_dpi(&DeviceId::new("mock-mouse"), 1_200)
            .unwrap();
        assert_eq!(*events.lock().unwrap(), vec![DeviceId::new("mock-mouse")]);
    }
}
