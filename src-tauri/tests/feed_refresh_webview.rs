//! Real refresh command → IPC → TauriPlatform → useFeeds → ErrorSinkProvider.
//! Uses only temporary library data and a controlled fixture proxy.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");
use xaga_core::library::LibraryLocation;
#[path = "support/app_state.rs"]
mod app_state;

#[cfg(not(target_os = "macos"))]
fn main() {}
#[cfg(target_os = "macos")]
fn main() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::Duration,
    };
    let library = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(xaga_core::library::feeds_dir(library.path())).unwrap();
    for (id, title) in [("good", "Working feed"), ("bad", "Unavailable feed")] {
        std::fs::write(xaga_core::library::feeds_dir(library.path()).join(format!("{id}.atom")), format!(r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>{id}</id><title>{title}</title><updated>2026-01-01T00:00:00Z</updated><link rel="self" href="http://publisher.invalid/{id}"/></feed>"#)).unwrap();
    }
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = proxy.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for connection in proxy.incoming() {
            let mut stream = connection.unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut head = Vec::new();
            let mut byte = [0];
            while !head.ends_with(b"\r\n\r\n") && head.len() < 8192 {
                if stream.read(&mut byte).unwrap_or(0) == 0 {
                    break;
                }
                head.push(byte[0]);
            }
            let request = String::from_utf8_lossy(&head);
            assert!(
                request.contains("publisher.invalid/"),
                "unexpected request {request}"
            );
            let (status, body) = if request.contains("/bad") {
                ("403 Forbidden", "denied")
            } else {
                (
                    "200 OK",
                    r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>good</id><title>Working feed</title><updated>2026-01-02T00:00:00Z</updated></feed>"#,
                )
            };
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/atom+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let mut state = app_state::test_state(library.path().into());
    state.network_proxy_port = port;
    state.library.write().unwrap().writer = Some(xaga_core::library_writer::LibraryWriter::start(
        LibraryLocation::local(library.path()),
        xaga_core::library::acquire_lock(&LibraryLocation::local(library.path())).unwrap(),
    ));
    let settings_only = std::env::var_os("XAGA_TEST_FEED_SETTINGS_ONLY").is_some();
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    context.config_mut().build.dev_url = Some("http://127.0.0.1:1422".parse().unwrap());
    tauri::Builder::default()
        .manage(state)
        .manage(article_processor::PendingProcessors::default())
        .manage(error_console::ErrorConsole::default())
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Info)
                .targets([tauri_plugin_log::Target::new(
                    tauri_plugin_log::TargetKind::Stdout,
                )])
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::feeds::list_feeds,
            commands::feeds::update_feed_settings,
            commands::feeds::refresh_all_feeds,
            error_console::retain_error_notification,
            article_processor::read_processor_capture,
            article_processor::receive_sanitized_feed
        ])
        .setup(move |app| {
            let library = app.state::<AppState>().library_path();
            let original_updated = ["good", "bad"].map(|id| {
                let raw =
                    std::fs::read_to_string(xaga_core::library::feed_path(&library, id)).unwrap();
                xaga_core::atom::parse_atom(&raw)
                    .unwrap()
                    .updated()
                    .to_owned()
            });
            let fixture = if settings_only {
                "e2e/native-feed-refresh.html?settings-only"
            } else {
                "e2e/native-feed-refresh.html"
            };
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(fixture.into()))
                .visible(true)
                // macOS suspends the page of a covered window, so the notification never shows.
                .always_on_top(true)
                .build()?;
            window.set_focus()?;
            let watchdog = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(45)).await;
                eprintln!("FAIL: native refresh verification watchdog");
                watchdog.exit(1);
            });
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                for _ in 0..450 {
                    let title = handle.get_webview_window("main").unwrap().title().unwrap();
                    if title.starts_with("PASS:") {
                        if !settings_only {
                            assert!(title.contains("Unavailable feed"), "{title}");
                        }
                        let state = handle.state::<AppState>();
                        let good = std::fs::read_to_string(xaga_core::library::feed_path(
                            &state.library_path(),
                            "good",
                        ))
                        .unwrap();
                        let bad = std::fs::read_to_string(xaga_core::library::feed_path(
                            &state.library_path(),
                            "bad",
                        ))
                        .unwrap();
                        let good = xaga_core::atom::parse_atom(&good).unwrap();
                        let bad = xaga_core::atom::parse_atom(&bad).unwrap();
                        assert_ne!(
                            good.updated(),
                            &original_updated[0],
                            "successful feed did not commit"
                        );
                        assert_eq!(
                            bad.updated(),
                            &original_updated[1],
                            "failed refresh changed the publisher timestamp"
                        );
                        println!("{title}");
                        handle.exit(0);
                        return;
                    }
                    if title.starts_with("FAIL:") {
                        eprintln!("{title}");
                        handle.exit(1);
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                eprintln!("FAIL: native refresh verification timed out");
                handle.exit(1);
            });
            Ok(())
        })
        .build(context)
        .unwrap()
        .run(|_, _| {});
}
