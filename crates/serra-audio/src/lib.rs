mod backend;
mod domain;
pub mod eq_params;
mod mixer;
mod spatial;
pub mod stream_match;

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
pub use spatial::{
    HrtfCatalog, HrtfDataset, HrtfSource, PassthroughRenderer, SpatialBackend, SpatialError,
    SpatialRenderer, SpatialSettings, DEFAULT_HRTF_DATASET_ID,
};
#[cfg(windows)]
pub use spatial::{SteamAudioRenderer, WindowsSonicRenderer};
