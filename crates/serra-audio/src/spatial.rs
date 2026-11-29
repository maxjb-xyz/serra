//! Spatial-renderer selection, SOFA catalog, and backend boundary.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const DEFAULT_HRTF_DATASET_ID: &str = "sadie-ii-001";
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;
pub const DEFAULT_BLOCK_SIZE: u32 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SpatialRenderer {
    #[default]
    Off,
    WindowsSonic,
    SteamAudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HrtfSource {
    SadieIi,
    Hutubs,
    Cipic,
    UserSofa,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HrtfDataset {
    pub id: String,
    pub display_name: String,
    pub source: HrtfSource,
    pub sofa_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HrtfCatalog {
    datasets: Vec<HrtfDataset>,
}

impl HrtfCatalog {
    /// Catalog paths are relative to the repository/application resource root. The SOFA assets are
    /// installed separately under `resources/hrtf` by the packaging pipeline.
    pub fn bundled(resource_root: impl AsRef<Path>) -> Self {
        let root = resource_root.as_ref().join("hrtf");
        let entry = |id: &str, name: &str, source, file: &str| HrtfDataset {
            id: id.to_owned(),
            display_name: name.to_owned(),
            source,
            sofa_path: root.join(file),
        };
        Self {
            datasets: vec![
                entry(
                    DEFAULT_HRTF_DATASET_ID,
                    "SADIE II Subject 001",
                    HrtfSource::SadieIi,
                    "sadie-ii-001.sofa",
                ),
                entry(
                    "sadie-ii-002",
                    "SADIE II Subject 002",
                    HrtfSource::SadieIi,
                    "sadie-ii-002.sofa",
                ),
                entry(
                    "sadie-ii-003",
                    "SADIE II Subject 003",
                    HrtfSource::SadieIi,
                    "sadie-ii-003.sofa",
                ),
                entry(
                    "hutubs-001",
                    "HUTUBS Subject 001",
                    HrtfSource::Hutubs,
                    "hutubs-001.sofa",
                ),
                entry(
                    "cipic-003",
                    "CIPIC Subject 003",
                    HrtfSource::Cipic,
                    "cipic-003.sofa",
                ),
            ],
        }
    }

    pub fn default_dataset(&self) -> &HrtfDataset {
        self.get(DEFAULT_HRTF_DATASET_ID)
            .expect("the built-in catalog always contains the default SADIE II dataset")
    }

    pub fn get(&self, id: &str) -> Option<&HrtfDataset> {
        self.datasets.iter().find(|dataset| dataset.id == id)
    }

    pub fn datasets(&self) -> &[HrtfDataset] {
        &self.datasets
    }

    pub fn add_user_sofa(
        &mut self,
        id: impl Into<String>,
        display_name: impl Into<String>,
        sofa_path: impl Into<PathBuf>,
    ) -> &HrtfDataset {
        self.datasets.push(HrtfDataset {
            id: id.into(),
            display_name: display_name.into(),
            source: HrtfSource::UserSofa,
            sofa_path: sofa_path.into(),
        });
        self.datasets.last().expect("the dataset was just inserted")
    }
}

impl Default for HrtfCatalog {
    fn default() -> Self {
        Self::bundled("resources")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialSettings {
    pub renderer: SpatialRenderer,
    pub hrtf_dataset_id: Option<String>,
    pub block_size: u32,
    pub sample_rate: u32,
}

impl SpatialSettings {
    pub fn steam_audio_default() -> Self {
        Self {
            renderer: SpatialRenderer::SteamAudio,
            hrtf_dataset_id: Some(DEFAULT_HRTF_DATASET_ID.to_owned()),
            block_size: DEFAULT_BLOCK_SIZE,
            sample_rate: DEFAULT_SAMPLE_RATE,
        }
    }

    pub fn windows_sonic() -> Self {
        Self {
            renderer: SpatialRenderer::WindowsSonic,
            hrtf_dataset_id: None,
            ..Self::default()
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.renderer != SpatialRenderer::Off
    }
}

impl Default for SpatialSettings {
    fn default() -> Self {
        Self {
            renderer: SpatialRenderer::Off,
            hrtf_dataset_id: None,
            block_size: DEFAULT_BLOCK_SIZE,
            sample_rate: DEFAULT_SAMPLE_RATE,
        }
    }
}

#[derive(Debug, Error)]
pub enum SpatialError {
    #[error("input and output block lengths differ ({input} != {output})")]
    BlockLengthMismatch { input: usize, output: usize },
    #[error("block has {actual} frames; expected 128 or 256")]
    InvalidBlockSize { actual: usize },
    #[error("HRTF dataset '{id}' file not found at {path}; add it to resources/hrtf/")]
    DatasetFileNotFound { id: String, path: PathBuf },
    #[error("spatial backend error: {0}")]
    Backend(String),
}

pub type SpatialResult<T> = std::result::Result<T, SpatialError>;

/// Fixed listener orientation is intentional: Serra currently has no head-tracking input. The
/// incoming stereo channels represent fixed front-left/front-right virtual speakers.
// Not `: Send` — real COM-backed renderers (WindowsSonicRenderer) hold raw COM interface
// pointers that are not `Send`, the same pattern `AudioBackend` already follows for WASAPI.
// Nothing in this codebase moves a `SpatialBackend` across threads; it lives alongside the
// `Mixer` it's attached to.
pub trait SpatialBackend {
    fn render_block(&mut self, input: &[[f32; 2]], output: &mut [[f32; 2]]) -> SpatialResult<()>;
    fn set_hrtf(&mut self, dataset: &HrtfDataset) -> SpatialResult<()>;
}

#[derive(Debug, Default)]
pub struct PassthroughRenderer;

impl SpatialBackend for PassthroughRenderer {
    fn render_block(&mut self, input: &[[f32; 2]], output: &mut [[f32; 2]]) -> SpatialResult<()> {
        if input.len() != output.len() {
            return Err(SpatialError::BlockLengthMismatch {
                input: input.len(),
                output: output.len(),
            });
        }
        output.copy_from_slice(input);
        Ok(())
    }

    fn set_hrtf(&mut self, dataset: &HrtfDataset) -> SpatialResult<()> {
        ensure_dataset_exists(dataset)
    }
}

fn ensure_dataset_exists(dataset: &HrtfDataset) -> SpatialResult<()> {
    if dataset.sofa_path.is_file() {
        Ok(())
    } else {
        Err(SpatialError::DatasetFileNotFound {
            id: dataset.id.clone(),
            path: dataset.sofa_path.clone(),
        })
    }
}

#[cfg(windows)]
mod steam_audio {
    use super::*;
    use audionimbus::{
        AudioBufferMut, AudioBufferRef, AudioSettings, BinauralEffect, BinauralEffectParams,
        BinauralEffectSettings, Context, Direction, Hrtf, HrtfInterpolation, HrtfSettings, Sofa,
    };

    pub struct SteamAudioRenderer {
        context: Context,
        audio_settings: AudioSettings,
        hrtf: Hrtf,
        left: BinauralEffect,
        right: BinauralEffect,
    }

    impl SteamAudioRenderer {
        pub fn new(settings: &SpatialSettings, dataset: &HrtfDataset) -> SpatialResult<Self> {
            ensure_dataset_exists(dataset)?;
            if !matches!(settings.block_size, 128 | 256) {
                return Err(SpatialError::InvalidBlockSize {
                    actual: settings.block_size as usize,
                });
            }
            let context = Context::default();
            let audio_settings = AudioSettings {
                sampling_rate: settings.sample_rate,
                frame_size: settings.block_size,
            };
            let hrtf = load_hrtf(&context, &audio_settings, dataset)?;
            let left = BinauralEffect::try_new(
                &context,
                &audio_settings,
                &BinauralEffectSettings { hrtf: hrtf.clone() },
            )
            .map_err(backend_error)?;
            let right = BinauralEffect::try_new(
                &context,
                &audio_settings,
                &BinauralEffectSettings { hrtf: hrtf.clone() },
            )
            .map_err(backend_error)?;
            Ok(Self {
                context,
                audio_settings,
                hrtf,
                left,
                right,
            })
        }
    }

    impl SpatialBackend for SteamAudioRenderer {
        fn render_block(
            &mut self,
            input: &[[f32; 2]],
            output: &mut [[f32; 2]],
        ) -> SpatialResult<()> {
            if input.len() != output.len() {
                return Err(SpatialError::BlockLengthMismatch {
                    input: input.len(),
                    output: output.len(),
                });
            }
            if !matches!(input.len(), 128 | 256) {
                return Err(SpatialError::InvalidBlockSize {
                    actual: input.len(),
                });
            }
            let left_input: Vec<f32> = input.iter().map(|frame| frame[0]).collect();
            let right_input: Vec<f32> = input.iter().map(|frame| frame[1]).collect();
            let mut left_out = vec![0.0; input.len() * 2];
            let mut right_out = vec![0.0; input.len() * 2];
            render_speaker(
                &mut self.left,
                &self.hrtf,
                &left_input,
                &mut left_out,
                -0.707,
            )?;
            render_speaker(
                &mut self.right,
                &self.hrtf,
                &right_input,
                &mut right_out,
                0.707,
            )?;
            for (index, frame) in output.iter_mut().enumerate() {
                *frame = [
                    left_out[index] + right_out[index],
                    left_out[input.len() + index] + right_out[input.len() + index],
                ];
            }
            Ok(())
        }

        fn set_hrtf(&mut self, dataset: &HrtfDataset) -> SpatialResult<()> {
            ensure_dataset_exists(dataset)?;
            let hrtf = load_hrtf(&self.context, &self.audio_settings, dataset)?;
            self.left = BinauralEffect::try_new(
                &self.context,
                &self.audio_settings,
                &BinauralEffectSettings { hrtf: hrtf.clone() },
            )
            .map_err(backend_error)?;
            self.right = BinauralEffect::try_new(
                &self.context,
                &self.audio_settings,
                &BinauralEffectSettings { hrtf: hrtf.clone() },
            )
            .map_err(backend_error)?;
            self.hrtf = hrtf;
            Ok(())
        }
    }

    fn load_hrtf(
        context: &Context,
        audio: &AudioSettings,
        dataset: &HrtfDataset,
    ) -> SpatialResult<Hrtf> {
        Hrtf::try_new(
            context,
            audio,
            &HrtfSettings {
                sofa_information: Some(Sofa::Filename(
                    dataset.sofa_path.to_string_lossy().into_owned(),
                )),
                ..HrtfSettings::default()
            },
        )
        .map_err(backend_error)
    }

    fn render_speaker(
        effect: &mut BinauralEffect,
        hrtf: &Hrtf,
        input: &[f32],
        output: &mut [f32],
        x: f32,
    ) -> SpatialResult<()> {
        let input = AudioBufferRef::try_new(input, 1).map_err(backend_error)?;
        let mut output = AudioBufferMut::try_new(output, 2).map_err(backend_error)?;
        effect
            .apply(
                &BinauralEffectParams {
                    direction: Direction::new(x, 0.0, -0.707),
                    interpolation: HrtfInterpolation::Bilinear,
                    spatial_blend: 1.0,
                    hrtf: hrtf.clone(),
                    peak_delays: None,
                },
                &input,
                &mut output,
            )
            .map_err(backend_error)?;
        Ok(())
    }

    fn backend_error(error: impl std::fmt::Display) -> SpatialError {
        SpatialError::Backend(error.to_string())
    }
}

#[cfg(windows)]
pub use steam_audio::SteamAudioRenderer;

#[cfg(windows)]
mod windows_sonic {
    use super::*;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, ISpatialAudioClient, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    /// Windows Sonic is endpoint-driven rather than an in-process buffer transform. This object
    /// owns the real `ISpatialAudioClient`; the WASAPI worker will attach its object stream when
    /// the virtual Game endpoint supplies multichannel frames. Until that stream handoff exists,
    /// blocks remain unchanged instead of pretending to spatialize them.
    pub struct WindowsSonicRenderer {
        #[allow(dead_code)]
        client: ISpatialAudioClient,
    }

    impl WindowsSonicRenderer {
        pub fn new() -> SpatialResult<Self> {
            let client = unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED)
                    .ok()
                    .map_err(backend_error)?;
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                        .map_err(backend_error)?;
                let endpoint = enumerator
                    .GetDefaultAudioEndpoint(eRender, eConsole)
                    .map_err(backend_error)?;
                endpoint
                    .Activate::<ISpatialAudioClient>(CLSCTX_ALL, None)
                    .map_err(backend_error)?
            };
            Ok(Self { client })
        }

        pub fn from_client(client: ISpatialAudioClient) -> Self {
            Self { client }
        }
    }

    impl SpatialBackend for WindowsSonicRenderer {
        fn render_block(
            &mut self,
            input: &[[f32; 2]],
            output: &mut [[f32; 2]],
        ) -> SpatialResult<()> {
            PassthroughRenderer.render_block(input, output)
        }

        fn set_hrtf(&mut self, dataset: &HrtfDataset) -> SpatialResult<()> {
            ensure_dataset_exists(dataset)
        }
    }

    fn backend_error(error: impl std::fmt::Display) -> SpatialError {
        SpatialError::Backend(error.to_string())
    }
}

#[cfg(windows)]
pub use windows_sonic::WindowsSonicRenderer;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_round_trips_renderer_and_settings() {
        let settings = SpatialSettings::steam_audio_default();
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            serde_json::from_str::<SpatialSettings>(&json).unwrap(),
            settings
        );
        let renderer = SpatialRenderer::WindowsSonic;
        let json = serde_json::to_string(&renderer).unwrap();
        assert_eq!(
            serde_json::from_str::<SpatialRenderer>(&json).unwrap(),
            renderer
        );
    }

    #[test]
    fn default_dataset_is_sadie_ii_and_lookup_works() {
        let catalog = HrtfCatalog::default();
        assert_eq!(catalog.default_dataset().source, HrtfSource::SadieIi);
        assert_eq!(
            catalog.get(DEFAULT_HRTF_DATASET_ID),
            Some(catalog.default_dataset())
        );
    }

    #[test]
    fn passthrough_is_exact() {
        let input = [[0.0, -0.0], [0.25, -0.75], [f32::MIN_POSITIVE, 1.0]];
        let mut output = [[9.0; 2]; 3];
        PassthroughRenderer
            .render_block(&input, &mut output)
            .unwrap();
        assert_eq!(
            input.map(|f| f.map(f32::to_bits)),
            output.map(|f| f.map(f32::to_bits))
        );
    }

    #[test]
    fn missing_sofa_is_a_clear_error() {
        let dataset = HrtfDataset {
            id: "missing".into(),
            display_name: "Missing".into(),
            source: HrtfSource::UserSofa,
            sofa_path: PathBuf::from("resources/hrtf/definitely-missing.sofa"),
        };
        let error = PassthroughRenderer.set_hrtf(&dataset).unwrap_err();
        assert!(error.to_string().contains("resources/hrtf/"));
        assert!(matches!(error, SpatialError::DatasetFileNotFound { .. }));
    }
}
