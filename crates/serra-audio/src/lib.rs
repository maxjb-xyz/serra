mod backend;
mod domain;
mod mixer;

#[cfg(not(windows))]
pub use backend::MockBackend;
#[cfg(windows)]
pub use backend::WasapiBackend;
pub use backend::{AudioBackend, DeviceChange, DeviceChangeCallback};
pub use domain::{
    factory_eq_presets, Channel, ChannelState, DeviceId, DeviceInfo, Direction, EqBand, EqPreset,
    MicChainSettings, MixerState, PerGamePreset, ALL_CHANNELS,
};
pub use mixer::{Mixer, ValidationError};
