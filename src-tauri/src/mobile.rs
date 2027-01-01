//! iOS-only code. iOS has no menu bar or second window, so the commands that update them
//! do nothing. `build.rs` registers these in place of the commands in `desktop`.

/// From iOS 26, the system blurs what is behind the clock. Xaga's toolbars stay in place
/// there and nothing scrolls behind it, so the blur would only fade the columns.
#[cfg(target_os = "ios")]
pub(crate) fn hide_status_bar_blur(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    window.with_webview(|webview| {
        use objc2::{msg_send, runtime::AnyObject, sel};
        // SAFETY: Tauri passes its live WKWebView on the main thread, and the selector check
        // skips systems without the effect.
        unsafe {
            let webview = webview.inner().cast::<AnyObject>();
            let scroll_view: *mut AnyObject = msg_send![webview, scrollView];
            let supported: bool = msg_send![scroll_view, respondsToSelector: sel!(topEdgeEffect)];
            if supported {
                let effect: *mut AnyObject = msg_send![scroll_view, topEdgeEffect];
                let _: () = msg_send![effect, setHidden: true];
            }
        }
    })
}

#[tauri::command]
pub(crate) fn open_error_console() {}

#[tauri::command]
pub(crate) fn set_find_enabled() {}

#[tauri::command]
pub(crate) fn set_history_navigation() {}

#[tauri::command]
pub(crate) fn set_favorites_menu() {}
