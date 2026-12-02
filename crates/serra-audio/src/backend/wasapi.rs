use super::engine_bridge::EngineBridge;
use super::sessions::{apply_channel_volumes, read_channel_peaks};
use super::{AudioBackend, DeviceChange, DeviceChangeCallback};
use crate::eq_params::strip_params_for;
use crate::{Channel, ChannelState, DeviceId, DeviceInfo, Direction, EqPreset, MixerState};
use anyhow::{Context, Result};
use std::collections::HashMap;
use windows::core::{implement, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
    AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    DEVICE_STATE, DEVICE_STATE_ACTIVE, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};

#[implement(IMMNotificationClient)]
struct NotificationClient {
    callback: DeviceChangeCallback,
}

impl IMMNotificationClient_Impl for NotificationClient_Impl {
    fn OnDeviceStateChanged(
        &self,
        pwstrdeviceid: &PCWSTR,
        _dwnewstate: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        let id = unsafe { pwstrdeviceid.to_string()? };
        (self.callback)(DeviceChange::Added(DeviceId::new(id)));
        Ok(())
    }

    fn OnDeviceAdded(&self, pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let id = unsafe { pwstrdeviceid.to_string()? };
        (self.callback)(DeviceChange::Added(DeviceId::new(id)));
        Ok(())
    }

    fn OnDeviceRemoved(&self, pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let id = unsafe { pwstrdeviceid.to_string()? };
        (self.callback)(DeviceChange::Removed(DeviceId::new(id)));
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        _role: ERole,
        pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender {
            let id = if pwstrdefaultdeviceid.is_null() {
                None
            } else {
                Some(DeviceId::new(unsafe { pwstrdefaultdeviceid.to_string()? }))
            };
            (self.callback)(DeviceChange::DefaultChanged(id));
        }
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

pub struct WasapiBackend {
    enumerator: IMMDeviceEnumerator,
    notification_client: Option<IMMNotificationClient>,
    current_state: MixerState,
    last_applied_mic: Option<ChannelState>,
    game_target: Option<u32>,
    engine: EngineBridge,
}

impl std::fmt::Debug for WasapiBackend {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("WasapiBackend")
            .finish_non_exhaustive()
    }
}

impl WasapiBackend {
    pub fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .context("initialize COM")?;
            let enumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .context("create WASAPI device enumerator")?;
            Ok(Self {
                enumerator,
                notification_client: None,
                current_state: MixerState::default(),
                last_applied_mic: None,
                game_target: None,
                engine: EngineBridge::spawn(),
            })
        }
    }

    fn enumerate(&self, flow: EDataFlow) -> Result<Vec<DeviceInfo>> {
        unsafe {
            let collection = self
                .enumerator
                .EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)
                .context("enumerate active audio endpoints")?;
            let default_id = self
                .enumerator
                .GetDefaultAudioEndpoint(flow, eConsole)
                .ok()
                .and_then(|device| device.GetId().ok())
                .and_then(|id| id.to_string().ok());
            let mut devices = Vec::with_capacity(collection.GetCount()? as usize);
            for index in 0..collection.GetCount()? {
                let device = collection.Item(index)?;
                let id = device.GetId()?.to_string()?;
                devices.push(DeviceInfo {
                    is_default: default_id.as_deref() == Some(id.as_str()),
                    name: device_name(&device).unwrap_or_else(|_| id.clone()),
                    id: DeviceId::new(id),
                });
            }
            Ok(devices)
        }
    }

    fn endpoint_for(&self, direction: Direction, id: Option<&DeviceId>) -> Result<IMMDevice> {
        unsafe {
            match id {
                Some(id) => {
                    let wide: Vec<u16> = id.0.encode_utf16().chain(Some(0)).collect();
                    self.enumerator
                        .GetDevice(PCWSTR(wide.as_ptr()))
                        .context("get selected endpoint")
                }
                None => {
                    let flow = match direction {
                        Direction::Input => eCapture,
                        Direction::Output => eRender,
                    };
                    self.enumerator
                        .GetDefaultAudioEndpoint(flow, eConsole)
                        .with_context(|| format!("get default {direction:?} endpoint"))
                }
            }
        }
    }

    fn set_endpoint_volume(
        &self,
        direction: Direction,
        id: Option<&DeviceId>,
        level: f32,
        muted: bool,
    ) -> Result<()> {
        unsafe {
            let endpoint = self.endpoint_for(direction, id)?;
            let volume: IAudioEndpointVolume = endpoint.Activate(CLSCTX_ALL, None)?;
            volume.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())?;
            volume.SetMute(muted, std::ptr::null())?;
            Ok(())
        }
    }

    fn endpoint_peak(&self, direction: Direction, id: Option<&DeviceId>) -> Result<f32> {
        unsafe {
            let endpoint = self.endpoint_for(direction, id)?;
            let meter: IAudioMeterInformation = endpoint.Activate(CLSCTX_ALL, None)?;
            Ok(meter.GetPeakValue()?.clamp(0.0, 1.0))
        }
    }

    /// Opens the endpoint audio client used as the basis for loopback capture.
    /// Process-filtered loopback uses the same capture pipeline with
    /// `ActivateAudioInterfaceAsync` and `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`.
    pub fn loopback_endpoint(&self, id: Option<&DeviceId>) -> Result<IMMDevice> {
        self.endpoint_for(Direction::Output, id)
    }

    /// Builds the activation blob consumed by `ActivateAudioInterfaceAsync` for
    /// Windows 10 2004+ application loopback capture.
    pub fn process_loopback_activation_params(
        process_id: u32,
        include_process_tree: bool,
    ) -> AUDIOCLIENT_ACTIVATION_PARAMS {
        AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: process_id,
                    ProcessLoopbackMode: if include_process_tree {
                        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
                    } else {
                        PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE
                    },
                },
            },
        }
    }
}

unsafe fn device_name(device: &IMMDevice) -> Result<String> {
    let store: IPropertyStore = device.OpenPropertyStore(STGM_READ)?;
    let value = store.GetValue(&PKEY_Device_FriendlyName)?;
    let text: PWSTR = PropVariantToStringAlloc(&value)?;
    let name = text.to_string()?;
    windows::Win32::System::Com::CoTaskMemFree(Some(text.0.cast()));
    Ok(name)
}

impl AudioBackend for WasapiBackend {
    fn list_output_devices(&self) -> Result<Vec<DeviceInfo>> {
        self.enumerate(eRender)
    }

    fn list_input_devices(&self) -> Result<Vec<DeviceInfo>> {
        self.enumerate(eCapture)
    }

    fn apply_mixer_state(&mut self, state: &MixerState) -> Result<()> {
        let mut output_groups: HashMap<Option<DeviceId>, Vec<(Channel, f32, bool)>> =
            HashMap::new();
        for channel in [Channel::Game, Channel::Chat, Channel::Media, Channel::Aux] {
            let channel_state = &state.channels[&channel];
            output_groups
                .entry(channel_state.output_device.clone())
                .or_default()
                .push((channel, state.effective_level(channel), channel_state.muted));
        }
        for (device, channel_states) in output_groups {
            let endpoint = self.endpoint_for(Direction::Output, device.as_ref())?;
            apply_channel_volumes(&endpoint, &channel_states, self.game_target)?;
        }

        let mic = &state.channels[&Channel::Mic];
        if self.last_applied_mic.as_ref() != Some(mic) {
            self.set_endpoint_volume(
                Direction::Input,
                mic.output_device.as_ref(),
                mic.level,
                mic.muted,
            )?;
            self.last_applied_mic = Some(mic.clone());
        }
        self.current_state = state.clone();
        Ok(())
    }

    fn set_game_target(&mut self, pid: Option<u32>) -> Result<()> {
        self.game_target = pid;
        self.engine.set_game_pid(pid);
        let state = self.current_state.clone();
        self.apply_mixer_state(&state)
    }

    fn read_meters(&self) -> Result<HashMap<Channel, f32>> {
        let mut peaks = HashMap::new();
        let mut output_groups: HashMap<Option<DeviceId>, Vec<Channel>> = HashMap::new();
        for channel in [Channel::Game, Channel::Chat, Channel::Media, Channel::Aux] {
            let state = &self.current_state.channels[&channel];
            output_groups
                .entry(state.output_device.clone())
                .or_default()
                .push(channel);
        }
        for (device, channels) in output_groups {
            let endpoint = self.endpoint_for(Direction::Output, device.as_ref())?;
            peaks.extend(read_channel_peaks(&endpoint, &channels, self.game_target)?);
        }
        for (channel, peak) in &mut peaks {
            if self.current_state.channels[channel].muted {
                *peak = 0.0;
            }
        }

        let mic = &self.current_state.channels[&Channel::Mic];
        let mic_peak = if mic.muted {
            0.0
        } else {
            self.endpoint_peak(Direction::Input, mic.output_device.as_ref())?
        };
        peaks.insert(Channel::Mic, mic_peak);
        Ok(peaks)
    }

    fn rebind_on_device_change(&mut self, callback: DeviceChangeCallback) -> Result<()> {
        let client: IMMNotificationClient = NotificationClient { callback }.into();
        unsafe {
            self.enumerator
                .RegisterEndpointNotificationCallback(&client)?;
        }
        self.notification_client = Some(client);
        Ok(())
    }

    fn apply_channel_eq(&mut self, eq: &HashMap<Channel, EqPreset>) -> Result<()> {
        self.engine.set_eq(
            eq.iter()
                .map(|(channel, preset)| (*channel, strip_params_for(Some(preset))))
                .collect(),
        );
        Ok(())
    }

    fn dsp_active(&self) -> bool {
        self.engine.is_active()
    }
}

impl Drop for WasapiBackend {
    fn drop(&mut self) {
        if let Some(client) = &self.notification_client {
            unsafe {
                let _ = self
                    .enumerator
                    .UnregisterEndpointNotificationCallback(client);
            }
        }
    }
}
