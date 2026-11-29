//! Runtime-only in-game behavior. Persisted settings are owned by the settings layer; the UI
//! mirrors their current values here so the game watcher can act without coupling to storage.

use serde::Deserialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

use crate::tray;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerformanceSettings {
    pub minimize_to_tray_in_game: bool,
    pub hold_notifications_in_game: bool,
    pub show_tray_pill: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            minimize_to_tray_in_game: true,
            hold_notifications_in_game: true,
            show_tray_pill: true,
        }
    }
}

#[derive(Debug, Default)]
struct Inner {
    settings: PerformanceSettings,
    game_focused: bool,
    auto_hidden: bool,
}

#[derive(Debug, Default)]
pub struct PerformanceState(Mutex<Inner>);

impl PerformanceState {
    pub fn game_focus_changed(&self, app: &AppHandle, focused: bool) {
        let Ok(mut state) = self.0.lock() else { return };
        state.game_focused = focused;
        let Some(window) = app.get_webview_window(tray::MAIN_WINDOW) else {
            return;
        };

        if focused {
            if state.settings.minimize_to_tray_in_game {
                if window.is_visible().unwrap_or(false) {
                    let _ = window.hide();
                    state.auto_hidden = true;
                }
            } else if state.auto_hidden {
                restore(&window);
                state.auto_hidden = false;
            }
        } else if !focused && state.auto_hidden {
            restore(&window);
            state.auto_hidden = false;
        }
    }

    pub fn show_tray_pill(&self) -> bool {
        self.0
            .lock()
            .map(|state| state.settings.show_tray_pill)
            .unwrap_or(false)
    }

    /// Notification producers should consult this before displaying a non-essential toast.
    pub fn notifications_held(&self) -> bool {
        self.0
            .lock()
            .map(|state| state.game_focused && state.settings.hold_notifications_in_game)
            .unwrap_or(false)
    }

    pub fn user_restored(&self) {
        if let Ok(mut state) = self.0.lock() {
            state.auto_hidden = false;
        }
    }
}

fn restore(window: &tauri::WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

#[tauri::command]
pub fn performance_configure(
    app: AppHandle,
    behavior: State<'_, PerformanceState>,
    settings: PerformanceSettings,
) {
    let game_focused = match behavior.0.lock() {
        Ok(mut state) => {
            state.settings = settings;
            state.game_focused
        }
        Err(_) => return,
    };
    behavior.game_focus_changed(&app, game_focused);
}
