//! Production error-console menu/window lifecycle with an isolated blank UI.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");
#[path = "support/app_state.rs"]
mod app_state;

fn on_main<T: Send + 'static>(
    app: &tauri::AppHandle,
    work: impl FnOnce(tauri::AppHandle) -> T + Send + 'static,
) -> T {
    let (send, receive) = std::sync::mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        send.send(work(handle)).unwrap();
    })
    .unwrap();
    receive
        .recv_timeout(std::time::Duration::from_secs(15))
        .expect("main thread completed fixture step")
}

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use std::io::{Read, Write};
    use tauri::Listener;
    let directory = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                .unwrap();
            let mut request = [0; 8192];
            let _ = stream.read(&mut request);
            let body = "<!doctype html><meta charset=utf-8><title>Isolated console fixture</title>";
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
        }
    });
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    context.config_mut().build.dev_url = Some(format!("http://{address}").parse().unwrap());
    let app = tauri::Builder::default()
        .manage(app_state::test_state(directory.path().to_path_buf()))
        .manage(error_console::ErrorConsole::default())
        .manage(ui_network::UiErrors::default())
        .manage(article_diagnostics::ArticleDiagnostics::default())
        .menu(desktop::menus::build)
        .invoke_handler({
            let handler: Box<dyn Fn(tauri::ipc::Invoke) -> bool + Send + Sync> = Box::new(include!(concat!(env!("OUT_DIR"), "/command_handler.rs")));
            move |invoke: tauri::ipc::Invoke| {
                if commands::is_invoke_allowed(invoke.message.webview_ref().label(), invoke.message.command()) { handler(invoke) }
                else { invoke.resolver.reject(error::AppError::Unauthorized); true }
            }
        })
        .setup(|app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External("about:blank".parse()?)).build()?;
            let handle = app.handle().clone();
            let watchdog = handle.clone();
            std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_secs(45)); eprintln!("FAIL: console lifecycle watchdog"); watchdog.exit(1); });
            std::thread::spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let id = on_main(&handle, |app| {
                        let notification = serde_json::from_value(serde_json::json!({
                            "code": "fixture:error", "operation": "save", "target": "fixture-article",
                            "message": "fixture failure", "severity": "error", "detail": "",
                            "diagnosticId": null, "feedFailure": null,
                        })).unwrap();
                        error_console::retain_error_notification(app.clone(), app.state(), notification)
                    });
                    on_main(&handle, |app| {
                        desktop::menus::on_event(&app, tauri::menu::MenuEvent { id: "open_error_console".into() });
                        assert!(app.get_webview_window("error-console").unwrap().is_visible().unwrap());
                    });
                    let (send, received) = std::sync::mpsc::channel();
                    let selected = id.clone();
                    on_main(&handle, move |app| {
                        let window = app.get_webview_window("error-console").unwrap();
                        let original = window.ns_window().unwrap() as usize;
                        window.listen("error-console:changed", move |_| { let _ = send.send(()); });
                        desktop::error_console_window::open_error_console(app.clone(), app.state(), Some(selected.clone())).unwrap();
                        assert_eq!(app.get_webview_window("error-console").unwrap().ns_window().unwrap() as usize, original);
                        assert_eq!(app.webview_windows().len(), 2);
                        let snapshot = serde_json::to_value(error_console::read_error_console(app.state())).unwrap();
                        assert_eq!(snapshot["selectedId"], selected);
                    });
                    let (reported, reports) = std::sync::mpsc::channel();
                    handle.listen("fixture:console-ipc", move |event| { let _ = reported.send(event.payload().to_owned()); });
                    let script = r#"if (window.__TAURI_INTERNALS__ && !window.__consoleFixture) {
                        window.__consoleFixture = true;
                        const invoke = window.__TAURI_INTERNALS__.invoke;
                        invoke('read_error_console').then(async snapshot => {
                            const group = snapshot.groups[0];
                            await invoke('retain_error_notification', {notification: group});
                            return invoke('read_error_console');
                        }).then(snapshot => invoke('plugin:event|emit', {event: 'fixture:console-ipc', payload: snapshot}))
                        .catch(error => invoke('plugin:event|emit', {event: 'fixture:console-ipc', payload: {error}}));
                    }"#;
                    let report = loop {
                        let script = script.to_owned();
                        on_main(&handle, move |app| { app.get_webview_window("error-console").unwrap().eval(&script).unwrap(); });
                        match reports.recv_timeout(std::time::Duration::from_millis(100)) {
                            Ok(report) => break report,
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(error) => panic!("console IPC report: {error}"),
                        }
                    };
                    let report: serde_json::Value = serde_json::from_str(&report).unwrap();
                    assert!(report.get("error").is_none(), "{report}");
                    assert_eq!(report["groups"][0]["count"], 2);
                    assert_eq!(report["groups"][0]["target"], "fixture-article");
                    received.recv_timeout(std::time::Duration::from_secs(5)).expect("window receives targeted history event");
                    let (closed, destroyed) = std::sync::mpsc::channel();
                    on_main(&handle, move |app| {
                        let window = app.get_webview_window("error-console").unwrap();
                        window.on_window_event(move |event| { if matches!(event, tauri::WindowEvent::Destroyed) { let _ = closed.send(()); } });
                        window.close().unwrap();
                    });
                    destroyed.recv_timeout(std::time::Duration::from_secs(5)).expect("console destroyed");
                    on_main(&handle, move |app| {
                        assert!(app.get_webview_window("error-console").is_none());
                        desktop::error_console_window::open_error_console(app.clone(), app.state(), Some("evicted-group".into())).unwrap();
                        let snapshot = serde_json::to_value(error_console::read_error_console(app.state())).unwrap();
                        assert!(snapshot["selectedId"].is_null());
                        assert_eq!(snapshot["groups"][0]["id"], id);
                        assert_eq!(snapshot["groups"][0]["count"], 2);
                        assert!(app.get_webview_window("error-console").is_some());
                    });
                }));
                if result.is_err() { eprintln!("FAIL: native console lifecycle"); handle.exit(1); }
                else { println!("PASS: console menu, reuse, selection, targeted updates, close/reopen retention, and expired selection"); handle.exit(0); }
            });
            Ok(())
        }).build(context).unwrap();
    app.run(|_, _| {});
}
