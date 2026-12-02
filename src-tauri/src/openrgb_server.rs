//! Starts the OpenRGB server Serra ships with, so RGB keyboards (HyperX and others) work without
//! the user installing or running OpenRGB themselves.
//!
//! If something already listens on OpenRGB's port (the user runs OpenRGB with its SDK server on),
//! Serra uses that and starts nothing. Otherwise it starts its bundled copy headless and stops it
//! when Serra exits.

use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::Mutex;

/// The bundled server process, if Serra started one.
#[derive(Default)]
pub struct OpenRgbServer(Mutex<Option<Child>>);

pub fn bundled_exe(resource_dir: &Path) -> PathBuf {
    resource_dir.join("openrgb").join("OpenRGB.exe")
}

impl OpenRgbServer {
    #[cfg(windows)]
    pub fn start(&self, exe: &Path) {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let address = serra_devices::DEFAULT_OPENRGB_ADDRESS;
        let reachable = address
            .parse()
            .ok()
            .and_then(|address| {
                std::net::TcpStream::connect_timeout(
                    &address,
                    std::time::Duration::from_millis(300),
                )
                .ok()
            })
            .is_some();
        if reachable {
            tracing::info!("using the OpenRGB server already running on {address}");
            return;
        }
        if !exe.is_file() {
            tracing::info!(
                "no bundled OpenRGB at {}; RGB lighting needs OpenRGB",
                exe.display()
            );
            return;
        }
        let port = address.rsplit(':').next().unwrap_or("6742");
        match std::process::Command::new(exe)
            .args(["--server", "--server-port", port])
            .current_dir(exe.parent().unwrap_or(Path::new(".")))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        {
            Ok(child) => {
                tracing::info!("started bundled OpenRGB (pid {})", child.id());
                if let Ok(mut slot) = self.0.lock() {
                    *slot = Some(child);
                }
            }
            Err(error) => tracing::warn!("could not start bundled OpenRGB: {error}"),
        }
    }

    #[cfg(not(windows))]
    pub fn start(&self, _exe: &Path) {}

    /// Stops the server if Serra started it.
    pub fn stop(&self) {
        if let Some(mut child) = self.0.lock().ok().and_then(|mut slot| slot.take()) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
