//! Tray controls and the lightweight status pill (implemented as a no-focus tooltip).

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub const MAIN_WINDOW: &str = "main";
const TRAY_ID: &str = "serra";

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show Serra", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Serra", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Serra")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn update_buffer(app: &AppHandle, state: &serra_capture::BufferState) {
    let tooltip = if state.armed {
        format!("Serra · Buffer armed ({}s)", state.length_secs)
    } else {
        "Serra · Buffer off".to_owned()
    };
    set_tooltip(app, &tooltip);
}

pub fn flash_clip_saved(app: &AppHandle, title: &str, restore: serra_capture::BufferState) {
    set_tooltip(app, &format!("Serra · Clip saved: {title}"));
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(2_600));
        update_buffer(&app, &restore);
    });
}

fn set_tooltip(app: &AppHandle, tooltip: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(behavior) = app.try_state::<crate::performance::PerformanceState>() {
        behavior.user_restored();
    }
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn toggle_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            show_main(app);
        }
    }
}
