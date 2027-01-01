//! Tao identifies a macOS window by the address of its `NSWindow`. AppKit can give the
//! address of a closed window to the next one before Tauri handles the close. Tauri then
//! removes the new window instead, and its page never loads.

use tauri::{Runtime, plugin::TauriPlugin};

/// Keeps the address of every window in use until Tauri has handled its close.
pub(crate) fn plugin<R: Runtime>() -> TauriPlugin<R> {
    let plugin = tauri::plugin::Builder::new("window-address");
    #[cfg(target_os = "macos")]
    let plugin = plugin.on_window_ready(|window| {
        let retained = window.clone();
        if let Err(error) = window.run_on_main_thread(move || retain_until_destroyed(&retained)) {
            log::warn!("the address of a window could not be kept: {error}");
        }
    });
    plugin.build()
}

#[cfg(target_os = "macos")]
fn retain_until_destroyed<R: Runtime>(window: &tauri::Window<R>) {
    use objc2::{MainThreadMarker, rc::Retained};
    use objc2_app_kit::NSWindow;

    let (Ok(pointer), Some(mtm)) = (window.ns_window(), MainThreadMarker::new()) else {
        return;
    };
    // SAFETY: Tauri returns a live NSWindow, and the marker shows that we are on the main
    // thread, where AppKit windows are created and closed.
    let Some(native) = (unsafe { Retained::retain(pointer.cast::<NSWindow>()) }) else {
        return;
    };
    let native = std::sync::Mutex::new(Some(dispatch2::MainThreadBound::new(native, mtm)));
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            native.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
    });
}
