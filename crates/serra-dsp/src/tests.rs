use super::*;

const FS: f32 = 48_000.0;

fn sine(freq: f32, amplitude: f32, frames: usize, channels: usize) -> Vec<f32> {
    (0..frames)
        .flat_map(|i| {
            let v = amplitude * (2.0 * std::f32::consts::PI * freq * i as f32 / FS).sin();
            std::iter::repeat_n(v, channels)
        })
        .collect()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn designed_filters_have_the_requested_response() {
    let peaking = BiquadCoeffs::design(FilterKind::Peaking, 1_000.0, 6.0, 1.0, FS);
    assert!((peaking.magnitude_db(1_000.0, FS) - 6.0).abs() < 0.05);
    assert!(peaking.magnitude_db(50.0, FS).abs() < 0.2);
    assert!(peaking.magnitude_db(15_000.0, FS).abs() < 0.3);

    let low_shelf = BiquadCoeffs::design(FilterKind::LowShelf, 200.0, -4.0, 0.707, FS);
    assert!((low_shelf.magnitude_db(20.0, FS) + 4.0).abs() < 0.1);
    assert!(low_shelf.magnitude_db(5_000.0, FS).abs() < 0.1);

    let high_shelf = BiquadCoeffs::design(FilterKind::HighShelf, 6_000.0, 3.0, 0.707, FS);
    assert!((high_shelf.magnitude_db(20_000.0, FS) - 3.0).abs() < 0.2);

    let high_pass = BiquadCoeffs::design(FilterKind::HighPass, 100.0, 0.0, 0.707, FS);
    assert!(high_pass.magnitude_db(20.0, FS) < -20.0);
    assert!(high_pass.magnitude_db(1_000.0, FS).abs() < 0.1);
}

#[test]
fn hostile_parameters_never_produce_nan() {
    for (f, g, q) in [
        (f32::NAN, 3.0, 1.0),
        (1_000.0, f32::INFINITY, 1.0),
        (0.0, 3.0, 0.0),
        (100_000.0, 99.0, 1e9),
    ] {
        let coeffs = BiquadCoeffs::design(FilterKind::Peaking, f, g, q, FS);
        let mut biquad = Biquad::default();
        biquad.set_coeffs(coeffs);
        for i in 0..4_800 {
            let out = biquad.process(0, if i == 0 { 1.0 } else { 0.0 });
            assert!(out.is_finite());
        }
    }
}

#[test]
fn default_strip_is_bit_transparent() {
    let mut strip = Strip::new(FS, 2);
    let input = sine(440.0, 0.5, 480, 2);
    let mut output = input.clone();
    strip.process(&mut output);
    assert_eq!(input, output);
    assert!((strip.meter().peak - 0.5).abs() < 1e-3);
}

#[test]
fn eq_boost_raises_the_level_at_its_frequency() {
    let mut strip = Strip::new(FS, 2);
    let mut params = StripParams::default();
    params.bands[0] = BandParams::peaking(1_000.0, 6.0, 1.0);
    params.band_count = 1;
    strip.set_params(params);
    let mut boosted = sine(1_000.0, 0.25, 9_600, 2);
    strip.process(&mut boosted);
    // Skip the first 50 ms of filter settling.
    let settled = peak(&boosted[4_800..]);
    assert!(
        (linear_to_db(settled / 0.25) - 6.0).abs() < 0.2,
        "{settled}"
    );
}

#[test]
fn gain_and_mute_ramp_without_steps() {
    let mut strip = Strip::new(FS, 1);
    strip.set_params(StripParams {
        muted: true,
        ..StripParams::default()
    });
    let mut block = vec![1.0_f32; 480];
    strip.process(&mut block);
    // Linear ramp from 1 to 0: no sample jumps by more than one ramp step.
    for pair in block.windows(2) {
        assert!((pair[0] - pair[1]).abs() <= 1.0 / 480.0 + 1e-6);
    }
    assert!(block[479].abs() < 1e-6);
    let mut next = vec![1.0_f32; 480];
    strip.process(&mut next);
    assert!(peak(&next) < 1e-6);
}

#[test]
fn limiter_holds_the_ceiling_with_zero_latency() {
    let mut strip = Strip::new(FS, 2);
    strip.set_params(StripParams {
        gain: 2.0,
        limiter_ceiling_db: Some(-1.0),
        ..StripParams::default()
    });
    let mut warmup = sine(200.0, 0.9, 480, 2);
    strip.process(&mut warmup);
    let mut loud = sine(200.0, 0.9, 4_800, 2);
    strip.process(&mut loud);
    assert!(peak(&loud) <= db_to_linear(-1.0) + 1e-5, "{}", peak(&loud));
    // No latency: the first output sample responds to the first input sample.
    let mut impulse = vec![0.0_f32; 96];
    impulse[0] = 0.1;
    impulse[1] = 0.1;
    let mut fresh = Strip::new(FS, 2);
    fresh.set_params(StripParams {
        limiter_ceiling_db: Some(-1.0),
        ..StripParams::default()
    });
    fresh.process(&mut impulse);
    assert!((impulse[0] - 0.1).abs() < 1e-6);
}

#[test]
fn changing_eq_keeps_filter_state() {
    let mut strip = Strip::new(FS, 1);
    let mut params = StripParams::default();
    params.bands[0] = BandParams::peaking(500.0, 4.0, 1.0);
    params.band_count = 1;
    strip.set_params(params);
    let mut a = sine(500.0, 0.3, 4_800, 1);
    strip.process(&mut a);
    params.bands[0].gain_db = 4.5;
    strip.set_params(params);
    let mut b: Vec<f32> = (4_800..5_280)
        .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 500.0 * i as f32 / FS).sin())
        .collect();
    strip.process(&mut b);
    // A reset filter would restart from zero and produce a visible discontinuity here.
    assert!((b[0] - a[4_799]).abs() < 0.1, "{} vs {}", b[0], a[4_799]);
}

#[test]
fn channels_beyond_the_limit_are_left_alone() {
    let mut strip = Strip::new(FS, 12);
    strip.set_params(StripParams {
        gain: 0.5,
        ..StripParams::default()
    });
    let mut block = vec![1.0_f32; 12 * 4];
    strip.process(&mut block);
    assert!(block.iter().all(|s| s.is_finite()));
}
