//! A zero-latency peak limiter.
//!
//! Without lookahead a limiter can't see a peak coming, so attack is instantaneous: the gain for
//! a frame is chosen from that frame's own peak, which guarantees the ceiling is never exceeded.
//! Release is smooth (exponential), which is what keeps it from sounding like a clipper on
//! sustained loud material.

const RELEASE_MS: f32 = 80.0;

#[derive(Debug, Clone, Copy)]
pub struct Limiter {
    ceiling: f32,
    gain: f32,
    release_coeff: f32,
}

impl Limiter {
    pub fn new(sample_rate: f32) -> Self {
        let release_samples = (RELEASE_MS / 1000.0) * sample_rate.max(8_000.0);
        Self {
            ceiling: 1.0,
            gain: 1.0,
            release_coeff: (-1.0 / release_samples).exp(),
        }
    }

    pub fn set_ceiling_db(&mut self, ceiling_db: f32) {
        self.ceiling = crate::db_to_linear(ceiling_db.clamp(-30.0, 0.0));
    }

    /// Current gain reduction as a linear factor (1 = none).
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// Limits one interleaved frame in place, linking all channels so the stereo image holds.
    #[inline]
    pub fn process_frame(&mut self, frame: &mut [f32]) {
        let peak = frame.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        let needed = if peak > self.ceiling {
            self.ceiling / peak
        } else {
            1.0
        };
        // Instant attack, smooth release toward unity.
        self.gain = if needed < self.gain {
            needed
        } else {
            needed.min(1.0 - (1.0 - self.gain) * self.release_coeff)
        };
        if self.gain < 1.0 {
            for sample in frame.iter_mut() {
                *sample *= self.gain;
            }
        }
    }
}
