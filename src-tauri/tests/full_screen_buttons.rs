//! In full screen, the window buttons must stay in the space the page reserves for them.
//! Uses a blank webview; no account settings or user library are opened.
//!
//! The test takes over the screen for about 15 seconds while its window is in full screen.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");

#[cfg(not(target_os = "macos"))]
fn main() {}

/// The left edge of close, minimize, and zoom, from `trafficLightPosition` and the system spacing.
#[cfg(target_os = "macos")]
const EXPECTED: [f64; 3] = [19.0, 42.0, 65.0];

#[cfg(target_os = "macos")]
fn main() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let passed = Arc::new(AtomicBool::new(false));
    let completed = passed.clone();
    let mut context = app_context();
    let mut config = context.config().app.windows[0].clone();
    context.config_mut().app.windows.clear();
    tauri::Builder::default()
        .setup(move |app| {
            config.url = WebviewUrl::External("about:blank".parse()?);
            config.visible = true;
            WebviewWindowBuilder::from_config(app, &config)?.build()?;
            let watchdog = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(90));
                eprintln!("FAIL: full screen buttons watchdog");
                watchdog.exit(1);
            });
            let app = app.handle().clone();
            std::thread::spawn(move || {
                let success = verify(&app);
                completed.store(success, Ordering::SeqCst);
                app.exit(if success { 0 } else { 1 });
            });
            Ok(())
        })
        .build(context)
        .unwrap()
        .run(|app, event| {
            // The same events that make the app follow the window into full screen.
            if let tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Focused(true),
                ..
            } = &event
                && label == "main"
            {
                desktop::full_screen::watch(app);
            }
        });
    assert!(passed.load(Ordering::SeqCst));
}

#[cfg(target_os = "macos")]
fn verify(app: &tauri::AppHandle) -> bool {
    let window = app.get_webview_window("main").unwrap();
    pause(1500);
    let _ = window.set_focus();
    pause(500);

    let mut success = true;
    let mut check = |kind: &str, name: &str, actual: Vec<f64>| {
        let correct = actual == EXPECTED;
        success &= correct;
        println!(
            "{} [{kind}] {name}: {actual:?}",
            if correct { "PASS" } else { "FAIL" }
        );
    };

    check("protection", "in a window", window_buttons(app));
    set_full_screen(&window, true);
    check(
        "protection",
        "on entering full screen",
        full_screen_buttons(app),
    );
    redraw(app);
    check("new", "after a redraw", full_screen_buttons(app));
    for count in 0..3 {
        // A new title makes AppKit put the window's own buttons back in their default place.
        window.set_title(&format!("Xaga {count}")).unwrap();
        pause(200);
        redraw(app);
    }
    check(
        "new",
        "after AppKit resets the buttons",
        full_screen_buttons(app),
    );
    set_full_screen(&window, false);
    check(
        "protection",
        "after leaving full screen",
        window_buttons(app),
    );
    success
}

#[cfg(target_os = "macos")]
fn pause(milliseconds: u64) {
    std::thread::sleep(std::time::Duration::from_millis(milliseconds));
}

/// macOS can refuse the change while another transition runs, so this asks again.
#[cfg(target_os = "macos")]
fn set_full_screen(window: &tauri::WebviewWindow, wanted: bool) {
    for _ in 0..5 {
        window.set_fullscreen(wanted).unwrap();
        for _ in 0..30 {
            pause(100);
            if window.is_fullscreen().unwrap() == wanted {
                // Let the transition finish.
                pause(1500);
                return;
            }
        }
    }
    panic!("the window did not change to full screen: {wanted}");
}

/// Runs `work` with the native main window on the main thread.
#[cfg(target_os = "macos")]
fn with_window<T: Send + 'static>(
    app: &tauri::AppHandle,
    work: impl FnOnce(&objc2_app_kit::NSWindow) -> T + Send + 'static,
) -> T {
    let (sender, receiver) = std::sync::mpsc::channel();
    let window = app.get_webview_window("main").unwrap();
    app.run_on_main_thread(move || {
        // SAFETY: Tauri returns the live main NSWindow, and this is the main thread.
        let native = unsafe {
            &*window
                .ns_window()
                .unwrap()
                .cast::<objc2_app_kit::NSWindow>()
        };
        sender.send(work(native)).unwrap();
    })
    .unwrap();
    receiver.recv().unwrap()
}

/// Redraws the content view, as macOS does when it shows the window again.
#[cfg(target_os = "macos")]
fn redraw(app: &tauri::AppHandle) {
    with_window(app, |window| {
        window.contentView().unwrap().setNeedsDisplay(true);
        window.displayIfNeeded();
    });
    pause(300);
}

/// The left edges of the window's own buttons.
#[cfg(target_os = "macos")]
fn window_buttons(app: &tauri::AppHandle) -> Vec<f64> {
    use objc2_app_kit::NSWindowButton;
    with_window(app, |window| {
        [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ]
        .into_iter()
        .filter_map(|kind| window.standardWindowButton(kind))
        .map(|button| button.frame().origin.x)
        .collect()
    })
}

/// The left edges, in the window, of the buttons that the app adds to it in full screen.
#[cfg(target_os = "macos")]
fn full_screen_buttons(app: &tauri::AppHandle) -> Vec<f64> {
    fn collect(view: &objc2_app_kit::NSView, edges: &mut Vec<f64>) {
        for child in view.subviews() {
            if child.downcast_ref::<objc2_app_kit::NSButton>().is_some() {
                edges.push(child.convertRect_toView(child.bounds(), None).origin.x);
            }
            collect(&child, edges);
        }
    }
    with_window(app, |window| {
        let mut edges = Vec::new();
        collect(&window.contentView().unwrap(), &mut edges);
        edges
    })
}
