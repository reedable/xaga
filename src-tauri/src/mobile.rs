//! iOS has no menu bar or second window, so the commands that update them do nothing.
//! `build.rs` registers these in place of the commands in `desktop`.

#[tauri::command]
pub(crate) fn open_error_console() {}

#[tauri::command]
pub(crate) fn set_find_enabled() {}

#[tauri::command]
pub(crate) fn set_history_navigation() {}

#[tauri::command]
pub(crate) fn set_favorites_menu() {}
