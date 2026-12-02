//! Owns the `serra-audio` backend on a dedicated thread.
//!
//! `WasapiBackend` holds COM interface pointers and initializes COM (MTA) on the thread that
//! creates it, so it is neither `Send` nor `Sync` and cannot live directly in `tauri::State`.
//! Instead the backend is constructed *on* the worker thread and everything else talks to it
//! through a cheap, cloneable [`AudioEngine`] handle (request/reply over channels).

use crate::dto::{AudioEndpoint, Flow};
use anyhow::{anyhow, Context, Result};
use serra_audio::{AudioBackend, Channel, DeviceChangeCallback, EqPreset, MixerState};
use std::collections::HashMap;
use std::sync::mpsc;
use std::thread;

type Reply<T> = mpsc::Sender<Result<T>>;

enum Request {
    Apply(MixerState, Reply<()>),
    SetGameTarget(Option<u32>, Reply<()>),
    ListEndpoints(Reply<Vec<AudioEndpoint>>),
    ReadMeters(Reply<HashMap<Channel, f32>>),
    ApplyEq(HashMap<Channel, EqPreset>, Reply<()>),
    DspActive(Reply<bool>),
}

#[derive(Debug, Clone)]
pub struct AudioEngine {
    tx: mpsc::Sender<Request>,
}

impl AudioEngine {
    /// Spawns the audio worker. `make_backend` runs on the worker thread. If it (or device-change
    /// registration) fails, the engine still starts and answers every request with that error, so
    /// the UI can report "audio unavailable" instead of the app failing to launch.
    pub fn spawn<B, F>(make_backend: F, on_device_change: DeviceChangeCallback) -> Result<Self>
    where
        B: AudioBackend + 'static,
        F: FnOnce() -> Result<B> + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<Request>();
        thread::Builder::new()
            .name("serra-audio".into())
            .spawn(move || {
                let backend = make_backend().and_then(|mut backend| {
                    backend
                        .rebind_on_device_change(on_device_change)
                        .context("register device-change notifications")?;
                    Ok(backend)
                });
                match backend {
                    Ok(backend) => serve(backend, rx),
                    Err(error) => serve_unavailable(&format!("{error:#}"), rx),
                }
            })
            .context("spawn audio worker thread")?;
        Ok(Self { tx })
    }

    fn request<T>(&self, make: impl FnOnce(Reply<T>) -> Request) -> Result<T> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(make(reply_tx))
            .map_err(|_| anyhow!("audio worker has stopped"))?;
        reply_rx
            .recv()
            .map_err(|_| anyhow!("audio worker dropped the request"))?
    }

    /// Pushes a mixer state to the backend (levels, mutes, endpoint assignment).
    pub fn apply(&self, state: MixerState) -> Result<()> {
        self.request(|reply| Request::Apply(state, reply))
    }

    /// Selects the foreground game's process for the Game audio-session channel.
    pub fn set_game_target(&self, pid: Option<u32>) -> Result<()> {
        self.request(|reply| Request::SetGameTarget(pid, reply))
    }

    /// Output (render) endpoints followed by input (capture) endpoints.
    pub fn list_endpoints(&self) -> Result<Vec<AudioEndpoint>> {
        self.request(Request::ListEndpoints)
    }

    /// Current linear peak per channel, 0..=1.
    pub fn read_meters(&self) -> Result<HashMap<Channel, f32>> {
        self.request(Request::ReadMeters)
    }

    /// Sends every channel's EQ to Serra's audio engine.
    pub fn apply_eq(&self, eq: HashMap<Channel, EqPreset>) -> Result<()> {
        self.request(|reply| Request::ApplyEq(eq, reply))
    }

    /// Whether Serra's audio engine is running, so EQ is really applied.
    pub fn dsp_active(&self) -> bool {
        self.request(Request::DspActive).unwrap_or(false)
    }
}

fn serve<B: AudioBackend>(mut backend: B, rx: mpsc::Receiver<Request>) {
    // Send errors below only mean the caller gave up waiting; nothing to do about it.
    for request in rx {
        match request {
            Request::Apply(state, reply) => {
                let _ = reply.send(backend.apply_mixer_state(&state));
            }
            Request::SetGameTarget(pid, reply) => {
                let _ = reply.send(backend.set_game_target(pid));
            }
            Request::ListEndpoints(reply) => {
                let _ = reply.send(list_endpoints(&backend));
            }
            Request::ReadMeters(reply) => {
                let _ = reply.send(backend.read_meters());
            }
            Request::ApplyEq(eq, reply) => {
                let _ = reply.send(backend.apply_channel_eq(&eq));
            }
            Request::DspActive(reply) => {
                let _ = reply.send(Ok(backend.dsp_active()));
            }
        }
    }
}

fn list_endpoints<B: AudioBackend>(backend: &B) -> Result<Vec<AudioEndpoint>> {
    let outputs = backend.list_output_devices()?;
    let inputs = backend.list_input_devices()?;
    Ok(outputs
        .into_iter()
        .map(|device| AudioEndpoint::from_device(device, Flow::Render))
        .chain(
            inputs
                .into_iter()
                .map(|device| AudioEndpoint::from_device(device, Flow::Capture)),
        )
        .collect())
}

fn serve_unavailable(error: &str, rx: mpsc::Receiver<Request>) {
    fn fail<T>(reply: Reply<T>, error: &str) {
        let _ = reply.send(Err(anyhow!("audio backend unavailable: {error}")));
    }
    for request in rx {
        match request {
            Request::Apply(_, reply) => fail(reply, error),
            Request::SetGameTarget(_, reply) => fail(reply, error),
            Request::ListEndpoints(reply) => fail(reply, error),
            Request::ReadMeters(reply) => fail(reply, error),
            Request::ApplyEq(_, reply) => fail(reply, error),
            Request::DspActive(reply) => {
                let _ = reply.send(Ok(false));
            }
        }
    }
}
