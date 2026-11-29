fn main() {
    // Build scripts run on the host, so check the *target* OS explicitly. See Cargo.toml for why the
    // Tauri shell is not built for Linux yet.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        tauri_build::build();
    }
}
