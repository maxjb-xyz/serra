//! File logging for field diagnostics: daily-rotated `serra.log.YYYY-MM-DD` files in the app's
//! log directory (`%LOCALAPPDATA%\com.serra.app\logs` on Windows), plus stderr in debug builds.
//! Panics are logged before the default hook runs so crashes leave a trace on disk.

use anyhow::{Context, Result};
use std::path::Path;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::prelude::*;
use tracing_subscriber::{fmt, EnvFilter};

/// How many daily log files to keep.
const MAX_LOG_FILES: usize = 7;

/// Installs the global subscriber and panic hook. Keep the returned guard alive for the whole
/// process; dropping it flushes and stops the background writer.
pub fn init(log_dir: &Path) -> Result<WorkerGuard> {
    std::fs::create_dir_all(log_dir)
        .with_context(|| format!("create log directory {}", log_dir.display()))?;
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("serra.log")
        .max_log_files(MAX_LOG_FILES)
        .build(log_dir)
        .context("create rolling log file")?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_env("SERRA_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let file_layer = fmt::layer().with_ansi(false).with_writer(writer);
    let stderr_layer = cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr));
    tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .context("install log subscriber")?;
    install_panic_hook();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "Serra starting");
    Ok(guard)
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown".to_owned());
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".to_owned());
        tracing::error!(%location, %message, "panic");
        default_hook(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_log_file_into_the_directory() {
        let dir = std::env::temp_dir().join(format!("serra-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let guard = init(&dir).expect("logging initializes");
        tracing::warn!("hello from the test");
        drop(guard);
        let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(entries.len(), 1);
        let content = std::fs::read_to_string(entries[0].path()).unwrap();
        assert!(content.contains("hello from the test"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
