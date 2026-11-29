use crate::{Channel, EqPreset, MixerState, PerGamePreset, SpatialSettings, ALL_CHANNELS};
use std::collections::HashMap;
use thiserror::Error;

const MIN_GAIN_DB: f32 = -24.0;
const MAX_GAIN_DB: f32 = 24.0;

#[derive(Debug, Clone, PartialEq, Error)]
pub enum ValidationError {
    #[error("EQ band frequency must be finite and greater than zero")]
    InvalidFrequency,
    #[error("EQ band gain must be finite and between -24 dB and 24 dB")]
    InvalidGain,
    #[error("EQ band Q must be finite and greater than zero")]
    InvalidQ,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mixer {
    state: MixerState,
    channel_eq: HashMap<Channel, EqPreset>,
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new(MixerState::default())
    }
}

impl Mixer {
    pub fn new(mut state: MixerState) -> Self {
        clamp_state(&mut state);
        Self {
            state,
            channel_eq: HashMap::new(),
        }
    }

    pub fn state(&self) -> &MixerState {
        &self.state
    }

    pub fn set_state(&mut self, mut state: MixerState) {
        clamp_state(&mut state);
        self.state = state;
    }

    pub fn channel_eq(&self, channel: Channel) -> Option<&EqPreset> {
        self.channel_eq.get(&channel)
    }

    pub fn spatial_enabled(&self) -> bool {
        self.state.spatial.is_enabled()
    }

    pub fn spatial_settings(&self) -> &SpatialSettings {
        &self.state.spatial
    }

    pub fn set_spatial_settings(&mut self, settings: SpatialSettings) {
        self.state.spatial = settings;
    }

    pub fn apply_eq_preset(
        &mut self,
        channel: Channel,
        preset: EqPreset,
    ) -> Result<(), ValidationError> {
        validate_eq(&preset)?;
        self.channel_eq.insert(channel, preset);
        Ok(())
    }

    pub fn apply_per_game_preset(&mut self, preset: &PerGamePreset) -> Result<(), ValidationError> {
        for eq in preset.channel_eq.values() {
            validate_eq(eq)?;
        }
        self.channel_eq = preset.channel_eq.clone();
        self.state.spatial = if preset.spatial_enabled {
            SpatialSettings::steam_audio_default()
        } else {
            SpatialSettings::default()
        };
        Ok(())
    }
}

fn clamp_state(state: &mut MixerState) {
    for channel in ALL_CHANNELS {
        state.channels.entry(channel).or_default().level = state
            .channels
            .get(&channel)
            .map_or(1.0, |value| clamp_level(value.level));
        state.headphone_monitor.entry(channel).or_default().level = state
            .headphone_monitor
            .get(&channel)
            .map_or(1.0, |value| clamp_level(value.level));
    }
}

fn clamp_level(level: f32) -> f32 {
    if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn validate_eq(preset: &EqPreset) -> Result<(), ValidationError> {
    for band in &preset.bands {
        if !band.freq_hz.is_finite() || band.freq_hz <= 0.0 {
            return Err(ValidationError::InvalidFrequency);
        }
        if !band.gain_db.is_finite() || !(MIN_GAIN_DB..=MAX_GAIN_DB).contains(&band.gain_db) {
            return Err(ValidationError::InvalidGain);
        }
        if !band.q.is_finite() || band.q <= 0.0 {
            return Err(ValidationError::InvalidQ);
        }
    }
    Ok(())
}
