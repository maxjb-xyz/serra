//! Sound state behind the Tauri commands: a `serra_audio::Mixer` plus the audio worker handle.
//!
//! Every mutation is computed on a copy of the mixer, pushed to the backend, and only committed
//! once the backend accepts it, so the UI never sees a state the hardware rejected.
//!
//! A few UI-contract fields have no home in `serra-audio` yet. They are held here as clearly
//! marked stopgaps (see [`Stopgaps`]) and should move into the crate as it grows the API; the IPC
//! shape won't change when they do.

use crate::dto::{
    self, graphic_to_preset, preset_to_graphic, AppliedPreset, AudioCapabilities, AudioEndpoint,
    Channel, ChannelState, EqProfile, Flow, GamePreset, GeneralPreset, MicChain, MicChainPatch,
    MixerState, MonitorMix, MonitorPatch, SpatialMode, ALL_CHANNELS,
};
use crate::engine::AudioEngine;
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serra_audio::{
    self as audio, DeviceId, EqPreset, HrtfCatalog, Mixer, PerGamePreset, SpatialRenderer,
    SpatialSettings,
};
use std::collections::HashMap;

/// The Sound settings a scene saves. Output devices stay as they are, since a saved device may be
/// unplugged by the time the scene applies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundScene {
    pub channels: Vec<SavedChannel>,
    pub spatial: SpatialMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedChannel {
    pub channel: Channel,
    pub level: f32,
    pub muted: bool,
    pub eq: EqProfile,
}

/// UI-contract state `serra-audio` does not model yet.
#[derive(Debug)]
struct Stopgaps {
    /// `serra_audio::MicChainSettings` exists but the mixer doesn't hold one or process the mic yet.
    /// TODO(milestone-1): store on the serra-audio mixer once the mic chain is implemented.
    mic: MicChain,
    /// Channels whose EQ is switched off, with the curve to restore. While bypassed, the mixer
    /// holds an empty (no-op) preset for that channel. serra-audio has no EQ enable flag.
    eq_bypass: HashMap<audio::Channel, EqPreset>,
    /// What the user applied last; cleared by manual level/EQ edits (mirrors the UI mock).
    applied: Option<AppliedPreset>,
}

#[derive(Debug)]
pub struct AudioShell {
    mixer: Mixer,
    engine: AudioEngine,
    /// Last endpoint list, used to resolve "system default" (`output_device: None`) to an id.
    endpoints: Vec<AudioEndpoint>,
    stopgaps: Stopgaps,
}

impl AudioShell {
    /// Note: the initial mixer state is deliberately *not* pushed to the backend, so launching
    /// Serra never changes system volume by itself — only user actions do.
    pub fn new(engine: AudioEngine) -> Self {
        let endpoints = engine.list_endpoints().unwrap_or_default();
        Self {
            mixer: Mixer::default(),
            engine,
            endpoints,
            stopgaps: Stopgaps {
                mic: MicChain::default(),
                eq_bypass: HashMap::new(),
                applied: None,
            },
        }
    }

    pub fn engine(&self) -> &AudioEngine {
        &self.engine
    }

    // ───────────────────────────── reads ─────────────────────────────

    pub fn snapshot(&self) -> MixerState {
        let state = self.mixer.state();
        let monitor_endpoint = ALL_CHANNELS
            .iter()
            .find_map(|&c| state.headphone_monitor[&c.into()].output_device.clone())
            .map(|id| id.0)
            .unwrap_or_else(|| self.default_endpoint(Flow::Render));
        MixerState {
            channels: ALL_CHANNELS.iter().map(|&c| self.channel(c)).collect(),
            spatial: spatial_mode(self.mixer.spatial_settings().renderer),
            mic: self.stopgaps.mic.clone(),
            monitor: MonitorMix {
                endpoint: monitor_endpoint,
                sends: ALL_CHANNELS
                    .iter()
                    .map(|&c| (c, state.headphone_monitor[&c.into()].level))
                    .collect(),
            },
            applied_preset: self.stopgaps.applied.clone(),
            capabilities: AudioCapabilities::current(self.engine.dsp_active()),
        }
    }

    pub fn channel(&self, channel: Channel) -> ChannelState {
        let key = audio::Channel::from(channel);
        let state = &self.mixer.state().channels[&key];
        let flow = if channel == Channel::Mic {
            Flow::Capture
        } else {
            Flow::Render
        };
        ChannelState {
            channel,
            level: state.level,
            muted: state.muted,
            endpoint: state
                .output_device
                .as_ref()
                .map(|id| id.0.clone())
                .unwrap_or_else(|| self.default_endpoint(flow)),
            eq: EqProfile {
                enabled: !self.stopgaps.eq_bypass.contains_key(&key),
                bands_db: self.graphic_eq(key),
            },
        }
    }

    /// Re-enumerates endpoints through the backend and caches the result.
    pub fn refresh_endpoints(&mut self) -> Result<Vec<AudioEndpoint>> {
        self.endpoints = self.engine.list_endpoints()?;
        Ok(self.endpoints.clone())
    }

    // ───────────────────────────── channel controls ─────────────────────────────

    pub fn set_level(&mut self, channel: Channel, level: f32) -> Result<ChannelState> {
        self.commit(true, |s| {
            s.channels.entry(channel.into()).or_default().level = level
        })?;
        self.stopgaps.applied = None;
        Ok(self.channel(channel))
    }

    pub fn toggle_mute(&mut self, channel: Channel) -> Result<ChannelState> {
        self.commit(true, |s| {
            let state = s.channels.entry(channel.into()).or_default();
            state.muted = !state.muted;
        })?;
        Ok(self.channel(channel))
    }

    pub fn set_endpoint(&mut self, channel: Channel, endpoint: String) -> Result<ChannelState> {
        if endpoint.is_empty() {
            bail!("endpoint id must not be empty");
        }
        self.commit(true, |s| {
            s.channels.entry(channel.into()).or_default().output_device =
                Some(DeviceId::new(endpoint));
        })?;
        Ok(self.channel(channel))
    }

    // ───────────────────────────── EQ ─────────────────────────────

    pub fn set_eq_band(&mut self, channel: Channel, band: usize, db: f32) -> Result<ChannelState> {
        let key = audio::Channel::from(channel);
        let mut bands = self.graphic_eq(key);
        let slot = bands.get_mut(band).ok_or_else(|| {
            anyhow!(
                "EQ band {band} out of range (0..{})",
                dto::EQ_BANDS_HZ.len()
            )
        })?;
        *slot = db;
        self.set_channel_eq(key, graphic_to_preset("Custom", &bands))?;
        self.stopgaps.applied = None;
        self.push_eq();
        Ok(self.channel(channel))
    }

    pub fn set_eq_enabled(&mut self, channel: Channel, enabled: bool) -> Result<ChannelState> {
        let key = audio::Channel::from(channel);
        let bypassed = self.stopgaps.eq_bypass.contains_key(&key);
        if enabled && bypassed {
            let restore = self.stopgaps.eq_bypass[&key].clone();
            self.mixer.apply_eq_preset(key, restore)?;
            self.stopgaps.eq_bypass.remove(&key);
        } else if !enabled && !bypassed {
            let current = self
                .mixer
                .channel_eq(key)
                .cloned()
                .unwrap_or_else(|| graphic_to_preset("Flat", &dto::flat_bands()));
            self.mixer.apply_eq_preset(key, bypass_preset())?;
            self.stopgaps.eq_bypass.insert(key, current);
        }
        self.push_eq();
        Ok(self.channel(channel))
    }

    pub fn reset_eq(&mut self, channel: Channel) -> Result<ChannelState> {
        let key = audio::Channel::from(channel);
        self.set_channel_eq(key, graphic_to_preset("Flat", &dto::flat_bands()))?;
        self.push_eq();
        Ok(self.channel(channel))
    }

    // ───────────────────────────── spatial / mic / monitor ─────────────────────────────

    pub fn set_spatial(&mut self, mode: SpatialMode) -> Result<MixerState> {
        let settings = match mode {
            SpatialMode::Off => SpatialSettings::default(),
            SpatialMode::WindowsSonic => SpatialSettings::windows_sonic(),
            // Keep the public `OpenHrtf` spelling stable while Steam Audio is the implementation.
            SpatialMode::OpenHrtf => SpatialSettings::steam_audio_default(),
        };
        self.mixer.set_spatial_settings(settings);
        Ok(self.snapshot())
    }

    pub fn set_spatial_hrtf(&mut self, dataset_id: String) -> Result<MixerState> {
        let catalog = HrtfCatalog::default();
        if catalog.get(&dataset_id).is_none() {
            bail!("unknown HRTF dataset id '{dataset_id}'");
        }
        let mut settings = SpatialSettings::steam_audio_default();
        settings.hrtf_dataset_id = Some(dataset_id);
        self.mixer.set_spatial_settings(settings);
        Ok(self.snapshot())
    }

    pub fn set_mic_chain(&mut self, patch: MicChainPatch) -> MicChain {
        self.stopgaps.mic.apply(patch);
        self.stopgaps.mic.clone()
    }

    /// The Game/Chat balance ("ChatMix") lives in `serra_audio::MixerState::headphone_monitor`.
    /// Backends multiply each output channel's level by its send, so the balance is real today
    /// through per-app session volumes.
    pub fn set_monitor(&mut self, patch: MonitorPatch) -> Result<MonitorMix> {
        if patch.endpoint.as_deref() == Some("") {
            bail!("monitor endpoint id must not be empty");
        }
        self.commit(true, |s| {
            for (channel, send) in patch.sends.into_iter().flatten() {
                s.headphone_monitor.entry(channel.into()).or_default().level = send;
            }
            if let Some(endpoint) = &patch.endpoint {
                for channel in audio::ALL_CHANNELS {
                    s.headphone_monitor
                        .entry(channel)
                        .or_default()
                        .output_device = Some(DeviceId::new(endpoint.clone()));
                }
            }
        })?;
        Ok(self.snapshot().monitor)
    }

    // ───────────────────────────── presets ─────────────────────────────

    /// Applies a factory general preset from `serra_audio::factory_eq_presets()` to the Game
    /// channel's EQ. Unlike the old UI mock, serra-audio's general presets are EQ-only, so levels
    /// and spatial are left alone.
    pub fn apply_general_preset(&mut self, preset: GeneralPreset) -> Result<MixerState> {
        let eq = audio::factory_eq_presets()
            .into_iter()
            .find(|p| p.name == preset.factory_name())
            .ok_or_else(|| anyhow!("serra-audio has no factory preset {:?}", preset))?;
        self.stopgaps.eq_bypass.remove(&audio::Channel::Game);
        self.mixer.apply_eq_preset(audio::Channel::Game, eq)?;
        self.stopgaps.applied = Some(AppliedPreset::General { preset });
        self.push_eq();
        Ok(self.snapshot())
    }

    /// Applies a per-game preset: channel levels, the Game channel EQ and spatial, through
    /// `Mixer::apply_per_game_preset`.
    pub fn apply_game_preset(&mut self, preset: GamePreset) -> Result<MixerState> {
        self.commit(true, |s| {
            for (&channel, &level) in &preset.levels {
                s.channels.entry(channel.into()).or_default().level = level;
            }
        })?;
        let mut channel_eq = self.current_eq_map();
        channel_eq.insert(
            audio::Channel::Game,
            graphic_to_preset(&preset.name, &preset.game_eq),
        );
        self.mixer.apply_per_game_preset(&PerGamePreset {
            game_id: preset.game_id.clone(),
            channel_eq,
            spatial_enabled: preset.spatial != SpatialMode::Off,
        })?;
        self.mixer.set_spatial_settings(match preset.spatial {
            SpatialMode::Off => SpatialSettings::default(),
            SpatialMode::WindowsSonic => SpatialSettings::windows_sonic(),
            SpatialMode::OpenHrtf => SpatialSettings::steam_audio_default(),
        });
        self.stopgaps.eq_bypass.remove(&audio::Channel::Game);
        self.stopgaps.applied = Some(AppliedPreset::Game {
            preset_id: preset.id,
        });
        self.push_eq();
        Ok(self.snapshot())
    }

    // ───────────────────────────── scenes ─────────────────────────────

    pub fn scene_snapshot(&self) -> SoundScene {
        let state = self.snapshot();
        SoundScene {
            channels: state
                .channels
                .into_iter()
                .map(|channel| SavedChannel {
                    channel: channel.channel,
                    level: channel.level,
                    muted: channel.muted,
                    eq: channel.eq,
                })
                .collect(),
            spatial: state.spatial,
        }
    }

    pub fn restore_scene(&mut self, scene: &SoundScene) -> Result<MixerState> {
        for saved in &scene.channels {
            if saved.eq.bands_db.len() != dto::EQ_BANDS_HZ.len() {
                bail!(
                    "saved EQ for {:?} has the wrong number of bands",
                    saved.channel
                );
            }
        }
        self.commit(true, |s| {
            for saved in &scene.channels {
                let state = s.channels.entry(saved.channel.into()).or_default();
                state.level = saved.level;
                state.muted = saved.muted;
            }
        })?;
        for saved in &scene.channels {
            let key = audio::Channel::from(saved.channel);
            self.set_channel_eq(key, graphic_to_preset("Scene", &saved.eq.bands_db))?;
            let bypassed = self.stopgaps.eq_bypass.contains_key(&key);
            if saved.eq.enabled == bypassed {
                self.set_eq_enabled(saved.channel, saved.eq.enabled)?;
            }
        }
        self.set_spatial(scene.spatial)?;
        self.stopgaps.applied = None;
        self.push_eq();
        Ok(self.snapshot())
    }

    // ───────────────────────────── helpers ─────────────────────────────

    /// Edits a copy of the mixer state, optionally pushes it to the backend, then commits.
    fn commit(&mut self, push: bool, edit: impl FnOnce(&mut audio::MixerState)) -> Result<()> {
        let mut state = self.mixer.state().clone();
        edit(&mut state);
        let mut next = self.mixer.clone();
        next.set_state(state); // clamps levels
        if push {
            self.engine.apply(next.state().clone())?;
        }
        self.mixer = next;
        Ok(())
    }

    /// Sends the current EQ of every channel to Serra's audio engine. EQ is advisory to the
    /// backend (it simply isn't heard without the engine), so a failure is logged, not surfaced.
    fn push_eq(&self) {
        if let Err(error) = self.engine.apply_eq(self.current_eq_map()) {
            tracing::warn!("could not send EQ to the audio engine: {error:#}");
        }
    }

    /// Sets a channel's EQ, respecting bypass (a bypassed channel only updates its stashed curve).
    fn set_channel_eq(&mut self, key: audio::Channel, preset: EqPreset) -> Result<()> {
        if let Some(stash) = self.stopgaps.eq_bypass.get_mut(&key) {
            *stash = preset;
        } else {
            self.mixer.apply_eq_preset(key, preset)?;
        }
        Ok(())
    }

    fn graphic_eq(&self, key: audio::Channel) -> Vec<f32> {
        self.stopgaps
            .eq_bypass
            .get(&key)
            .or_else(|| self.mixer.channel_eq(key))
            .map(preset_to_graphic)
            .unwrap_or_else(dto::flat_bands)
    }

    fn current_eq_map(&self) -> HashMap<audio::Channel, EqPreset> {
        audio::ALL_CHANNELS
            .into_iter()
            .filter_map(|c| self.mixer.channel_eq(c).map(|eq| (c, eq.clone())))
            .collect()
    }

    fn default_endpoint(&self, flow: Flow) -> String {
        self.endpoints
            .iter()
            .find(|e| e.flow == flow && e.is_default)
            .map(|e| e.id.clone())
            .unwrap_or_default()
    }
}

fn spatial_mode(renderer: SpatialRenderer) -> SpatialMode {
    match renderer {
        SpatialRenderer::Off => SpatialMode::Off,
        SpatialRenderer::WindowsSonic => SpatialMode::WindowsSonic,
        SpatialRenderer::SteamAudio => SpatialMode::OpenHrtf,
    }
}

/// No-op preset held by the mixer while a channel's EQ is switched off.
fn bypass_preset() -> EqPreset {
    EqPreset {
        name: "Bypass".to_owned(),
        bands: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::PresetSource;
    use serra_audio::{AudioBackend, DeviceChangeCallback, DeviceInfo};
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    /// Minimal in-test backend. `serra_audio::MockBackend` is only compiled on non-Windows, and
    /// these tests also run on the Windows CI runner.
    struct FakeBackend {
        applied: Arc<Mutex<Vec<audio::MixerState>>>,
        fail_apply: bool,
    }

    impl AudioBackend for FakeBackend {
        fn list_output_devices(&self) -> anyhow::Result<Vec<DeviceInfo>> {
            Ok(vec![
                DeviceInfo {
                    id: DeviceId::new("out-headset"),
                    name: "Headset".into(),
                    is_default: true,
                },
                DeviceInfo {
                    id: DeviceId::new("out-speakers"),
                    name: "Speakers".into(),
                    is_default: false,
                },
            ])
        }
        fn list_input_devices(&self) -> anyhow::Result<Vec<DeviceInfo>> {
            Ok(vec![DeviceInfo {
                id: DeviceId::new("in-mic"),
                name: "Mic".into(),
                is_default: true,
            }])
        }
        fn apply_mixer_state(&mut self, state: &audio::MixerState) -> anyhow::Result<()> {
            if self.fail_apply {
                bail!("device went away");
            }
            self.applied.lock().unwrap().push(state.clone());
            Ok(())
        }
        fn set_game_target(&mut self, _: Option<u32>) -> anyhow::Result<()> {
            Ok(())
        }
        fn read_meters(&self) -> anyhow::Result<HashMap<audio::Channel, f32>> {
            Ok(audio::ALL_CHANNELS.into_iter().map(|c| (c, 0.5)).collect())
        }
        fn rebind_on_device_change(&mut self, _: DeviceChangeCallback) -> anyhow::Result<()> {
            Ok(())
        }
    }

    fn shell(fail_apply: bool) -> (AudioShell, Arc<Mutex<Vec<audio::MixerState>>>) {
        let applied = Arc::new(Mutex::new(Vec::new()));
        let log = applied.clone();
        let engine = AudioEngine::spawn(
            move || {
                Ok(FakeBackend {
                    applied: log,
                    fail_apply,
                })
            },
            Arc::new(|_| {}),
        )
        .unwrap();
        (AudioShell::new(engine), applied)
    }

    #[test]
    fn snapshot_resolves_default_endpoints_and_does_not_touch_backend() {
        let (shell, applied) = shell(false);
        let snap = shell.snapshot();
        assert_eq!(snap.channels.len(), 5);
        assert_eq!(shell.channel(Channel::Game).endpoint, "out-headset");
        assert_eq!(shell.channel(Channel::Mic).endpoint, "in-mic");
        assert_eq!(snap.monitor.endpoint, "out-headset");
        assert_eq!(snap.spatial, SpatialMode::Off);
        assert_eq!(shell.endpoints.len(), 3);
        assert!(applied.lock().unwrap().is_empty());
    }

    #[test]
    fn level_mute_endpoint_reach_the_backend() {
        let (mut shell, applied) = shell(false);
        assert_eq!(shell.set_level(Channel::Chat, 1.7).unwrap().level, 1.0);
        assert!(shell.toggle_mute(Channel::Chat).unwrap().muted);
        let cs = shell
            .set_endpoint(Channel::Chat, "out-speakers".into())
            .unwrap();
        assert_eq!(cs.endpoint, "out-speakers");
        let log = applied.lock().unwrap();
        assert_eq!(log.len(), 3);
        let chat = &log[2].channels[&audio::Channel::Chat];
        assert!(chat.muted);
        assert_eq!(chat.output_device, Some(DeviceId::new("out-speakers")));
    }

    #[test]
    fn scene_snapshot_restores_levels_eq_and_spatial() {
        let (mut shell, _) = shell(false);
        shell.set_level(Channel::Chat, 0.4).unwrap();
        shell.set_eq_band(Channel::Game, 2, 6.0).unwrap();
        shell.set_eq_enabled(Channel::Media, false).unwrap();
        shell.set_spatial(SpatialMode::WindowsSonic).unwrap();
        let saved = shell.scene_snapshot();
        let saved: SoundScene =
            serde_json::from_value(serde_json::to_value(&saved).unwrap()).unwrap();

        shell.set_level(Channel::Chat, 1.0).unwrap();
        shell.reset_eq(Channel::Game).unwrap();
        shell.set_eq_enabled(Channel::Media, true).unwrap();
        shell.set_spatial(SpatialMode::Off).unwrap();

        let state = shell.restore_scene(&saved).unwrap();
        assert_eq!(shell.channel(Channel::Chat).level, 0.4);
        assert!(!shell.channel(Channel::Media).eq.enabled);
        assert_eq!(state.spatial, SpatialMode::WindowsSonic);
        let restored = shell.channel(Channel::Game).eq.bands_db;
        let expected = &saved.channels[0].eq.bands_db;
        assert!(restored
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.5));
    }

    #[test]
    fn rejected_changes_are_not_committed() {
        let (mut shell, _) = shell(true);
        assert!(shell.set_level(Channel::Game, 0.2).is_err());
        assert_eq!(shell.channel(Channel::Game).level, 1.0);
    }

    #[test]
    fn eq_edit_bypass_and_reset() {
        let (mut shell, _) = shell(false);
        let cs = shell.set_eq_band(Channel::Game, 6, 4.0).unwrap();
        assert_eq!(cs.eq.bands_db[6], 4.0);
        assert!(shell.set_eq_band(Channel::Game, 10, 1.0).is_err());

        let off = shell.set_eq_enabled(Channel::Game, false).unwrap();
        assert!(!off.eq.enabled);
        assert_eq!(off.eq.bands_db[6], 4.0, "bypassed curve stays visible");
        assert!(shell
            .mixer
            .channel_eq(audio::Channel::Game)
            .unwrap()
            .bands
            .is_empty());

        shell.set_eq_band(Channel::Game, 0, -2.0).unwrap();
        let on = shell.set_eq_enabled(Channel::Game, true).unwrap();
        assert!(on.eq.enabled);
        assert_eq!((on.eq.bands_db[0], on.eq.bands_db[6]), (-2.0, 4.0));

        let flat = shell.reset_eq(Channel::Game).unwrap();
        assert!(flat.eq.bands_db.iter().all(|&db| db == 0.0));
    }

    #[test]
    fn spatial_toggles_serra_audio_flag_and_keeps_eq() {
        let (mut shell, _) = shell(false);
        shell.set_eq_band(Channel::Chat, 3, 2.0).unwrap();
        assert_eq!(
            shell.set_spatial(SpatialMode::OpenHrtf).unwrap().spatial,
            SpatialMode::OpenHrtf
        );
        assert!(shell.mixer.spatial_enabled());
        assert_eq!(shell.channel(Channel::Chat).eq.bands_db[3], 2.0);
        assert_eq!(
            shell.set_spatial(SpatialMode::Off).unwrap().spatial,
            SpatialMode::Off
        );
        assert!(!shell.mixer.spatial_enabled());
    }

    #[test]
    fn general_preset_uses_serra_audio_factory_eq() {
        let (mut shell, _) = shell(false);
        let snap = shell.apply_general_preset(GeneralPreset::Night).unwrap();
        assert_eq!(
            snap.applied_preset,
            Some(AppliedPreset::General {
                preset: GeneralPreset::Night
            })
        );
        assert_eq!(
            shell.mixer.channel_eq(audio::Channel::Game).unwrap().name,
            "Night"
        );
        shell.set_level(Channel::Game, 0.5).unwrap();
        assert_eq!(shell.snapshot().applied_preset, None);
    }

    #[test]
    fn game_preset_sets_levels_eq_and_spatial() {
        let (mut shell, applied) = shell(false);
        let snap = shell
            .apply_game_preset(GamePreset {
                id: "cs2-footsteps".into(),
                game_id: "cs2".into(),
                name: "Footsteps".into(),
                description: String::new(),
                source: PresetSource::Factory,
                levels: BTreeMap::from([(Channel::Game, 0.86), (Channel::Media, 0.1)]),
                game_eq: vec![-5.0, -3.0, -2.0, 0.0, 1.0, 2.0, 4.0, 4.0, 2.0, 0.0],
                spatial: SpatialMode::OpenHrtf,
            })
            .unwrap();
        assert_eq!(snap.spatial, SpatialMode::OpenHrtf);
        assert_eq!(snap.channels[0].level, 0.86);
        assert_eq!(snap.channels[0].eq.bands_db[0], -5.0);
        assert_eq!(snap.channels[2].level, 0.1);
        assert_eq!(applied.lock().unwrap().len(), 1);
    }

    #[test]
    fn chat_mix_sends_are_stored_and_pushed() {
        let (mut shell, applied) = shell(false);
        let monitor = shell
            .set_monitor(MonitorPatch {
                endpoint: Some("out-speakers".into()),
                sends: Some(BTreeMap::from([(Channel::Media, 0.3)])),
            })
            .unwrap();
        assert_eq!(monitor.endpoint, "out-speakers");
        assert_eq!(monitor.sends[&Channel::Media], 0.3);
        assert_eq!(monitor.sends[&Channel::Game], 1.0);
        let applied = applied.lock().unwrap();
        assert_eq!(applied.len(), 1);
        assert!((applied[0].effective_level(serra_audio::Channel::Media) - 0.3).abs() < 1e-6);
        assert!(shell.snapshot().capabilities.chat_mix);
        assert!(!shell.snapshot().capabilities.eq);
    }

    #[test]
    fn meters_come_from_the_backend() {
        let (shell, _) = shell(false);
        let frames = dto::meter_frames(&shell.engine().read_meters().unwrap());
        assert_eq!(frames.len(), 5);
        assert!(frames.iter().all(|f| f.peak_l == 0.5 && f.peak_r == 0.5));
    }
}
