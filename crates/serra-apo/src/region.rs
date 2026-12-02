//! Mapping the shared region.
//!
//! The APO (LocalService, session 0) creates the section in the global namespace, which a normal
//! user process can't do. Serra (the user's session) opens it. The DACL lets any local process
//! read and write it, including audiodg's write-restricted token and low-integrity callers: the
//! region only carries meters and EQ settings, and every value read from it is clamped by
//! serra-dsp, so the worst a hostile writer can do is change the sound.

use serra_dsp::shared::{SharedRegion, REGION_BYTES, SECTION_NAME};
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE,
    MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
};

/// Everyone, write-restricted code, app containers and SYSTEM get full access; low-integrity
/// processes may write.
const SDDL: &str = "D:(A;;GA;;;WD)(A;;GA;;;WR)(A;;GA;;;AC)(A;;GA;;;SY)S:(ML;;NW;;;LW)";

/// A mapped view of the region. Unmaps on drop.
pub(crate) struct MappedRegion {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

// The view is plain shared memory made only of atomics.
unsafe impl Send for MappedRegion {}
unsafe impl Sync for MappedRegion {}

impl MappedRegion {
    pub fn region(&self) -> &SharedRegion {
        // SAFETY: the view is at least REGION_BYTES long, page-aligned, zero-initialised by the
        // OS, and SharedRegion consists solely of atomics, for which any bit pattern is valid.
        unsafe { &*(self.view.Value as *const SharedRegion) }
    }

    fn map(handle: HANDLE) -> windows::core::Result<Self> {
        let view =
            unsafe { MapViewOfFile(handle, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, REGION_BYTES) };
        if view.Value.is_null() {
            let error = windows::core::Error::from_win32();
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Err(error);
        }
        let mapped = Self { handle, view };
        mapped.region().init();
        Ok(mapped)
    }
}

impl Drop for MappedRegion {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.handle);
        }
    }
}

/// APO side: create (or open, if another audiodg instance already did) the region.
pub(crate) fn create_region() -> windows::core::Result<MappedRegion> {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from(SDDL),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    let handle = unsafe {
        CreateFileMappingW(
            HANDLE(-1isize as _),
            Some(&attributes),
            PAGE_READWRITE,
            0,
            REGION_BYTES as u32,
            &HSTRING::from(SECTION_NAME),
        )
    };
    unsafe {
        let _ = LocalFree(HLOCAL(descriptor.0));
    }
    MappedRegion::map(handle?)
}
