//! Turns a channel's EQ preset into the settings Serra's audio engine runs.

use crate::EqPreset;
use serra_dsp::{BandParams, FilterKind, StripParams, MAX_BANDS};

/// Peak ceiling used whenever a curve boosts anything, so EQ boosts can't clip.
pub const BOOST_LIMITER_CEILING_DB: f32 = -0.3;

/// Settings for one stream on a channel with this EQ. Volume and mute stay with Windows' own
/// per-app session volume (already applied before the stream reaches the engine's output), so
/// the strip's gain is always unity.
pub fn strip_params_for(preset: Option<&EqPreset>) -> StripParams {
    let mut params = StripParams::default();
    let Some(preset) = preset else {
        return params;
    };
    for (slot, band) in params
        .bands
        .iter_mut()
        .zip(preset.bands.iter().take(MAX_BANDS))
    {
        *slot = BandParams {
            kind: FilterKind::Peaking,
            freq_hz: band.freq_hz,
            gain_db: band.gain_db,
            q: band.q,
        };
    }
    params.band_count = preset.bands.len().min(MAX_BANDS);
    if params.bands[..params.band_count]
        .iter()
        .any(|band| band.gain_db > 0.05)
    {
        params.limiter_ceiling_db = Some(BOOST_LIMITER_CEILING_DB);
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factory_eq_presets;

    #[test]
    fn flat_or_missing_eq_is_transparent() {
        assert!(strip_params_for(None).is_transparent());
        let flat = EqPreset {
            name: "Flat".into(),
            bands: vec![crate::EqBand {
                freq_hz: 1_000.0,
                gain_db: 0.0,
                q: 1.0,
            }],
        };
        assert!(strip_params_for(Some(&flat)).is_transparent());
    }

    #[test]
    fn boosts_enable_the_safety_limiter() {
        let competitive = &factory_eq_presets()[0];
        let params = strip_params_for(Some(competitive));
        assert_eq!(params.band_count, competitive.bands.len());
        assert_eq!(params.limiter_ceiling_db, Some(BOOST_LIMITER_CEILING_DB));
        assert_eq!(params.gain, 1.0);
    }
}
