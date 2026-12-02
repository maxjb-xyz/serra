use crate::Channel;
use anyhow::{Context, Result};
use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, FALSE};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, ISimpleAudioVolume,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// Voice applications claimed by Chat before Media takes the remaining sessions.
pub const CHAT_PROCESS_NAMES: &[&str] = &[
    "discord.exe",
    "guilded.exe",
    "ms-teams.exe",
    "slack.exe",
    "teams.exe",
    "zoom.exe",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelTarget {
    ProcessId(u32),
    ProcessNames(&'static [&'static str]),
    Unclaimed,
    None,
}

pub fn target_for(channel: Channel, game_pid: Option<u32>) -> ChannelTarget {
    match channel {
        Channel::Game => game_pid.map_or(ChannelTarget::None, ChannelTarget::ProcessId),
        Channel::Chat => ChannelTarget::ProcessNames(CHAT_PROCESS_NAMES),
        Channel::Media => ChannelTarget::Unclaimed,
        Channel::Aux | Channel::Mic => ChannelTarget::None,
    }
}

struct Session {
    pid: u32,
    process_name: Option<String>,
    volume: ISimpleAudioVolume,
    meter: IAudioMeterInformation,
}

/// Applies each output channel to its independently owned Windows audio sessions.
pub fn apply_channel_volumes(
    endpoint: &IMMDevice,
    channel_states: &[(Channel, f32, bool)],
    game_pid: Option<u32>,
) -> Result<()> {
    let sessions = enumerate(endpoint)?;
    // Specific targets claim sessions first. Media is deliberately evaluated last as the
    // catch-all, and Aux is unassigned until configurable targets are added.
    for session in &sessions {
        for (channel, level, muted) in channel_states
            .iter()
            .filter(|(channel, _, _)| *channel != Channel::Media)
            .chain(
                channel_states
                    .iter()
                    .filter(|(channel, _, _)| *channel == Channel::Media),
            )
        {
            if matches_target(&target_for(*channel, game_pid), session) {
                unsafe {
                    session
                        .volume
                        .SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null())?;
                    session.volume.SetMute(*muted, std::ptr::null())?;
                }
                // A session belongs to exactly one channel, but a process may own several
                // sessions; each of those sessions must receive the same channel volume.
                break;
            }
        }
    }
    Ok(())
}

/// Returns the loudest session peak owned by each output channel on one endpoint.
pub fn read_channel_peaks(
    endpoint: &IMMDevice,
    channels: &[Channel],
    game_pid: Option<u32>,
) -> Result<std::collections::HashMap<Channel, f32>> {
    let sessions = enumerate(endpoint)?;
    let mut peaks = channels
        .iter()
        .copied()
        .map(|channel| (channel, 0.0_f32))
        .collect::<std::collections::HashMap<_, _>>();
    for session in &sessions {
        if let Some(channel) = owning_channel(channels, game_pid, session) {
            let peak = unsafe { session.meter.GetPeakValue()? }.clamp(0.0, 1.0);
            peaks
                .entry(channel)
                .and_modify(|current| *current = current.max(peak));
        }
    }
    Ok(peaks)
}

/// One app session as the engine bridge sees it: who owns it, which channel that makes it, and
/// its live meter.
pub struct SessionMeter {
    pub pid: u32,
    pub channel: Option<Channel>,
    pub meter: IAudioMeterInformation,
}

/// Every app session on an endpoint with the output channel it belongs to.
pub fn session_meters(endpoint: &IMMDevice, game_pid: Option<u32>) -> Result<Vec<SessionMeter>> {
    const OUTPUTS: [Channel; 4] = [Channel::Game, Channel::Chat, Channel::Media, Channel::Aux];
    Ok(enumerate(endpoint)?
        .into_iter()
        .map(|session| SessionMeter {
            pid: session.pid,
            channel: owning_channel(&OUTPUTS, game_pid, &session),
            meter: session.meter,
        })
        .collect())
}

fn owning_channel(
    channels: &[Channel],
    game_pid: Option<u32>,
    session: &Session,
) -> Option<Channel> {
    channels
        .iter()
        .filter(|channel| **channel != Channel::Media)
        .chain(
            channels
                .iter()
                .filter(|channel| **channel == Channel::Media),
        )
        .copied()
        .find(|channel| matches_target(&target_for(*channel, game_pid), session))
}

fn matches_target(target: &ChannelTarget, session: &Session) -> bool {
    match target {
        ChannelTarget::ProcessId(pid) => session.pid == *pid,
        ChannelTarget::ProcessNames(names) => session.process_name.as_deref().is_some_and(|name| {
            names
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(name))
        }),
        ChannelTarget::Unclaimed => true,
        ChannelTarget::None => false,
    }
}

fn enumerate(endpoint: &IMMDevice) -> Result<Vec<Session>> {
    unsafe {
        let manager: IAudioSessionManager2 = endpoint
            .Activate(CLSCTX_ALL, None)
            .context("activate audio session manager")?;
        let enumerator = manager
            .GetSessionEnumerator()
            .context("get audio session enumerator")?;
        let mut sessions = Vec::new();
        for index in 0..enumerator.GetCount()? {
            let control = enumerator.GetSession(index)?;
            let control2: IAudioSessionControl2 = control.cast()?;
            let pid = control2.GetProcessId()?;
            // PID zero is the synthetic system-sounds session, not an owning application.
            if pid == 0 {
                continue;
            }
            let volume: ISimpleAudioVolume = control2.cast()?;
            let meter: IAudioMeterInformation = control2.cast()?;
            sessions.push(Session {
                pid,
                process_name: process_name(pid).ok(),
                volume,
                meter,
            });
        }
        Ok(sessions)
    }
}

fn process_name(pid: u32) -> Result<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid)
            .context("open audio-session process")?;
        let mut buffer = vec![0u16; 32_768];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        result.context("query audio-session process name")?;
        let path = String::from_utf16(&buffer[..length as usize])?;
        Ok(path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(path.as_str())
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_targets_are_disjoint_by_precedence() {
        assert_eq!(
            target_for(Channel::Game, Some(42)),
            ChannelTarget::ProcessId(42)
        );
        assert_eq!(
            target_for(Channel::Chat, Some(42)),
            ChannelTarget::ProcessNames(CHAT_PROCESS_NAMES)
        );
        assert_eq!(
            target_for(Channel::Media, Some(42)),
            ChannelTarget::Unclaimed
        );
        assert_eq!(target_for(Channel::Aux, Some(42)), ChannelTarget::None);
    }
}
