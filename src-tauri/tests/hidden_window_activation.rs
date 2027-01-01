//! The hidden windows that clean Feeds and load articles must not bring Xaga to the front.
//! Uses only controlled local pages.
//!
//! macOS lets an app take the front from the app that launched it, and refuses most other
//! requests. The test therefore puts the app that launched it in front, such as VS Code or
//! Terminal, and must be run from one.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");

#[cfg(target_os = "macos")]
#[path = "support/resource_server.rs"]
mod resource_server;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use std::sync::atomic::{AtomicBool, Ordering};

    if tauri::is_dev() {
        eprintln!("Run this test with --features tauri/custom-protocol and a built frontend.");
        return;
    }

    LAUNCHING_APP
        .set(find_launching_app().expect("run this test from a terminal in a desktop app"))
        .unwrap();
    let passed = Arc::new(AtomicBool::new(false));
    let completed = passed.clone();
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    let handler: Box<tauri::ipc::InvokeHandler<tauri::Wry>> = Box::new(tauri::generate_handler![
        article_processor::read_processor_capture,
        article_processor::receive_processed_article,
        article_processor::receive_sanitized_feed,
        commands::loader_capture::receive_html,
        commands::loader_capture::capture_and_close_loader,
        commands::loader_capture::add_loader_diagnostic_event,
        commands::loader_capture::loader_will_unload,
        commands::loader_capture::loader_page_loaded,
    ]);
    tauri::Builder::default()
        .plugin(desktop::window_address::plugin())
        .manage(article_loader::PendingRequests::default())
        .manage(loader_identity::LoaderSessions::default())
        .manage(article_processor::PendingProcessors::default())
        .manage(article_diagnostics::ArticleDiagnostics::default())
        .invoke_handler(move |invoke| {
            if !webkit::article_loader_bridge::authorizes(&invoke.message) {
                invoke.resolver.reject(error::AppError::Unauthorized);
                return true;
            }
            handler(invoke)
        })
        .setup(move |app| {
            let app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let verification = tauri::async_runtime::spawn(verify(app.clone()));
                let result =
                    tokio::time::timeout(std::time::Duration::from_secs(60), verification).await;
                let success = matches!(result, Ok(Ok(())));
                if !success {
                    eprintln!("FAIL: hidden window activation: {result:?}");
                }
                completed.store(success, Ordering::SeqCst);
                app.exit(if success { 0 } else { 1 });
            });
            Ok(())
        })
        .build(context)
        .unwrap()
        .run(|_, event| {
            if let tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
    assert!(passed.load(Ordering::SeqCst));
}

#[cfg(target_os = "macos")]
async fn verify(app: tauri::AppHandle) {
    let server = resource_server::Server::new().await;
    server.add_response(
        "/article",
        format!(
            "<!doctype html><title>Article</title><article><h1>Article</h1>{}</article>",
            format!("<p>{}</p>", "Several words here, and more. ".repeat(12)).repeat(4)
        )
        .into_bytes(),
        "text/html",
        None,
        None,
    );
    WebviewWindowBuilder::new(
        &app,
        "main",
        WebviewUrl::External(
            format!("http://{}/article", server.address)
                .parse()
                .unwrap(),
        ),
    )
    .build()
    .unwrap();
    assert!(
        wait_for_active(&app, true).await,
        "the main window did not bring the app to the front"
    );

    let feed = came_forward(&app, async {
        for _ in 0..3 {
            let feed = xaga_core::atom::FeedHtml {
                text: vec!["Title".into()],
                html: vec!["<p>Summary</p>".into()],
            };
            article_processor::sanitize_feed(&app, feed).await.unwrap();
        }
    })
    .await;
    let hidden_article = came_forward(&app, load(&app, &server, false)).await;
    let processor = came_forward(&app, async {
        let attempt = app
            .state::<article_diagnostics::ArticleDiagnostics>()
            .create_attempt("load");
        article_processor::process_capture(
            &app,
            &attempt,
            "https://fixture.example/article",
            "<title>Article</title><p>Text of the article.</p>".into(),
            Default::default(),
            true,
        )
        .await
        .unwrap();
    })
    .await;
    let visible_article = came_forward(&app, load(&app, &server, true)).await;

    eprintln!(
        "came to the front: feed={feed} hidden_article={hidden_article} processor={processor} visible_article={visible_article}"
    );
    assert!(
        visible_article,
        "a visible article window must come to the front"
    );
    assert!(!feed, "cleaning a Feed brought the app to the front");
    assert!(
        !hidden_article,
        "a hidden article load brought the app to the front"
    );
    assert!(
        !processor,
        "processing an article brought the app to the front"
    );
}

/// Puts the launching app in front, runs `work`, and returns whether Xaga became active during it
/// or shortly after.
#[cfg(target_os = "macos")]
async fn came_forward(app: &tauri::AppHandle, work: impl Future<Output = ()>) -> bool {
    app.run_on_main_thread(activate_launching_app).unwrap();
    assert!(
        wait_for_active(app, false).await,
        "the app did not go to the background"
    );
    let (_, came_forward) = tokio::join!(work, wait_for_active(app, true));
    came_forward || wait_for_active(app, true).await
}

/// The process of the desktop app that launched this test.
#[cfg(target_os = "macos")]
static LAUNCHING_APP: std::sync::OnceLock<i32> = std::sync::OnceLock::new();

/// Finds the nearest parent process that is an app with a place in the Dock.
#[cfg(target_os = "macos")]
fn find_launching_app() -> Option<i32> {
    use objc2::{class, msg_send, runtime::AnyObject};

    let mut process = std::process::id() as i32;
    while process > 1 {
        let parent = std::process::Command::new("ps")
            .args(["-o", "ppid=", "-p", &process.to_string()])
            .output()
            .ok()?;
        process = String::from_utf8(parent.stdout).ok()?.trim().parse().ok()?;
        // SAFETY: Both messages match their AppKit signatures, and a nil app is skipped.
        let regular = unsafe {
            let app: *mut AnyObject = msg_send![
                class!(NSRunningApplication),
                runningApplicationWithProcessIdentifier: process
            ];
            !app.is_null() && {
                let policy: isize = msg_send![app, activationPolicy];
                policy == 0
            }
        };
        if regular {
            return Some(process);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn activate_launching_app() {
    use objc2::{class, msg_send, runtime::AnyObject};

    // SAFETY: Both messages match their AppKit signatures. A message to nil returns false.
    let accepted: bool = unsafe {
        let app: *mut AnyObject = msg_send![
            class!(NSRunningApplication),
            runningApplicationWithProcessIdentifier: *LAUNCHING_APP.get().unwrap()
        ];
        msg_send![app, activateWithOptions: 0usize]
    };
    assert!(accepted, "the launching app could not be activated");
}

/// Waits up to two seconds for the app to be active or inactive.
#[cfg(target_os = "macos")]
async fn wait_for_active(app: &tauri::AppHandle, expected: bool) -> bool {
    for _ in 0..100 {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let main_thread = objc2::MainThreadMarker::new().unwrap();
            let native = objc2_app_kit::NSApplication::sharedApplication(main_thread);
            let _ = sender.send(native.isActive());
        })
        .unwrap();
        if receiver.await.unwrap() == expected {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    false
}

#[cfg(target_os = "macos")]
async fn load(app: &tauri::AppHandle, server: &resource_server::Server, visible: bool) {
    let attempt = app
        .state::<article_diagnostics::ArticleDiagnostics>()
        .create_attempt("load");
    let proxy = Arc::new(
        network_proxy::start_scoped(
            network_proxy::ProxyConfig::deny_all()
                .with_local_endpoint("localhost".into(), server.address)
                .unwrap(),
        )
        .await
        .unwrap(),
    );
    let pending = app
        .state::<article_loader::PendingRequests>()
        .inner()
        .clone();
    let url = format!("http://localhost:{}/article", server.address.port());
    let load = article_loader::load_via_webview(
        app,
        &pending,
        &url,
        20,
        Some(fetch_client::DEFAULT_MAX_REDIRECTS),
        visible,
        article_loader::LoaderPurpose::Article,
        true,
        false,
        true,
        false,
        Ok(None),
        &[],
        true,
        proxy,
        attempt.clone(),
    );
    // The window has done all that could bring the app forward once its page has loaded.
    let page_loaded = async {
        while !serde_json::to_string(&attempt.get_diagnostic())
            .unwrap()
            .contains("Finished")
        {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    };
    tokio::select! {
        result = load => {
            result.unwrap();
        }
        () = page_loaded => {}
    }
}
