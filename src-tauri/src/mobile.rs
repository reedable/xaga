//! iOS-only code. iOS has no menu bar or second window, so the commands that update them
//! do nothing. `build.rs` registers these in place of the commands in `desktop`.

pub(crate) fn handle_run_event(app: &tauri::AppHandle, event: tauri::RunEvent) {
    let tauri::RunEvent::WindowEvent { label, event, .. } = event else {
        return;
    };
    if label != "main" {
        return;
    }
    match event {
        #[cfg(target_os = "ios")]
        tauri::WindowEvent::Suspended => saving_time::request(),
        tauri::WindowEvent::Focused(true) => {
            #[cfg(target_os = "ios")]
            saving_time::end();
            // The library can be replaced from the Files app or a Mac in the meantime.
            crate::write_ownership::on_focus(app);
        }
        _ => {}
    }
}

/// iOS suspends Xaga soon after the user leaves it. This asks for time to finish the saves
/// in progress first. A save that is cut off anyway leaves the previous file whole.
#[cfg(target_os = "ios")]
mod saving_time {
    use std::sync::Mutex;
    use std::time::Duration;

    use block2::RcBlock;
    use objc2::{class, msg_send, runtime::AnyObject};

    /// iOS allows about 30 seconds.
    const LIMIT: Duration = Duration::from_secs(20);

    /// The `UIBackgroundTaskIdentifier` of each request that has not ended.
    static TASKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    fn application() -> *mut AnyObject {
        // SAFETY: UIKit creates the shared application before Tauri sends any event.
        unsafe { msg_send![class!(UIApplication), sharedApplication] }
    }

    fn end_tasks(tasks: impl IntoIterator<Item = usize>) {
        for task in tasks {
            // SAFETY: UIKit allows this call from any thread, and each task ends once.
            let _: () = unsafe { msg_send![application(), endBackgroundTask: task] };
        }
    }

    pub(super) fn request() {
        // iOS ends the app if a task is still open when its time runs out.
        let expired = RcBlock::new(end);
        // SAFETY: UIKit copies the block, and allows this call from any thread.
        let task: usize = unsafe {
            msg_send![application(), beginBackgroundTaskWithExpirationHandler: &*expired]
        };
        if task == 0 {
            log::warn!("iOS gave no time to finish saving");
            return;
        }
        TASKS.lock().unwrap().push(task);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(LIMIT).await;
            let mut tasks = TASKS.lock().unwrap();
            let position = tasks.iter().position(|open| *open == task);
            let ended = position.map(|position| tasks.swap_remove(position));
            drop(tasks);
            end_tasks(ended);
        });
    }

    pub(super) fn end() {
        let tasks = std::mem::take(&mut *TASKS.lock().unwrap());
        end_tasks(tasks);
    }
}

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
