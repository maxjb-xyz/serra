//! Installs or removes Serra's audio engine. Must run elevated (Serra's installer does this).
//!
//! ```text
//! serra-engine-setup install     copy the APO to Program Files, register it, enable it on every
//!                                active output device, restart Windows Audio
//! serra-engine-setup uninstall   undo all of that
//! serra-engine-setup status      show which output devices have Serra's engine enabled
//!                                (`status --json` prints one JSON array, for the Serra app)
//! ```
//!
//! `install` is safe to run again, for example after plugging in a new headset: it only enables
//! devices that don't have the engine yet, and only restarts Windows Audio if something changed.
//!
//! Enabling works through the endpoint's "composite" stream-effect list, the mechanism Windows
//! uses to chain several stream effects. Serra's APO goes first and whatever the device already
//! had (Realtek, Dolby, THX…) stays in the chain after it, so nothing the user had is lost and
//! uninstalling restores the original list exactly.

#[cfg(not(windows))]
fn main() {
    eprintln!("serra-engine-setup only runs on Windows");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    let command = std::env::args().nth(1).unwrap_or_default();
    let result = match command.as_str() {
        "install" => setup::install(),
        "uninstall" => setup::uninstall(),
        "status" => setup::status(std::env::args().any(|arg| arg == "--json")),
        _ => {
            eprintln!("usage: serra-engine-setup install|uninstall|status");
            std::process::exit(2);
        }
    };
    if let Err(error) = result {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
#[allow(non_snake_case)]
mod setup {
    use serra_apo::CLSID_SERRA_APO_STR;
    use std::path::PathBuf;
    use std::process::Command;
    use windows::core::{
        interface, IUnknown, IUnknown_Vtbl, Result, GUID, HRESULT, PCWSTR, PROPVARIANT, PWSTR,
    };
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::Media::Audio::{
        eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::{
        InitPropVariantFromStringVector, PropVariantToStringVectorAlloc, PropVariantToUInt32,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

    /// Stream-effect CLSID list ("composite FX"), in the endpoint's FX property store.
    const PKEY_COMPOSITE_FX_STREAM_EFFECT: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xd04e05a6_594b_4fb6_a80d_01af5eed7d1d),
        pid: 13,
    };
    /// The older single stream-effect CLSID, which drivers' INFs usually set.
    const PKEY_FX_STREAM_EFFECT: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xd04e05a6_594b_4fb6_a80d_01af5eed7d1d),
        pid: 5,
    };
    /// "Disable all enhancements" / Windows 11 "Audio enhancements: Off".
    const PKEY_AUDIOENDPOINT_DISABLE_SYSFX: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e),
        pid: 5,
    };
    const CLSID_POLICY_CONFIG_CLIENT: GUID =
        GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    /// Windows' (undocumented but stable since Windows 7) endpoint policy interface, used by the
    /// Sound control panel itself to edit endpoint and effect properties through the audio
    /// service, which owns those registry keys.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self, device: PCWSTR, format: *mut *mut core::ffi::c_void) -> HRESULT;
        fn GetDeviceFormat(
            &self,
            device: PCWSTR,
            default: BOOL,
            format: *mut *mut core::ffi::c_void,
        ) -> HRESULT;
        fn ResetDeviceFormat(&self, device: PCWSTR) -> HRESULT;
        fn SetDeviceFormat(
            &self,
            device: PCWSTR,
            endpoint: *const core::ffi::c_void,
            mix: *const core::ffi::c_void,
        ) -> HRESULT;
        fn GetProcessingPeriod(
            &self,
            device: PCWSTR,
            default: BOOL,
            default_period: *mut i64,
            min_period: *mut i64,
        ) -> HRESULT;
        fn SetProcessingPeriod(&self, device: PCWSTR, period: *const i64) -> HRESULT;
        fn GetShareMode(&self, device: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
        fn SetShareMode(&self, device: PCWSTR, mode: *const core::ffi::c_void) -> HRESULT;
        fn GetPropertyValue(
            &self,
            device: PCWSTR,
            fx_store: BOOL,
            key: *const PROPERTYKEY,
            value: *mut PROPVARIANT,
        ) -> HRESULT;
        fn SetPropertyValue(
            &self,
            device: PCWSTR,
            fx_store: BOOL,
            key: *const PROPERTYKEY,
            value: *const PROPVARIANT,
        ) -> HRESULT;
        fn SetDefaultEndpoint(&self, device: PCWSTR, role: i32) -> HRESULT;
        fn SetEndpointVisibility(&self, device: PCWSTR, visible: BOOL) -> HRESULT;
    }

    struct Endpoint {
        id: Vec<u16>,
        name: String,
    }

    impl Endpoint {
        fn pcwstr(&self) -> PCWSTR {
            PCWSTR(self.id.as_ptr())
        }
    }

    fn init() -> Result<IPolicyConfig> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
        }
    }

    fn endpoints() -> Result<Vec<Endpoint>> {
        use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
        use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
        use windows::Win32::System::Com::STGM_READ;
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        let collection = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)? };
        let mut out = Vec::new();
        for index in 0..unsafe { collection.GetCount()? } {
            let device = unsafe { collection.Item(index)? };
            let id = unsafe { device.GetId()? };
            let wide: Vec<u16> = unsafe { id.as_wide() }
                .iter()
                .copied()
                .chain(Some(0))
                .collect();
            unsafe { CoTaskMemFree(Some(id.0 as _)) };
            let name = unsafe {
                device
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
                    .and_then(|value| PropVariantToStringAlloc(&value))
                    .map(|text| {
                        let name = text.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(text.0 as _));
                        name
                    })
                    .unwrap_or_else(|_| "Unknown device".into())
            };
            out.push(Endpoint { id: wide, name });
        }
        Ok(out)
    }

    fn read_strings(policy: &IPolicyConfig, endpoint: &Endpoint, key: &PROPERTYKEY) -> Vec<String> {
        let mut value = PROPVARIANT::default();
        if unsafe { policy.GetPropertyValue(endpoint.pcwstr(), true.into(), key, &mut value) }
            .is_err()
            || value.is_empty()
        {
            return Vec::new();
        }
        let mut list: *mut PWSTR = std::ptr::null_mut();
        let mut count = 0u32;
        if unsafe { PropVariantToStringVectorAlloc(&value, &mut list, &mut count) }.is_err() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for index in 0..count as usize {
            unsafe {
                let item = *list.add(index);
                out.push(item.to_string().unwrap_or_default());
                CoTaskMemFree(Some(item.0 as _));
            }
        }
        unsafe { CoTaskMemFree(Some(list as _)) };
        out.retain(|s| !s.is_empty());
        out
    }

    fn write_strings(
        policy: &IPolicyConfig,
        endpoint: &Endpoint,
        key: &PROPERTYKEY,
        values: &[String],
    ) -> Result<()> {
        let wide: Vec<Vec<u16>> = values
            .iter()
            .map(|v| v.encode_utf16().chain(Some(0)).collect())
            .collect();
        let pointers: Vec<PCWSTR> = wide.iter().map(|w| PCWSTR(w.as_ptr())).collect();
        let value = unsafe { InitPropVariantFromStringVector(Some(&pointers))? };
        unsafe { policy.SetPropertyValue(endpoint.pcwstr(), true.into(), key, &value) }.ok()
    }

    fn is_serra(clsid: &str) -> bool {
        clsid.eq_ignore_ascii_case(CLSID_SERRA_APO_STR)
    }

    /// The stream-effect chain the endpoint runs today: the composite list if present, else
    /// the driver's single legacy effect.
    fn current_chain(policy: &IPolicyConfig, endpoint: &Endpoint) -> Vec<String> {
        let composite = read_strings(policy, endpoint, &PKEY_COMPOSITE_FX_STREAM_EFFECT);
        if !composite.is_empty() {
            return composite;
        }
        read_strings(policy, endpoint, &PKEY_FX_STREAM_EFFECT)
    }

    fn enhancements_disabled(policy: &IPolicyConfig, endpoint: &Endpoint) -> bool {
        let mut value = PROPVARIANT::default();
        unsafe {
            policy
                .GetPropertyValue(
                    endpoint.pcwstr(),
                    false.into(),
                    &PKEY_AUDIOENDPOINT_DISABLE_SYSFX,
                    &mut value,
                )
                .is_ok()
                && PropVariantToUInt32(&value).unwrap_or(0) != 0
        }
    }

    fn install_dir() -> PathBuf {
        let base = std::env::var_os("ProgramFiles").unwrap_or_else(|| "C:\\Program Files".into());
        PathBuf::from(base).join("Serra").join("AudioEngine")
    }

    /// Copies the APO next to this tool into Program Files, where audiodg (LocalService) can
    /// read it. A loaded old copy is renamed aside first; Windows allows renaming in-use DLLs.
    /// Returns whether the installed copy changed.
    fn deploy_dll() -> std::io::Result<(PathBuf, bool)> {
        let source = std::env::current_exe()?
            .parent()
            .map(|dir| dir.join("serra_apo.dll"))
            .ok_or_else(|| std::io::Error::other("can't locate serra_apo.dll"))?;
        let dir = install_dir();
        std::fs::create_dir_all(&dir)?;
        let target = dir.join("serra_apo.dll");
        if std::fs::read(&target).ok() == Some(std::fs::read(&source)?) {
            return Ok((target, false));
        }
        if target.exists() {
            let aside = dir.join(format!("serra_apo.{}.old", std::process::id()));
            let _ = std::fs::rename(&target, aside);
        }
        std::fs::copy(&source, &target)?;
        // Clean up copies left aside by earlier installs (fails harmlessly while still loaded).
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if entry.path().extension().is_some_and(|ext| ext == "old") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        Ok((target, true))
    }

    fn regsvr32(dll: &std::path::Path, unregister: bool) -> std::io::Result<()> {
        let mut command = Command::new("regsvr32");
        command.arg("/s");
        if unregister {
            command.arg("/u");
        }
        let status = command.arg(dll).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other(format!("regsvr32 failed: {status}")))
        }
    }

    fn restart_audio() {
        // The engine reads effect chains when a device's graph is built; restarting Windows
        // Audio rebuilds every graph so the change applies without a reboot.
        let _ = Command::new("net")
            .args(["stop", "audiosrv", "/y"])
            .status();
        let _ = Command::new("net").args(["start", "audiosrv"]).status();
    }

    pub fn install() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (dll, mut changed) = deploy_dll()?;
        regsvr32(&dll, false)?;
        println!("registered {}", dll.display());
        let policy = init()?;
        for endpoint in endpoints()? {
            let mut chain = current_chain(&policy, &endpoint);
            if chain.iter().any(|clsid| is_serra(clsid)) {
                println!("  {}: already enabled", endpoint.name);
                continue;
            }
            chain.insert(0, CLSID_SERRA_APO_STR.to_owned());
            match write_strings(&policy, &endpoint, &PKEY_COMPOSITE_FX_STREAM_EFFECT, &chain) {
                Ok(()) => {
                    changed = true;
                    println!(
                        "  {}: enabled ({} effects in chain)",
                        endpoint.name,
                        chain.len()
                    )
                }
                Err(error) => println!("  {}: FAILED: {error}", endpoint.name),
            }
            if enhancements_disabled(&policy, &endpoint) {
                println!(
                    "  {}: note: \"Audio enhancements\" is off for this device, so Windows skips all effects (Serra's EQ too). Turn it on in Sound settings to use Serra's EQ here.",
                    endpoint.name
                );
            }
        }
        if changed {
            restart_audio();
        } else {
            println!("nothing changed; Windows Audio was not restarted");
        }
        Ok(())
    }

    pub fn uninstall() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = init()?;
        for endpoint in endpoints()? {
            let composite = read_strings(&policy, &endpoint, &PKEY_COMPOSITE_FX_STREAM_EFFECT);
            if !composite.iter().any(|clsid| is_serra(clsid)) {
                continue;
            }
            let rest: Vec<String> = composite.into_iter().filter(|c| !is_serra(c)).collect();
            match write_strings(&policy, &endpoint, &PKEY_COMPOSITE_FX_STREAM_EFFECT, &rest) {
                Ok(()) => println!("  {}: disabled", endpoint.name),
                Err(error) => println!("  {}: FAILED: {error}", endpoint.name),
            }
        }
        let dll = install_dir().join("serra_apo.dll");
        if dll.exists() {
            let _ = regsvr32(&dll, true);
        }
        restart_audio();
        // Remove the DLL now that audiodg has restarted without it.
        let _ = std::fs::remove_file(&dll);
        Ok(())
    }

    pub fn status(json: bool) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = init()?;
        let mut rows = Vec::new();
        for endpoint in endpoints()? {
            let chain = current_chain(&policy, &endpoint);
            let enabled = chain.iter().any(|clsid| is_serra(clsid));
            if json {
                rows.push(format!(
                    "{{\"id\":{},\"name\":{},\"enabled\":{enabled},\"enhancementsOff\":{}}}",
                    json_string(&String::from_utf16_lossy(
                        endpoint.id.strip_suffix(&[0]).unwrap_or(&endpoint.id)
                    )),
                    json_string(&endpoint.name),
                    enhancements_disabled(&policy, &endpoint)
                ));
                continue;
            }
            let note = if enhancements_disabled(&policy, &endpoint) {
                " (audio enhancements are off)"
            } else {
                ""
            };
            println!(
                "{}: {}{note}; chain: {}",
                endpoint.name,
                if enabled { "enabled" } else { "not enabled" },
                if chain.is_empty() {
                    "none".into()
                } else {
                    chain.join(", ")
                }
            );
        }
        if json {
            println!("[{}]", rows.join(","));
        }
        Ok(())
    }

    fn json_string(text: &str) -> String {
        let mut out = String::from("\"");
        for ch in text.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
                ch => out.push(ch),
            }
        }
        out.push('"');
        out
    }
}
