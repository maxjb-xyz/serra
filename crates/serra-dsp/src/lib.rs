//! Serra's real-time DSP.
//!
//! Everything here runs inside the Windows audio engine (audiodg.exe) on its real-time thread, so
//! the rules are strict:
//! - **No allocation, locks or syscalls in `process`.** All state is fixed-size.
//! - **Zero added latency.** No lookahead, no block buffering: each output sample depends only
//!   on the current and past input samples.
//! - **Parameters change smoothly.** New settings are picked up at block boundaries; gain ramps
//!   across the block and filters keep their state, so changes never click.
//!
//! The same [`Strip`] is meant to run unchanged in a future Serra audio driver (Phase 7), which is
//! why it knows nothing about where its audio comes from.

#![forbid(unsafe_code)]

mod biquad;
mod limiter;
pub mod shared;

pub use biquad::{Biquad, BiquadCoeffs, FilterKind};
pub use limiter::Limiter;

/// Most EQ bands a strip runs.
pub const MAX_BANDS: usize = 10;
/// Most interleaved channels a strip processes (7.1).
pub const MAX_CHANNELS: usize = 8;

/// One EQ band's settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandParams {
    pub kind: FilterKind,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

impl BandParams {
    pub const fn peaking(freq_hz: f32, gain_db: f32, q: f32) -> Self {
        Self {
            kind: FilterKind::Peaking,
            freq_hz,
            gain_db,
            q,
        }
    }

    /// A band that changes nothing can be skipped entirely.
    fn is_neutral(&self) -> bool {
        matches!(
            self.kind,
            FilterKind::Peaking | FilterKind::LowShelf | FilterKind::HighShelf
        ) && self.gain_db.abs() < 0.01
    }
}

/// Everything that controls a [`Strip`]. `Copy` and fixed-size so it can live in shared memory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripParams {
    /// Linear gain applied after EQ (0 = silent, 1 = unity).
    pub gain: f32,
    pub muted: bool,
    pub bands: [BandParams; MAX_BANDS],
    pub band_count: usize,
    /// Peak ceiling in dBFS for the safety limiter, or `None` to bypass it.
    pub limiter_ceiling_db: Option<f32>,
}

impl Default for StripParams {
    fn default() -> Self {
        Self {
            gain: 1.0,
            muted: false,
            bands: [BandParams::peaking(1_000.0, 0.0, 1.0); MAX_BANDS],
            band_count: 0,
            limiter_ceiling_db: None,
        }
    }
}

impl StripParams {
    /// The gain the strip should reach by the end of the next block.
    pub fn target_gain(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            self.gain.clamp(0.0, 4.0)
        }
    }

    /// True when processing would leave audio bit-identical, so the strip can pass it through.
    pub fn is_transparent(&self) -> bool {
        !self.muted
            && (self.gain - 1.0).abs() < 1e-6
            && self.limiter_ceiling_db.is_none()
            && self.bands[..self.band_count.min(MAX_BANDS)]
                .iter()
                .all(BandParams::is_neutral)
    }
}

/// Peak and RMS of the most recent block, post-processing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Meter {
    pub peak: f32,
    pub rms: f32,
}

/// EQ → gain → limiter for one stream.
#[derive(Debug, Clone)]
pub struct Strip {
    sample_rate: f32,
    channels: usize,
    params: StripParams,
    filters: [Biquad; MAX_BANDS],
    active_bands: usize,
    gain: f32,
    limiter: Limiter,
    meter: Meter,
}

impl Strip {
    /// `channels` above [`MAX_CHANNELS`] are passed through untouched.
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let mut strip = Self {
            sample_rate,
            channels: channels.min(MAX_CHANNELS),
            params: StripParams::default(),
            filters: [Biquad::default(); MAX_BANDS],
            active_bands: 0,
            gain: 1.0,
            limiter: Limiter::new(sample_rate),
            meter: Meter::default(),
        };
        strip.set_params(StripParams::default());
        strip.gain = strip.params.target_gain();
        strip
    }

    pub fn params(&self) -> &StripParams {
        &self.params
    }

    pub fn meter(&self) -> Meter {
        self.meter
    }

    /// Applies new settings. Cheap when nothing changed; filter state is kept so EQ moves are
    /// click-free, and gain ramps over the next block.
    pub fn set_params(&mut self, params: StripParams) {
        let bands_changed = params.band_count != self.params.band_count
            || params.bands[..params.band_count.min(MAX_BANDS)]
                != self.params.bands[..self.params.band_count.min(MAX_BANDS)];
        if bands_changed || self.active_bands == 0 && params.band_count > 0 {
            let mut active = 0;
            for band in params.bands[..params.band_count.min(MAX_BANDS)].iter() {
                if band.is_neutral() {
                    continue;
                }
                let coeffs = BiquadCoeffs::design(
                    band.kind,
                    band.freq_hz,
                    band.gain_db,
                    band.q,
                    self.sample_rate,
                );
                // Re-designing a filter in the same slot keeps its history (no click).
                self.filters[active].set_coeffs(coeffs);
                active += 1;
            }
            for filter in &mut self.filters[active..] {
                filter.reset();
            }
            self.active_bands = active;
        }
        if params.limiter_ceiling_db != self.params.limiter_ceiling_db {
            self.limiter
                .set_ceiling_db(params.limiter_ceiling_db.unwrap_or(0.0));
        }
        self.params = params;
    }

    /// Processes interleaved `f32` frames in place.
    pub fn process(&mut self, samples: &mut [f32]) {
        let channels = self.channels.max(1);
        let stride = channels.max(1);
        let frames = samples.len() / stride;
        let target = self.params.target_gain();
        let limiter_on = self.params.limiter_ceiling_db.is_some();
        let transparent = self.params.is_transparent() && (self.gain - 1.0).abs() < 1e-6;
        let mut peak = 0.0_f32;
        let mut energy = 0.0_f64;

        if transparent {
            for sample in samples.iter() {
                peak = peak.max(sample.abs());
                energy += f64::from(*sample) * f64::from(*sample);
            }
        } else {
            let step = if frames > 0 {
                (target - self.gain) / frames as f32
            } else {
                0.0
            };
            let start = self.gain;
            for (index, frame) in samples.chunks_exact_mut(stride).enumerate() {
                // Computed, not accumulated, so the ramp lands exactly on the target.
                self.gain = if index + 1 == frames {
                    target
                } else {
                    start + step * (index + 1) as f32
                };
                for (channel, sample) in frame.iter_mut().enumerate() {
                    let mut value = *sample;
                    for filter in &mut self.filters[..self.active_bands] {
                        value = filter.process(channel, value);
                    }
                    *sample = value * self.gain;
                }
                if limiter_on {
                    self.limiter.process_frame(frame);
                }
                for sample in frame.iter() {
                    peak = peak.max(sample.abs());
                    energy += f64::from(*sample) * f64::from(*sample);
                }
            }
            self.gain = target;
        }

        let count = samples.len().max(1) as f64;
        self.meter = Meter {
            peak,
            rms: (energy / count).sqrt() as f32,
        };
    }
}

/// Converts decibels to a linear amplitude factor.
pub fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

/// Converts a linear amplitude factor to decibels (floored at -120 dB).
pub fn linear_to_db(value: f32) -> f32 {
    20.0 * value.max(1e-6).log10()
}

#[cfg(test)]
mod tests;
