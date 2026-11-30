//! Game discovery and process watching for Serra.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DetectionError {
    #[error("the game watcher could not be started: {0}")]
    WatcherStart(#[source] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GameId(pub String);

impl GameId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SteamAppId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameCatalogEntry {
    pub game_id: GameId,
    pub display_name: String,
    pub exe_names: Vec<String>,
    pub steam_app_id: Option<SteamAppId>,
    pub window_title_patterns: Vec<String>,
}

pub type GameCatalog = Vec<GameCatalogEntry>;

/// Returns Serra's initial set of recognized games.
///
/// The executable names are plausible defaults and must be verified against real installs before
/// shipping.
pub fn starter_catalog() -> GameCatalog {
    vec![
        entry(
            "valorant",
            "Valorant",
            &["VALORANT-Win64-Shipping.exe"],
            None,
            &["VALORANT"],
        ),
        entry(
            "cs2",
            "Counter-Strike 2",
            &["cs2.exe"],
            Some(730),
            &["Counter-Strike 2"],
        ),
        entry(
            "apex-legends",
            "Apex Legends",
            &["r5apex.exe"],
            Some(1172470),
            &["Apex Legends"],
        ),
        entry(
            "fortnite",
            "Fortnite",
            &["FortniteClient-Win64-Shipping.exe"],
            None,
            &["Fortnite"],
        ),
        entry(
            "call-of-duty",
            "Call of Duty",
            &["cod.exe", "ModernWarfare.exe"],
            Some(1938090),
            &["Call of Duty", "Modern Warfare", "Warzone"],
        ),
    ]
}

fn entry(
    id: &str,
    display_name: &str,
    exe_names: &[&str],
    steam_app_id: Option<u32>,
    window_titles: &[&str],
) -> GameCatalogEntry {
    GameCatalogEntry {
        game_id: GameId::new(id),
        display_name: display_name.to_owned(),
        exe_names: exe_names.iter().map(|value| (*value).to_owned()).collect(),
        steam_app_id: steam_app_id.map(SteamAppId),
        window_title_patterns: window_titles
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedGame {
    pub game_id: GameId,
    pub pid: u32,
    pub window_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetectionEvent {
    GameLaunched(DetectedGame),
    GameExited(GameId),
    ForegroundChanged(Option<GameId>),
}

pub trait GameDetector {
    fn scan_running_processes(&self) -> Result<Vec<DetectedGame>>;
    fn current_foreground_game(&self) -> Result<Option<GameId>>;
    fn subscribe(&self, callback: impl Fn(DetectionEvent) + Send + 'static) -> Result<()>;
}

pub fn match_process_to_catalog(exe_name: &str, catalog: &GameCatalog) -> Option<GameId> {
    let file_name = exe_name.rsplit(['/', '\\']).next().unwrap_or(exe_name);
    catalog.iter().find_map(|entry| {
        entry
            .exe_names
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(file_name))
            .then(|| entry.game_id.clone())
    })
}

pub fn match_window_title_to_catalog(title: &str, catalog: &GameCatalog) -> Option<GameId> {
    let title = title.to_lowercase();
    catalog.iter().find_map(|entry| {
        entry
            .window_title_patterns
            .iter()
            .any(|pattern| title.contains(&pattern.to_lowercase()))
            .then(|| entry.game_id.clone())
    })
}

/// Resolves the signals available to the live process watcher in priority order. An executable
/// match is authoritative; a visible top-level window title is only a fallback.
pub fn match_process_observation(
    exe_name: &str,
    window_title: Option<&str>,
    catalog: &GameCatalog,
) -> Option<GameId> {
    match_process_to_catalog(exe_name, catalog)
        .or_else(|| window_title.and_then(|title| match_window_title_to_catalog(title, catalog)))
}

pub fn resolve_foreground_among(
    candidates: &[DetectedGame],
    foreground_pid: Option<u32>,
) -> Option<GameId> {
    foreground_pid
        .and_then(|pid| candidates.iter().find(|game| game.pid == pid))
        .or_else(|| candidates.first())
        .map(|game| game.game_id.clone())
}

pub fn preset_path_for_game(game_id: &GameId, presets_dir: &Path) -> Option<PathBuf> {
    let path = presets_dir.join(format!("{}.json", game_id.0));
    let found = path.is_file();
    tracing::trace!(game_id = %game_id.0, path = %path.display(), found, "looked up game preset");
    found.then_some(path)
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;
    use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible,
    };

    const POLL_INTERVAL: Duration = Duration::from_secs(1);

    #[derive(Debug, Clone)]
    pub struct WindowsProcessWatcher {
        catalog: Arc<GameCatalog>,
    }

    impl WindowsProcessWatcher {
        pub fn new(catalog: GameCatalog) -> Self {
            Self {
                catalog: Arc::new(catalog),
            }
        }

        fn foreground_pid() -> Option<u32> {
            let window = unsafe { GetForegroundWindow() };
            if window.0.is_null() {
                return None;
            }
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
            (pid != 0).then_some(pid)
        }
    }

    impl Default for WindowsProcessWatcher {
        fn default() -> Self {
            Self::new(starter_catalog())
        }
    }

    impl GameDetector for WindowsProcessWatcher {
        fn scan_running_processes(&self) -> Result<Vec<DetectedGame>> {
            enumerate_processes(&self.catalog)
        }

        fn current_foreground_game(&self) -> Result<Option<GameId>> {
            Ok(resolve_foreground_among(
                &self.scan_running_processes()?,
                Self::foreground_pid(),
            ))
        }

        fn subscribe(&self, callback: impl Fn(DetectionEvent) + Send + 'static) -> Result<()> {
            let catalog = Arc::clone(&self.catalog);
            thread::Builder::new()
                .name("serra-game-detect".to_owned())
                .spawn(move || {
                    let mut previous = HashMap::<u32, DetectedGame>::new();
                    let mut previous_foreground = None;
                    loop {
                        if let Ok(games) = enumerate_processes(&catalog) {
                            let current: HashMap<_, _> =
                                games.iter().cloned().map(|game| (game.pid, game)).collect();
                            for (pid, game) in &current {
                                if !previous.contains_key(pid) {
                                    callback(DetectionEvent::GameLaunched(game.clone()));
                                }
                            }
                            for (pid, game) in &previous {
                                if !current.contains_key(pid) {
                                    callback(DetectionEvent::GameExited(game.game_id.clone()));
                                }
                            }
                            let foreground_pid = Self::foreground_pid();
                            let foreground = foreground_pid.and_then(|pid| {
                                games
                                    .iter()
                                    .find(|game| game.pid == pid)
                                    .map(|game| game.game_id.clone())
                            });
                            if foreground != previous_foreground {
                                callback(DetectionEvent::ForegroundChanged(foreground.clone()));
                                previous_foreground = foreground;
                            }
                            previous = current;
                        }
                        thread::sleep(POLL_INTERVAL);
                    }
                })
                .map_err(DetectionError::WatcherStart)?;
            Ok(())
        }
    }

    struct Snapshot(HANDLE);

    impl Drop for Snapshot {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0).ok() };
        }
    }

    unsafe extern "system" fn collect_window_title(window: HWND, context: LPARAM) -> BOOL {
        if !unsafe { IsWindowVisible(window) }.as_bool() {
            return true.into();
        }
        let length = unsafe { GetWindowTextLengthW(window) };
        if length <= 0 {
            return true.into();
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        if pid == 0 {
            return true.into();
        }
        let mut title = vec![0_u16; length as usize + 1];
        let copied = unsafe { GetWindowTextW(window, &mut title) };
        if copied > 0 {
            let titles = unsafe { &mut *(context.0 as *mut HashMap<u32, String>) };
            titles
                .entry(pid)
                .or_insert_with(|| String::from_utf16_lossy(&title[..copied as usize]));
        }
        true.into()
    }

    fn visible_window_titles() -> Result<HashMap<u32, String>> {
        let mut titles = HashMap::new();
        let context = LPARAM((&mut titles as *mut HashMap<u32, String>) as isize);
        unsafe { EnumWindows(Some(collect_window_title), context)? };
        Ok(titles)
    }

    fn enumerate_processes(catalog: &GameCatalog) -> Result<Vec<DetectedGame>> {
        // Steam AppID is intentionally not consulted here. Windows has no supported API that
        // maps an arbitrary running process to a Steam AppID, child-process environments cannot
        // be read through Win32, and marker/manifest files do not reliably establish ownership.
        let snapshot = Snapshot(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? });
        let window_titles = visible_window_titles()?;
        let mut process = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut games = Vec::new();
        if unsafe { Process32FirstW(snapshot.0, &mut process) }.is_err() {
            return Ok(games);
        }
        loop {
            let length = process
                .szExeFile
                .iter()
                .position(|character| *character == 0)
                .unwrap_or(process.szExeFile.len());
            let exe_name = String::from_utf16_lossy(&process.szExeFile[..length]);
            let window_title = window_titles.get(&process.th32ProcessID);
            if let Some(game_id) =
                match_process_observation(&exe_name, window_title.map(String::as_str), catalog)
            {
                games.push(DetectedGame {
                    game_id,
                    pid: process.th32ProcessID,
                    window_title: window_title.cloned(),
                });
            }
            if unsafe { Process32NextW(snapshot.0, &mut process) }.is_err() {
                break;
            }
        }
        Ok(games)
    }
}

#[cfg(windows)]
pub use platform::WindowsProcessWatcher;

mod mock {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Subscriber = Box<dyn Fn(DetectionEvent) + Send>;

    #[derive(Clone)]
    pub struct MockProcessWatcher {
        processes: Arc<Mutex<Vec<DetectedGame>>>,
        foreground_pid: Arc<Mutex<Option<u32>>>,
        subscribers: Arc<Mutex<Vec<Subscriber>>>,
    }

    impl MockProcessWatcher {
        pub fn new(processes: Vec<DetectedGame>) -> Self {
            Self {
                processes: Arc::new(Mutex::new(processes)),
                foreground_pid: Arc::new(Mutex::new(None)),
                subscribers: Arc::new(Mutex::new(Vec::new())),
            }
        }

        pub fn launch(&self, game: DetectedGame) {
            self.processes
                .lock()
                .expect("process lock poisoned")
                .push(game.clone());
            self.emit(DetectionEvent::GameLaunched(game));
        }

        pub fn exit(&self, pid: u32) {
            let mut processes = self.processes.lock().expect("process lock poisoned");
            if let Some(index) = processes.iter().position(|game| game.pid == pid) {
                let game = processes.remove(index);
                drop(processes);
                self.emit(DetectionEvent::GameExited(game.game_id));
            }
        }

        pub fn set_foreground_pid(&self, pid: Option<u32>) {
            *self
                .foreground_pid
                .lock()
                .expect("foreground lock poisoned") = pid;
            let game_id = pid.and_then(|pid| {
                self.processes
                    .lock()
                    .expect("process lock poisoned")
                    .iter()
                    .find(|game| game.pid == pid)
                    .map(|game| game.game_id.clone())
            });
            self.emit(DetectionEvent::ForegroundChanged(game_id));
        }

        fn emit(&self, event: DetectionEvent) {
            for subscriber in self
                .subscribers
                .lock()
                .expect("subscriber lock poisoned")
                .iter()
            {
                subscriber(event.clone());
            }
        }
    }

    impl Default for MockProcessWatcher {
        fn default() -> Self {
            Self::new(Vec::new())
        }
    }

    impl GameDetector for MockProcessWatcher {
        fn scan_running_processes(&self) -> Result<Vec<DetectedGame>> {
            Ok(self
                .processes
                .lock()
                .expect("process lock poisoned")
                .clone())
        }

        fn current_foreground_game(&self) -> Result<Option<GameId>> {
            let processes = self.processes.lock().expect("process lock poisoned");
            let foreground = *self
                .foreground_pid
                .lock()
                .expect("foreground lock poisoned");
            Ok(resolve_foreground_among(&processes, foreground))
        }

        fn subscribe(&self, callback: impl Fn(DetectionEvent) + Send + 'static) -> Result<()> {
            self.subscribers
                .lock()
                .expect("subscriber lock poisoned")
                .push(Box::new(callback));
            Ok(())
        }
    }
}

pub use mock::MockProcessWatcher;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_executable_case_insensitively_and_strips_paths() {
        let catalog = starter_catalog();
        assert_eq!(
            match_process_to_catalog("CS2.EXE", &catalog),
            Some(GameId::new("cs2"))
        );
        assert_eq!(
            match_process_to_catalog(
                r"C:\Riot Games\VALORANT\live\VALORANT-Win64-Shipping.exe",
                &catalog
            ),
            Some(GameId::new("valorant"))
        );
        assert_eq!(
            match_process_to_catalog("/games/Apex/R5APEX.exe", &catalog),
            Some(GameId::new("apex-legends"))
        );
        assert_eq!(match_process_to_catalog("notepad.exe", &catalog), None);
    }

    #[test]
    fn matches_window_title_as_a_case_insensitive_fallback() {
        let catalog = starter_catalog();
        assert_eq!(
            match_window_title_to_catalog("playing WARZONE with friends", &catalog),
            Some(GameId::new("call-of-duty"))
        );
        assert_eq!(
            match_window_title_to_catalog("Untitled - Notepad", &catalog),
            None
        );
    }

    #[test]
    fn live_observation_prefers_executable_then_falls_back_to_window_title() {
        let catalog = starter_catalog();
        assert_eq!(
            match_process_observation("cs2.exe", Some("Fortnite"), &catalog),
            Some(GameId::new("cs2"))
        );
        assert_eq!(
            match_process_observation("unknown-launcher.exe", Some("Apex Legends"), &catalog),
            Some(GameId::new("apex-legends"))
        );
        assert_eq!(
            match_process_observation("unknown.exe", Some("Untitled - Notepad"), &catalog),
            None
        );
    }

    #[test]
    fn foreground_process_wins_among_multiple_games() {
        let games = vec![detected("cs2", 10), detected("valorant", 20)];
        assert_eq!(
            resolve_foreground_among(&games, Some(20)),
            Some(GameId::new("valorant"))
        );
        assert_eq!(
            resolve_foreground_among(&games, Some(99)),
            Some(GameId::new("cs2"))
        );
        assert_eq!(resolve_foreground_among(&[], Some(20)), None);
    }

    #[test]
    fn finds_existing_factory_preset_files() {
        let presets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../presets");
        for entry in starter_catalog() {
            let path = preset_path_for_game(&entry.game_id, &presets);
            assert!(path.is_some(), "missing {} preset", entry.game_id.0);
        }
        assert_eq!(
            preset_path_for_game(&GameId::new("unknown"), &presets),
            None
        );
    }

    #[test]
    fn starter_catalog_contains_all_expected_games() {
        let catalog = starter_catalog();
        for id in [
            "valorant",
            "cs2",
            "apex-legends",
            "fortnite",
            "call-of-duty",
        ] {
            let game = catalog
                .iter()
                .find(|entry| entry.game_id == GameId::new(id));
            assert!(game.is_some(), "missing catalog entry for {id}");
            assert!(!game.expect("checked above").exe_names.is_empty());
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn mock_watcher_is_deterministic_and_emits_events() {
        use std::sync::{Arc, Mutex};
        let watcher = MockProcessWatcher::default();
        let events = Arc::new(Mutex::new(Vec::new()));
        let received = Arc::clone(&events);
        watcher
            .subscribe(move |event| received.lock().expect("event lock poisoned").push(event))
            .unwrap();
        watcher.launch(detected("cs2", 10));
        watcher.set_foreground_pid(Some(10));
        watcher.exit(10);
        assert_eq!(events.lock().expect("event lock poisoned").len(), 3);
    }

    fn detected(id: &str, pid: u32) -> DetectedGame {
        DetectedGame {
            game_id: GameId::new(id),
            pid,
            window_title: None,
        }
    }
}
