//! Turning Serra's audio engine on from inside the app.
//!
//! The installer runs `serra-engine-setup install` once. Devices plugged in later (a new headset,
//! a dock) don't have the engine yet, so the app can ask for it: it reads each output device's
//! state with `serra-engine-setup status --json`, which needs no admin rights, and runs `install`
//! through a Windows admin prompt when the user asks. `install` only touches devices that are
//! missing the engine.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineDevice {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Windows' "Audio enhancements" is off, so the device skips every effect, Serra's too.
    pub enhancements_off: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    /// The setup tool shipped with this install. False in dev builds and on other platforms.
    pub available: bool,
    pub devices: Vec<EngineDevice>,
}

impl EngineStatus {
    pub fn unavailable() -> Self {
        Self {
            available: false,
            devices: Vec::new(),
        }
    }
}

/// Where the installer puts the setup tool and the APO, inside Serra's resource folder.
pub fn setup_exe(resource_dir: &Path) -> PathBuf {
    resource_dir.join("engine").join("serra-engine-setup.exe")
}

pub fn parse_status(json: &str) -> Result<EngineStatus> {
    Ok(EngineStatus {
        available: true,
        devices: serde_json::from_str(json.trim())?,
    })
}

#[cfg(windows)]
pub fn status(exe: &Path) -> Result<EngineStatus> {
    use anyhow::{bail, Context};
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if !exe.is_file() {
        return Ok(EngineStatus::unavailable());
    }
    let output = std::process::Command::new(exe)
        .args(["status", "--json"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .with_context(|| format!("could not run {}", exe.display()))?;
    if !output.status.success() {
        bail!(
            "engine status failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    parse_status(&String::from_utf8_lossy(&output.stdout))
}

/// Runs `install` elevated. Windows shows its admin prompt; declining it is an error.
#[cfg(windows)]
pub fn enable(exe: &Path) -> Result<()> {
    use anyhow::{anyhow, bail};
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    if !exe.is_file() {
        bail!("Serra's audio engine isn't included in this build");
    }
    let verb = HSTRING::from("runas");
    let file = HSTRING::from(exe.as_os_str());
    let parameters = HSTRING::from("install");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
        .map_err(|error| anyhow!("the admin prompt was declined or failed: {error}"))?;
    if info.hProcess.is_invalid() {
        bail!("Windows didn't start the engine setup");
    }
    let mut code = 0u32;
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        let read = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        read?;
    }
    if code != 0 {
        bail!("engine setup failed (exit code {code})");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn status(_exe: &Path) -> Result<EngineStatus> {
    Ok(EngineStatus::unavailable())
}

#[cfg(not(windows))]
pub fn enable(_exe: &Path) -> Result<()> {
    anyhow::bail!("Serra's audio engine is Windows-only")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_setup_tools_json() {
        let status = parse_status(
            r#"[{"id":"{0.0.0.00000000}.{a}","name":"Headset \"Pro\"","enabled":true,"enhancementsOff":false},
                {"id":"{0.0.0.00000000}.{b}","name":"Speakers","enabled":false,"enhancementsOff":true}]
            "#,
        )
        .unwrap();
        assert!(status.available);
        assert_eq!(status.devices[0].name, "Headset \"Pro\"");
        assert!(!status.devices[1].enabled);
        assert!(status.devices[1].enhancements_off);
    }
}
