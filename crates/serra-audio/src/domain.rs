use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::SpatialSettings;

pub const ALL_CHANNELS: [Channel; 5] = [
    Channel::Game,
    Channel::Chat,
    Channel::Media,
    Channel::Mic,
    Channel::Aux,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Game,
    Chat,
    Media,
    Mic,
    Aux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Input,
    Output,
}

impl Channel {
    pub const fn direction(self) -> Direction {
        match self {
            Self::Mic => Direction::Input,
            Self::Game | Self::Chat | Self::Media | Self::Aux => Direction::Output,
        }
    }

    pub const fn is_input(self) -> bool {
        matches!(self.direction(), Direction::Input)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DeviceId(pub String);

impl DeviceId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: DeviceId,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelState {
    pub level: f32,
    pub muted: bool,
    pub output_device: Option<DeviceId>,
}

impl Default for ChannelState {
    fn default() -> Self {
        Self {
            level: 1.0,
            muted: false,
            output_device: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixerState {
    pub channels: HashMap<Channel, ChannelState>,
    pub headphone_monitor: HashMap<Channel, ChannelState>,
    #[serde(default)]
    pub spatial: SpatialSettings,
}

impl MixerState {
    /// The volume actually applied to an output channel: its fader times its Game/Chat balance
    /// send (`headphone_monitor`). Mic is never scaled by the balance.
    pub fn effective_level(&self, channel: Channel) -> f32 {
        let level = self.channels.get(&channel).map_or(1.0, |state| state.level);
        if channel == Channel::Mic {
            return level;
        }
        let send = self
            .headphone_monitor
            .get(&channel)
            .map_or(1.0, |state| state.level);
        (level * send).clamp(0.0, 1.0)
    }
}

impl Default for MixerState {
    fn default() -> Self {
        let channels = ALL_CHANNELS
            .into_iter()
            .map(|channel| (channel, ChannelState::default()))
            .collect();
        let headphone_monitor = ALL_CHANNELS
            .into_iter()
            .map(|channel| (channel, ChannelState::default()))
            .collect();
        Self {
            channels,
            headphone_monitor,
            spatial: SpatialSettings::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqBand {
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqPreset {
    pub name: String,
    pub bands: Vec<EqBand>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MicChainSettings {
    pub gain_db: f32,
    pub gate_threshold_db: f32,
    pub noise_suppression: bool,
    pub limiter_threshold_db: f32,
}

impl Default for MicChainSettings {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            gate_threshold_db: -45.0,
            noise_suppression: false,
            limiter_threshold_db: -1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerGamePreset {
    pub game_id: String,
    pub channel_eq: HashMap<Channel, EqPreset>,
    pub spatial_enabled: bool,
}

fn preset(name: &str, values: &[(f32, f32, f32)]) -> EqPreset {
    EqPreset {
        name: name.to_owned(),
        bands: values
            .iter()
            .map(|&(freq_hz, gain_db, q)| EqBand {
                freq_hz,
                gain_db,
                q,
            })
            .collect(),
    }
}

pub fn factory_eq_presets() -> Vec<EqPreset> {
    vec![
        preset(
            "Competitive",
            &[(120.0, -2.0, 0.8), (2_500.0, 3.0, 1.1), (6_000.0, 2.0, 0.9)],
        ),
        preset(
            "Story",
            &[(80.0, 2.5, 0.8), (1_200.0, 1.0, 1.0), (8_000.0, 1.5, 0.8)],
        ),
        preset(
            "Music",
            &[(60.0, 1.5, 0.7), (1_000.0, -0.5, 1.0), (10_000.0, 1.5, 0.7)],
        ),
        preset(
            "Night",
            &[(80.0, -4.0, 0.8), (1_800.0, 2.0, 1.0), (5_000.0, 1.0, 0.9)],
        ),
    ]
}
