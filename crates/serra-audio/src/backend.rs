use crate::{Channel, DeviceId, DeviceInfo, MixerState};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceChange {
    Added(DeviceId),
    Removed(DeviceId),
    DefaultChanged(Option<DeviceId>),
}

pub type DeviceChangeCallback = Arc<dyn Fn(DeviceChange) + Send + Sync + 'static>;

pub trait AudioBackend {
    fn list_output_devices(&self) -> Result<Vec<DeviceInfo>>;
    fn list_input_devices(&self) -> Result<Vec<DeviceInfo>>;
    fn apply_mixer_state(&mut self, state: &MixerState) -> Result<()>;
    fn read_meters(&self) -> Result<HashMap<Channel, f32>>;
    fn rebind_on_device_change(&mut self, callback: DeviceChangeCallback) -> Result<()>;
}

#[cfg(any(windows, test))]
fn endpoint_group_key(
    channel: Channel,
    device: Option<&DeviceId>,
) -> (crate::Direction, Option<DeviceId>) {
    (channel.direction(), device.cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_input_and_output_endpoints_have_distinct_group_keys() {
        assert_ne!(
            endpoint_group_key(Channel::Mic, None),
            endpoint_group_key(Channel::Aux, None)
        );
    }

    #[test]
    fn output_channels_on_the_same_device_share_a_group_key() {
        let device = DeviceId::new("shared-output");
        assert_eq!(
            endpoint_group_key(Channel::Game, Some(&device)),
            endpoint_group_key(Channel::Chat, Some(&device))
        );
    }
}

#[cfg(not(windows))]
mod mock {
    use super::*;
    use crate::ALL_CHANNELS;

    pub struct MockBackend {
        output_devices: Vec<DeviceInfo>,
        input_devices: Vec<DeviceInfo>,
        state: MixerState,
        callback: Option<DeviceChangeCallback>,
    }

    impl std::fmt::Debug for MockBackend {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter
                .debug_struct("MockBackend")
                .field("output_devices", &self.output_devices)
                .field("input_devices", &self.input_devices)
                .field("state", &self.state)
                .finish_non_exhaustive()
        }
    }

    impl Default for MockBackend {
        fn default() -> Self {
            Self {
                output_devices: vec![DeviceInfo {
                    id: DeviceId::new("mock-output-default"),
                    name: "Mock Headphones".to_owned(),
                    is_default: true,
                }],
                input_devices: vec![DeviceInfo {
                    id: DeviceId::new("mock-input-default"),
                    name: "Mock Microphone".to_owned(),
                    is_default: true,
                }],
                state: MixerState::default(),
                callback: None,
            }
        }
    }

    impl MockBackend {
        pub fn simulate_device_change(&self, change: DeviceChange) {
            if let Some(callback) = &self.callback {
                callback(change);
            }
        }
    }

    impl AudioBackend for MockBackend {
        fn list_output_devices(&self) -> Result<Vec<DeviceInfo>> {
            Ok(self.output_devices.clone())
        }

        fn list_input_devices(&self) -> Result<Vec<DeviceInfo>> {
            Ok(self.input_devices.clone())
        }

        fn apply_mixer_state(&mut self, state: &MixerState) -> Result<()> {
            self.state = state.clone();
            Ok(())
        }

        fn read_meters(&self) -> Result<HashMap<Channel, f32>> {
            Ok(ALL_CHANNELS
                .into_iter()
                .enumerate()
                .map(|(index, channel)| {
                    let state = &self.state.channels[&channel];
                    let peak = if state.muted {
                        0.0
                    } else {
                        (index as f32 + 1.0) * 0.1 * state.level
                    };
                    (channel, peak.clamp(0.0, 1.0))
                })
                .collect())
        }

        fn rebind_on_device_change(&mut self, callback: DeviceChangeCallback) -> Result<()> {
            self.callback = Some(callback);
            Ok(())
        }
    }
}

#[cfg(not(windows))]
pub use mock::MockBackend;

#[cfg(windows)]
mod sessions;
#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
pub use wasapi::WasapiBackend;
