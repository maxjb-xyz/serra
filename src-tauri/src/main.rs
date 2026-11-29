// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "linux"))]
fn main() {
    serra_lib::run();
}

#[cfg(target_os = "linux")]
fn main() {
    eprintln!(
        "Serra's desktop shell is Windows-first; Linux support is planned for a later release."
    );
    std::process::exit(1);
}
