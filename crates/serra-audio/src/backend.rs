use crate::{Channel, DeviceId, DeviceInfo, EqPreset, MixerState};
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
    fn set_game_target(&mut self, pid: Option<u32>) -> Result<()>;
    fn read_meters(&self) -> Result<HashMap<Channel, f32>>;
    fn rebind_on_device_change(&mut self, callback: DeviceChangeCallback) -> Result<()>;

    /// Hands the per-channel EQ to Serra's audio engine. Backends without one ignore it.
    fn apply_channel_eq(&mut self, _eq: &HashMap<Channel, EqPreset>) -> Result<()> {
        Ok(())
    }

    /// Whether Serra's audio engine (the APO) is running, so EQ is really applied.
    fn dsp_active(&self) -> bool {
        false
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
        game_target: Option<u32>,
        channel_levels: HashMap<Channel, (f32, bool)>,
        mic_endpoint_level: (f32, bool),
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
                game_target: None,
                channel_levels: HashMap::new(),
                mic_endpoint_level: (1.0, false),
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

        pub fn game_target(&self) -> Option<u32> {
            self.game_target
        }

        pub fn channel_volume(&self, channel: Channel) -> Option<(f32, bool)> {
            self.channel_levels.get(&channel).copied()
        }

        pub fn mic_endpoint_volume(&self) -> (f32, bool) {
            self.mic_endpoint_level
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
            for channel in [Channel::Game, Channel::Chat, Channel::Media, Channel::Aux] {
                let channel_state = &state.channels[&channel];
                self.channel_levels.insert(
                    channel,
                    (state.effective_level(channel), channel_state.muted),
                );
            }
            let mic = &state.channels[&Channel::Mic];
            self.mic_endpoint_level = (mic.level, mic.muted);
            Ok(())
        }

        fn set_game_target(&mut self, pid: Option<u32>) -> Result<()> {
            self.game_target = pid;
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
mod engine_bridge;
#[cfg(windows)]
mod sessions;
#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
pub use wasapi::WasapiBackend;
