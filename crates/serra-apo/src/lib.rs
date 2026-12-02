//! Serra's stream-effect (SFX) audio processing object.
//!
//! Windows loads this DLL into its audio engine (audiodg.exe) and creates one instance per
//! audio stream on endpoints Serra is enabled for, *before* the streams are mixed. That is what
//! gives Serra real per-app processing with zero added latency: each block is processed in place
//! on the engine's own real-time thread, in the same period it would have been played anyway.
//!
//! Each instance claims a slot in the shared region ([`serra_dsp::shared`]), publishes its
//! meter, and applies whatever settings Serra publishes for it once Serra has worked out which
//! app the stream belongs to. With Serra closed, or before a stream is matched, audio passes
//! through bit-for-bit untouched.

/// Serra APO class id. Never change it: endpoints reference it in the registry.
pub const CLSID_SERRA_APO_STR: &str = "{490C13DB-8BDA-4BA2-911D-E351127E8FCD}";
pub const FRIENDLY_NAME: &str = "Serra Audio Engine";

#[cfg(windows)]
mod apo;
#[cfg(windows)]
mod com;
#[cfg(windows)]
mod region;
#[cfg(windows)]
pub const CLSID_SERRA_APO: windows_core::GUID =
    windows_core::GUID::from_u128(0x490c13db_8bda_4ba2_911d_e351127e8fcd);
