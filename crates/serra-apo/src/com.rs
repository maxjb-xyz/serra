//! DLL exports: class factory and self-registration.
//!
//! `regsvr32 serra_apo.dll` (run elevated by Serra's installer) registers the COM class and the
//! APO with the audio engine. Enabling it on a particular output device is a separate step,
//! done by Serra's endpoint installer, because it means editing that device's effect chain.

use crate::apo::{registration_properties, SerraApo};
use crate::{CLSID_SERRA_APO, CLSID_SERRA_APO_STR, FRIENDLY_NAME};
use std::ffi::c_void;
use windows::core::{implement, IUnknown, Interface, Result, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    BOOL, CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, HMODULE, MAX_PATH, S_FALSE,
    S_OK,
};
use windows::Win32::Media::Audio::Apo::IAudioProcessingObject;
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows::Win32::System::Registry::{
    RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CLASSES_ROOT, KEY_WRITE, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Option<&IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        if ppvobject.is_null() || riid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *ppvobject = std::ptr::null_mut() };
        if punkouter.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let unknown: IUnknown = SerraApo::new().into();
        unsafe { unknown.query(riid, ppvobject).ok() }
    }

    fn LockServer(&self, _flock: BOOL) -> Result<()> {
        Ok(())
    }
}

#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_POINTER;
    }
    *ppv = std::ptr::null_mut();
    if *rclsid != CLSID_SERRA_APO {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory.into();
    factory.query(riid, ppv)
}

/// The audio engine keeps APO DLLs loaded; never offer to unload while instances may exist.
#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

fn module_path() -> Result<String> {
    let mut module = HMODULE::default();
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(module_path as *const u16),
            &mut module,
        )?;
    }
    let mut buffer = [0u16; MAX_PATH as usize * 4];
    let len = unsafe { GetModuleFileNameW(module, &mut buffer) } as usize;
    if len == 0 {
        return Err(windows::core::Error::from_win32());
    }
    Ok(String::from_utf16_lossy(&buffer[..len]))
}

fn create_key(parent: HKEY, path: &str) -> Result<HKEY> {
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            parent,
            &HSTRING::from(path),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
        .ok()?;
    }
    Ok(key)
}

fn set_string(key: HKEY, name: Option<&str>, value: &str) -> Result<()> {
    let wide: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };
    let name = name.map(HSTRING::from);
    unsafe {
        RegSetValueExW(
            key,
            name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())),
            0,
            REG_SZ,
            Some(bytes),
        )
        .ok()
    }
}

fn set_dword(key: HKEY, name: &str, value: u32) -> Result<()> {
    unsafe {
        RegSetValueExW(
            key,
            &HSTRING::from(name),
            0,
            REG_DWORD,
            Some(&value.to_le_bytes()),
        )
        .ok()
    }
}

fn guid_string(guid: &GUID) -> String {
    format!("{{{guid:?}}}").to_uppercase()
}

fn register() -> Result<()> {
    let path = module_path()?;
    let class = create_key(HKEY_CLASSES_ROOT, &format!("CLSID\\{CLSID_SERRA_APO_STR}"))?;
    set_string(class, None, FRIENDLY_NAME)?;
    let server = create_key(class, "InprocServer32")?;
    set_string(server, None, &path)?;
    set_string(server, Some("ThreadingModel"), "Both")?;

    let props = registration_properties();
    let apo = create_key(
        HKEY_CLASSES_ROOT,
        &format!("AudioEngine\\AudioProcessingObjects\\{CLSID_SERRA_APO_STR}"),
    )?;
    set_string(apo, Some("FriendlyName"), FRIENDLY_NAME)?;
    set_string(
        apo,
        Some("Copyright"),
        "Serra contributors, GPL-2.0-or-later",
    )?;
    set_dword(apo, "MajorVersion", props.u32MajorVersion)?;
    set_dword(apo, "MinorVersion", props.u32MinorVersion)?;
    set_dword(apo, "Flags", props.Flags.0 as u32)?;
    set_dword(apo, "MinInputConnections", props.u32MinInputConnections)?;
    set_dword(apo, "MaxInputConnections", props.u32MaxInputConnections)?;
    set_dword(apo, "MinOutputConnections", props.u32MinOutputConnections)?;
    set_dword(apo, "MaxOutputConnections", props.u32MaxOutputConnections)?;
    set_dword(apo, "MaxInstances", props.u32MaxInstances)?;
    set_dword(apo, "NumAPOInterfaces", 1)?;
    set_string(
        apo,
        Some("APOInterface0"),
        &guid_string(&IAudioProcessingObject::IID),
    )?;
    Ok(())
}

fn unregister() -> Result<()> {
    for path in [
        format!("CLSID\\{CLSID_SERRA_APO_STR}"),
        format!("AudioEngine\\AudioProcessingObjects\\{CLSID_SERRA_APO_STR}"),
    ] {
        let _ = unsafe { RegDeleteTreeW(HKEY_CLASSES_ROOT, &HSTRING::from(path)) };
    }
    Ok(())
}

#[no_mangle]
extern "system" fn DllRegisterServer() -> HRESULT {
    match register() {
        Ok(()) => S_OK,
        Err(error) => error.code(),
    }
}

#[no_mangle]
extern "system" fn DllUnregisterServer() -> HRESULT {
    match unregister() {
        Ok(()) => S_OK,
        Err(error) => error.code(),
    }
}
