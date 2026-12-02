//! The UI ↔ core IPC contract (mirrors `ui/src/lib/types.ts`) and the mapping onto `serra-audio`.
//!
//! The UI contract was designed ahead of the crates, so a few shapes differ from `serra-audio`'s own
//! serde types (PascalCase channel names, a 10-band graphic EQ instead of parametric bands, a
//! per-channel list instead of a map). This module is the only place that translation happens, so
//! the UI types can stay stable while the crates evolve underneath.

use serde::{Deserialize, Serialize};
use serra_audio as audio;
use std::collections::BTreeMap;

/// Virtual channel, serialized PascalCase (`"Game"`) like the UI. `serra_audio::Channel` uses
/// snake_case (`"game"`) — the conversion below bridges the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Channel {
    Game,
    Chat,
    Media,
    Mic,
    Aux,
}

pub const ALL_CHANNELS: [Channel; 5] = [
    Channel::Game,
    Channel::Chat,
    Channel::Media,
    Channel::Mic,
    Channel::Aux,
];

impl From<Channel> for audio::Channel {
    fn from(channel: Channel) -> Self {
        match channel {
            Channel::Game => Self::Game,
            Channel::Chat => Self::Chat,
            Channel::Media => Self::Media,
            Channel::Mic => Self::Mic,
            Channel::Aux => Self::Aux,
        }
    }
}

impl From<audio::Channel> for Channel {
    fn from(channel: audio::Channel) -> Self {
        match channel {
            audio::Channel::Game => Self::Game,
            audio::Channel::Chat => Self::Chat,
            audio::Channel::Media => Self::Media,
            audio::Channel::Mic => Self::Mic,
            audio::Channel::Aux => Self::Aux,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Flow {
    Render,
    Capture,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioEndpoint {
    pub id: String,
    pub name: String,
    pub flow: Flow,
    pub is_default: bool,
    /// `serra-audio` only enumerates active endpoints today, so this is always `true`.
    /// TODO(milestone-7): remember missing endpoints and report them with `present: false`.
    pub present: bool,
}

impl AudioEndpoint {
    pub fn from_device(device: audio::DeviceInfo, flow: Flow) -> Self {
        Self {
            id: device.id.0,
            name: device.name,
            flow,
            is_default: device.is_default,
            present: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqProfile {
    pub enabled: bool,
    pub bands_db: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelState {
    pub channel: Channel,
    pub level: f32,
    pub muted: bool,
    pub endpoint: String,
    pub eq: EqProfile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SpatialMode {
    #[default]
    Off,
    WindowsSonic,
    OpenHrtf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoiseSuppression {
    Off,
    #[serde(rename = "RNNoise")]
    RnNoise,
    DeepFilterNet,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicChain {
    pub gain_db: f32,
    pub gate_enabled: bool,
    pub gate_threshold_db: f32,
    pub noise_suppression: NoiseSuppression,
    pub limiter_enabled: bool,
    pub limiter_ceiling_db: f32,
}

impl Default for MicChain {
    /// Seeded from `serra_audio::MicChainSettings::default()` so both sides agree on defaults.
    fn default() -> Self {
        let base = audio::MicChainSettings::default();
        Self {
            gain_db: base.gain_db,
            gate_enabled: true,
            gate_threshold_db: base.gate_threshold_db,
            noise_suppression: if base.noise_suppression {
                NoiseSuppression::RnNoise
            } else {
                NoiseSuppression::Off
            },
            limiter_enabled: true,
            limiter_ceiling_db: base.limiter_threshold_db,
        }
    }
}

/// `Partial<MicChain>` from the UI.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicChainPatch {
    pub gain_db: Option<f32>,
    pub gate_enabled: Option<bool>,
    pub gate_threshold_db: Option<f32>,
    pub noise_suppression: Option<NoiseSuppression>,
    pub limiter_enabled: Option<bool>,
    pub limiter_ceiling_db: Option<f32>,
}

impl MicChain {
    /// Applies a patch, clamping to the ranges documented in `types.ts`.
    pub fn apply(&mut self, patch: MicChainPatch) {
        if let Some(v) = patch.gain_db {
            self.gain_db = clamp_finite(v, -12.0, 24.0);
        }
        if let Some(v) = patch.gate_enabled {
            self.gate_enabled = v;
        }
        if let Some(v) = patch.gate_threshold_db {
            self.gate_threshold_db = clamp_finite(v, -80.0, 0.0);
        }
        if let Some(v) = patch.noise_suppression {
            self.noise_suppression = v;
        }
        if let Some(v) = patch.limiter_enabled {
            self.limiter_enabled = v;
        }
        if let Some(v) = patch.limiter_ceiling_db {
            self.limiter_ceiling_db = clamp_finite(v, -12.0, 0.0);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorMix {
    pub endpoint: String,
    pub sends: BTreeMap<Channel, f32>,
}

/// `Partial<MonitorMix>` from the UI (`sends` may itself be partial).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorPatch {
    pub endpoint: Option<String>,
    pub sends: Option<BTreeMap<Channel, f32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GeneralPreset {
    Competitive,
    Story,
    Music,
    Night,
}

impl GeneralPreset {
    /// Name of the matching entry in `serra_audio::factory_eq_presets()`.
    pub fn factory_name(self) -> &'static str {
        match self {
            Self::Competitive => "Competitive",
            Self::Story => "Story",
            Self::Music => "Music",
            Self::Night => "Night",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum AppliedPreset {
    General {
        preset: GeneralPreset,
    },
    Game {
        #[serde(rename = "presetId")]
        preset_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerState {
    pub channels: Vec<ChannelState>,
    pub spatial: SpatialMode,
    pub mic: MicChain,
    pub monitor: MonitorMix,
    pub applied_preset: Option<AppliedPreset>,
    pub capabilities: AudioCapabilities,
}

/// Which Sound features the running backend actually applies to audio. The UI hides or disables
/// controls whose capability is `false`, so nothing is shown as working when it isn't.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioCapabilities {
    /// Per-channel EQ (and the EQ-only general/per-game presets) is processed.
    pub eq: bool,
    /// Virtual surround is rendered.
    pub spatial: bool,
    /// Mic chain (noise suppression, gate, limiter) is processed.
    pub mic_chain: bool,
    /// The Game/Chat balance scales per-app session volumes.
    pub chat_mix: bool,
}

impl AudioCapabilities {
    /// Per-app session volumes are always real. EQ is real once Serra's audio engine (the APO)
    /// is running; spatial audio and the mic chain are later phases.
    pub const fn current(dsp_active: bool) -> Self {
        Self {
            eq: dsp_active,
            spatial: false,
            mic_chain: false,
            chat_mix: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterFrame {
    pub channel: Channel,
    pub peak_l: f32,
    pub peak_r: f32,
}

/// `serra-audio` reports one (mono) peak per channel; the UI meter is stereo, so both sides get
/// the same value until the backend exposes per-side peaks.
pub fn meter_frames(peaks: &std::collections::HashMap<audio::Channel, f32>) -> Vec<MeterFrame> {
    ALL_CHANNELS
        .into_iter()
        .map(|channel| {
            let peak = peaks.get(&channel.into()).copied().unwrap_or(0.0);
            MeterFrame {
                channel,
                peak_l: peak,
                peak_r: peak,
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresetSource {
    Factory,
    User,
}

/// Per-game preset in the UI's shape, adapted from the shared on-disk preset catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePreset {
    pub id: String,
    pub game_id: String,
    pub name: String,
    pub description: String,
    pub source: PresetSource,
    pub levels: BTreeMap<Channel, f32>,
    pub game_eq: Vec<f32>,
    pub spatial: SpatialMode,
}

// ───────────────────────────── graphic EQ ↔ parametric EQ ─────────────────────────────

/// Graphic-EQ band centres the UI draws (`EQ_BANDS_HZ` in types.ts).
pub const EQ_BANDS_HZ: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];
/// UI band gain range.
pub const EQ_RANGE_DB: f32 = 12.0;
/// Q of a one-octave-wide peaking band, matching the graphic EQ's band spacing.
const GRAPHIC_Q: f32 = std::f32::consts::SQRT_2;

/// The UI's 10-band graphic EQ as a `serra-audio` parametric preset (one peaking band per centre).
pub fn graphic_to_preset(name: &str, bands_db: &[f32]) -> audio::EqPreset {
    audio::EqPreset {
        name: name.to_owned(),
        bands: EQ_BANDS_HZ
            .iter()
            .zip(bands_db.iter().copied().chain(std::iter::repeat(0.0)))
            .map(|(&freq_hz, gain_db)| audio::EqBand {
                freq_hz,
                gain_db: clamp_finite(gain_db, -EQ_RANGE_DB, EQ_RANGE_DB),
                q: GRAPHIC_Q,
            })
            .collect(),
    }
}

/// A `serra-audio` parametric preset viewed as the UI's 10 graphic bands.
///
/// Presets that came from [`graphic_to_preset`] round-trip exactly. Anything else (e.g. the
/// 3-band factory presets) is projected for display: each parametric band contributes a bell,
/// Gaussian in log-frequency with a width derived from its Q, evaluated at the graphic centres.
/// This is a display approximation only — the authoritative curve stays the parametric preset
/// until it is edited from the UI.
pub fn preset_to_graphic(preset: &audio::EqPreset) -> Vec<f32> {
    let is_graphic = preset.bands.len() == EQ_BANDS_HZ.len()
        && preset
            .bands
            .iter()
            .zip(EQ_BANDS_HZ)
            .all(|(band, hz)| (band.freq_hz - hz).abs() < 0.5);
    if is_graphic {
        return preset.bands.iter().map(|band| band.gain_db).collect();
    }
    EQ_BANDS_HZ
        .iter()
        .map(|&hz| {
            let sum: f32 = preset
                .bands
                .iter()
                .map(|band| {
                    // Bandwidth in octaves for a peaking filter of this Q; use it as the FWHM.
                    let octaves = 2.0 / std::f32::consts::LN_2 * (1.0 / (2.0 * band.q)).asinh();
                    let sigma = (octaves / 2.354_8).max(0.05);
                    let distance = (hz / band.freq_hz).log2();
                    band.gain_db * (-0.5 * (distance / sigma).powi(2)).exp()
                })
                .sum();
            (clamp_finite(sum, -EQ_RANGE_DB, EQ_RANGE_DB) * 10.0).round() / 10.0
        })
        .collect()
}

pub fn flat_bands() -> Vec<f32> {
    vec![0.0; EQ_BANDS_HZ.len()]
}

pub fn clamp_finite(value: f32, lo: f32, hi: f32) -> f32 {
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_serializes_like_the_ui() {
        assert_eq!(serde_json::to_string(&Channel::Game).unwrap(), "\"Game\"");
        let back: Channel = serde_json::from_str("\"Aux\"").unwrap();
        assert_eq!(audio::Channel::from(back), audio::Channel::Aux);
    }

    #[test]
    fn graphic_eq_round_trips_through_serra_audio() {
        let bands = vec![-3.0, -2.0, -1.0, 0.0, 0.0, 1.0, 3.0, 4.0, 3.0, 1.0];
        let preset = graphic_to_preset("Custom", &bands);
        assert_eq!(preset.bands.len(), 10);
        assert_eq!(preset_to_graphic(&preset), bands);
    }

    #[test]
    fn graphic_eq_clamps_to_ui_range() {
        let preset = graphic_to_preset("Custom", &[40.0, f32::NAN]);
        assert_eq!(preset.bands[0].gain_db, EQ_RANGE_DB);
        assert_eq!(preset.bands[1].gain_db, 0.0);
        assert_eq!(preset.bands[9].gain_db, 0.0);
    }

    #[test]
    fn factory_presets_project_onto_graphic_bands() {
        for preset in audio::factory_eq_presets() {
            let view = preset_to_graphic(&preset);
            assert_eq!(view.len(), 10, "{}", preset.name);
            assert!(view.iter().all(|db| db.abs() <= EQ_RANGE_DB));
        }
        // Competitive lifts ~2.5 kHz by 3 dB: the 2 kHz band should be clearly boosted.
        let competitive = &audio::factory_eq_presets()[0];
        assert!(preset_to_graphic(competitive)[6] > 1.5);
    }

    #[test]
    fn applied_preset_matches_ts_union() {
        let json = serde_json::to_value(AppliedPreset::Game {
            preset_id: "cs2-footsteps".into(),
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({"kind": "Game", "presetId": "cs2-footsteps"})
        );
        let json = serde_json::to_value(AppliedPreset::General {
            preset: GeneralPreset::Night,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({"kind": "General", "preset": "Night"})
        );
    }

    #[test]
    fn mic_chain_serializes_noise_suppression_like_the_ui() {
        let mut mic = MicChain::default();
        mic.apply(MicChainPatch {
            noise_suppression: Some(NoiseSuppression::RnNoise),
            gain_db: Some(99.0),
            ..Default::default()
        });
        let json = serde_json::to_value(&mic).unwrap();
        assert_eq!(json["noiseSuppression"], "RNNoise");
        assert_eq!(json["gainDb"], 24.0);
    }
}
