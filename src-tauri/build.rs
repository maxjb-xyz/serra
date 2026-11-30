#[cfg(windows)]
use audionimbus_sys as _;

use std::path::{Path, PathBuf};

fn main() {
    // Build scripts run on the host, so check the *target* OS explicitly. See Cargo.toml for why the
    // Tauri shell is not built for Linux yet.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        stage_phonon_dll();
    }
    if target_os != "linux" {
        tauri_build::build();
    }
}

/// Stages Steam Audio's dynamically linked runtime where Tauri's Windows-only resource config can
/// put it beside the executable. audionimbus-sys installs it under its hashed Cargo OUT_DIR.
fn stage_phonon_dll() {
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo did not set OUT_DIR"));
    let build_dir = out_dir
        .ancestors()
        .find(|path| path.file_name().is_some_and(|name| name == "build"))
        .expect("unexpected Cargo OUT_DIR layout");
    let source = find_phonon_dll(build_dir).unwrap_or_else(|| {
        panic!(
            "audionimbus-sys built without staging phonon.dll under {}; ensure its auto-install feature completed",
            build_dir.display()
        )
    });
    let manifest_dir =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("missing manifest directory"));
    let destination = manifest_dir.join("target/phonon.dll");
    std::fs::create_dir_all(destination.parent().expect("DLL destination has no parent"))
        .expect("failed to create native runtime staging directory");
    std::fs::copy(&source, &destination).unwrap_or_else(|error| {
        panic!(
            "failed to stage {} at {}: {error}",
            source.display(),
            destination.display()
        )
    });
    println!("cargo:rerun-if-changed={}", source.display());
}

fn find_phonon_dll(build_dir: &Path) -> Option<PathBuf> {
    let package_dirs = std::fs::read_dir(build_dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name == "audionimbus-sys" || name.starts_with("audionimbus-sys-")
        });
    for package_dir in package_dirs {
        let direct = package_dir.path().join("out/lib/phonon.dll");
        if direct.is_file() {
            return Some(direct);
        }
        for unit in std::fs::read_dir(package_dir.path())
            .ok()?
            .filter_map(Result::ok)
        {
            let candidate = unit.path().join("out/lib/phonon.dll");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
