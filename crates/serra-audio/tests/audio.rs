#![cfg(not(windows))]

use serra_audio::{
    factory_eq_presets, AudioBackend, Channel, ChannelState, Direction, EqBand, EqPreset, Mixer,
    MixerState, MockBackend, PerGamePreset, ALL_CHANNELS,
};
use std::collections::HashMap;

#[test]
fn channel_state_defaults_are_unity_and_unmuted() {
    let state = ChannelState::default();
    assert_eq!(state.level, 1.0);
    assert!(!state.muted);
    assert_eq!(state.output_device, None);
}

#[test]
fn channel_directions_distinguish_mic_from_outputs() {
    assert_eq!(Channel::Mic.direction(), Direction::Input);
    assert!(Channel::Mic.is_input());

    for channel in [Channel::Game, Channel::Chat, Channel::Media, Channel::Aux] {
        assert_eq!(channel.direction(), Direction::Output);
        assert!(!channel.is_input());
    }
}

#[test]
fn applies_an_eq_preset_to_one_channel() {
    let mut mixer = Mixer::default();
    let competitive = factory_eq_presets().remove(0);
    mixer
        .apply_eq_preset(Channel::Game, competitive.clone())
        .unwrap();
    assert_eq!(mixer.channel_eq(Channel::Game), Some(&competitive));
    assert_eq!(mixer.channel_eq(Channel::Chat), None);
}

#[test]
fn per_game_preset_round_trips_as_json_and_applies() {
    let preset = PerGamePreset {
        game_id: "example-game".to_owned(),
        channel_eq: HashMap::from([(
            Channel::Game,
            EqPreset {
                name: "Footsteps".to_owned(),
                bands: vec![EqBand {
                    freq_hz: 3_000.0,
                    gain_db: 3.0,
                    q: 1.1,
                }],
            },
        )]),
        spatial_enabled: true,
    };
    let json = serde_json::to_string_pretty(&preset).unwrap();
    let decoded: PerGamePreset = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, preset);

    let mut mixer = Mixer::default();
    mixer.apply_per_game_preset(&decoded).unwrap();
    assert_eq!(
        mixer.channel_eq(Channel::Game),
        preset.channel_eq.get(&Channel::Game)
    );
    assert!(mixer.spatial_enabled());
}

#[test]
fn mixer_clamps_levels_and_rejects_unreasonable_gain() {
    let mut state = MixerState::default();
    state.channels.get_mut(&Channel::Game).unwrap().level = 2.5;
    state.channels.get_mut(&Channel::Chat).unwrap().level = -0.5;
    state
        .headphone_monitor
        .get_mut(&Channel::Mic)
        .unwrap()
        .level = f32::NAN;
    let mixer = Mixer::new(state);
    assert_eq!(mixer.state().channels[&Channel::Game].level, 1.0);
    assert_eq!(mixer.state().channels[&Channel::Chat].level, 0.0);
    assert_eq!(mixer.state().headphone_monitor[&Channel::Mic].level, 0.0);

    let mut mixer = Mixer::default();
    let invalid = EqPreset {
        name: "Too loud".to_owned(),
        bands: vec![EqBand {
            freq_hz: 1_000.0,
            gain_db: 30.0,
            q: 1.0,
        }],
    };
    assert!(mixer.apply_eq_preset(Channel::Game, invalid).is_err());
}

#[test]
fn mock_backend_returns_deterministic_meters() {
    let backend = MockBackend::default();
    let first = backend.read_meters().unwrap();
    let second = backend.read_meters().unwrap();
    assert_eq!(first, second);
    assert_eq!(first.len(), ALL_CHANNELS.len());
    assert_eq!(first[&Channel::Game], 0.1);
    assert_eq!(first[&Channel::Aux], 0.5);
}

#[test]
fn mock_tracks_output_channels_independently() {
    let mut backend = MockBackend::default();
    let mut state = MixerState::default();
    state.channels.get_mut(&Channel::Game).unwrap().level = 0.25;
    state.channels.get_mut(&Channel::Chat).unwrap().level = 0.8;
    backend.apply_mixer_state(&state).unwrap();

    assert_eq!(backend.channel_volume(Channel::Game), Some((0.25, false)));
    assert_eq!(backend.channel_volume(Channel::Chat), Some((0.8, false)));

    state.channels.get_mut(&Channel::Game).unwrap().level = 0.4;
    backend.apply_mixer_state(&state).unwrap();
    assert_eq!(backend.channel_volume(Channel::Game), Some((0.4, false)));
    assert_eq!(backend.channel_volume(Channel::Chat), Some((0.8, false)));
}

#[test]
fn mock_keeps_mic_on_the_endpoint_volume_path() {
    let mut backend = MockBackend::default();
    let mut state = MixerState::default();
    let mic = state.channels.get_mut(&Channel::Mic).unwrap();
    mic.level = 0.35;
    mic.muted = true;
    backend.apply_mixer_state(&state).unwrap();
    assert_eq!(backend.mic_endpoint_volume(), (0.35, true));
}

#[test]
fn mock_accepts_foreground_game_pid_updates() {
    let mut backend = MockBackend::default();
    backend.set_game_target(Some(4242)).unwrap();
    assert_eq!(backend.game_target(), Some(4242));
    backend.set_game_target(None).unwrap();
    assert_eq!(backend.game_target(), None);
}

#[test]
fn starter_presets_match_the_shared_schema() {
    let valorant: PerGamePreset =
        serde_json::from_str(include_str!("../../../presets/valorant.json")).unwrap();
    let cs2: PerGamePreset =
        serde_json::from_str(include_str!("../../../presets/cs2.json")).unwrap();
    assert_eq!(valorant.game_id, "valorant");
    assert_eq!(cs2.game_id, "cs2");
    assert!(valorant.channel_eq.contains_key(&Channel::Game));
    assert!(cs2.channel_eq.contains_key(&Channel::Chat));
}

#[test]
fn chat_mix_send_scales_output_session_volume_but_not_mic() {
    let mut state = MixerState::default();
    state.channels.get_mut(&Channel::Game).unwrap().level = 0.8;
    state
        .headphone_monitor
        .get_mut(&Channel::Game)
        .unwrap()
        .level = 0.5;
    state
        .headphone_monitor
        .get_mut(&Channel::Mic)
        .unwrap()
        .level = 0.0;
    let mut backend = MockBackend::default();
    backend.apply_mixer_state(&state).unwrap();
    let (game, _) = backend.channel_volume(Channel::Game).unwrap();
    assert!((game - 0.4).abs() < 1e-6);
    assert_eq!(backend.channel_volume(Channel::Chat), Some((1.0, false)));
    assert_eq!(backend.mic_endpoint_volume(), (1.0, false));
    assert_eq!(state.effective_level(Channel::Mic), 1.0);
}
