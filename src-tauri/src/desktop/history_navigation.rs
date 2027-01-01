//! Back and Forward in the native History menu.
//!
//! The menu belongs to the app, so its commands follow the focused window. The
//! main window owns its navigation history and reports which directions it can
//! take. A visible article loader owns the WebKit history of its own page.
//! Every other window leaves both commands unavailable.
use std::sync::Mutex;

use tauri::{
    Manager,
    menu::{MenuItemKind, Submenu},
};

use crate::error::AppError;
use crate::events::{self, AppEvent};

pub(crate) const MENU_ID: &str = "history_menu";
pub(crate) const BACK_ID: &str = "history_back";
pub(crate) const FORWARD_ID: &str = "history_forward";

/// The directions the main window reported, as `(back, forward)`.
static MAIN_AVAILABILITY: Mutex<(bool, bool)> = Mutex::new((false, false));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Back,
    Forward,
}

impl Direction {
    pub(crate) fn from_menu_id(id: &str) -> Option<Self> {
        match id {
            BACK_ID => Some(Self::Back),
            FORWARD_ID => Some(Self::Forward),
            _ => None,
        }
    }

    fn payload(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::Forward => "forward",
        }
    }
}

#[tauri::command]
pub(crate) fn set_history_navigation(
    app: tauri::AppHandle,
    webview: tauri::WebviewWindow,
    can_go_back: bool,
    can_go_forward: bool,
) -> Result<(), AppError> {
    // Only the main window's history drives the main window's menu commands.
    if webview.label() != "main" {
        return Err(AppError::Unauthorized);
    }
    *MAIN_AVAILABILITY.lock().unwrap_or_else(|e| e.into_inner()) = (can_go_back, can_go_forward);
    refresh(&app);
    Ok(())
}

fn is_loader(label: &str) -> bool {
    label.starts_with("loader-")
}

fn focused_label(app: &tauri::AppHandle) -> Option<String> {
    app.webview_windows()
        .into_iter()
        .find(|(_, window)| window.is_focused().unwrap_or(false))
        .map(|(label, _)| label)
}

fn history_menu(app: &tauri::AppHandle) -> Option<Submenu<tauri::Wry>> {
    app.menu()?.get(MENU_ID).and_then(|item| match item {
        MenuItemKind::Submenu(submenu) => Some(submenu),
        _ => None,
    })
}

fn set_enabled(app: &tauri::AppHandle, can_go_back: bool, can_go_forward: bool) {
    let Some(menu) = history_menu(app) else {
        return;
    };
    for (id, enabled) in [(BACK_ID, can_go_back), (FORWARD_ID, can_go_forward)] {
        if let Some(MenuItemKind::MenuItem(item)) = menu.get(id) {
            item.set_enabled(enabled).ok();
        }
    }
}

/// Recomputes both commands for the focused window.
pub(crate) fn refresh(app: &tauri::AppHandle) {
    refresh_for(app, focused_label(app).as_deref());
}

/// Recomputes both commands for the window that holds, or just gained, focus.
pub(crate) fn refresh_for(app: &tauri::AppHandle, label: Option<&str>) {
    match label {
        Some("main") => {
            let (back, forward) = *MAIN_AVAILABILITY.lock().unwrap_or_else(|e| e.into_inner());
            set_enabled(app, back, forward);
        }
        Some(label) if is_loader(label) => refresh_loader(app, label),
        _ => set_enabled(app, false, false),
    }
}

#[cfg(target_os = "macos")]
fn refresh_loader(app: &tauri::AppHandle, label: &str) {
    let Some(window) = app
        .get_webview_window(label)
        .filter(|window| window.is_visible().unwrap_or(false))
    else {
        // A hidden resource loader is not a window the person can navigate.
        return set_enabled(app, false, false);
    };
    let report = app.clone();
    if crate::webkit::article_loader_bridge::history_availability(&window, move |back, forward| {
        set_enabled(&report, back, forward)
    })
    .is_err()
    {
        set_enabled(app, false, false);
    }
}

#[cfg(not(target_os = "macos"))]
fn refresh_loader(app: &tauri::AppHandle, _label: &str) {
    set_enabled(app, false, false);
}

/// Moves the focused window one step. An unavailable direction changes nothing.
pub(crate) fn navigate(app: &tauri::AppHandle, direction: Direction) {
    match focused_label(app).as_deref() {
        Some("main") => {
            let (back, forward) = *MAIN_AVAILABILITY.lock().unwrap_or_else(|e| e.into_inner());
            let available = match direction {
                Direction::Back => back,
                Direction::Forward => forward,
            };
            if available {
                events::emit_app(
                    app,
                    AppEvent::MenuHistoryNavigate(direction.payload().to_string()),
                );
            }
        }
        Some(label) if is_loader(label) => navigate_loader(app, label, direction),
        _ => {}
    }
}

#[cfg(target_os = "macos")]
fn navigate_loader(app: &tauri::AppHandle, label: &str, direction: Direction) {
    let Some(window) = app
        .get_webview_window(label)
        .filter(|window| window.is_visible().unwrap_or(false))
    else {
        return;
    };
    match crate::webkit::article_loader_bridge::navigate_history(
        &window,
        direction == Direction::Forward,
    ) {
        Ok(()) => refresh_for(app, Some(label)),
        Err(error) => log::warn!("loader history navigation failed: {error}"),
    }
}

#[cfg(not(target_os = "macos"))]
fn navigate_loader(_app: &tauri::AppHandle, _label: &str, _direction: Direction) {}
