//! Native model consumer using controlled endpoints and a pinned JSON fixture.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");
#[cfg(target_os = "macos")]
#[path = "support/resource_server.rs"]
mod resource_server;

#[cfg(target_os = "macos")]
async fn model_checks(app: tauri::AppHandle) {
    use resource_server::{Gate, Server, list_staging_directories};
    use std::{sync::atomic::Ordering, time::Duration};
    use tauri::Listener;
    let main = tauri::WebviewWindowBuilder::new(
        &app,
        "main",
        tauri::WebviewUrl::External("about:blank".parse().unwrap()),
    )
    .incognito(true)
    .visible(false)
    .build()
    .unwrap();
    let before = list_staging_directories();
    let server = Server::new().await;
    let file = xaga_core::embeddings::model::model_download_files()
        .find(|file| file.name() == "config.json")
        .unwrap();
    let bytes = include_bytes!("fixtures/model-config.bin").to_vec();
    let redirected = server.add_redirect("/redirect", "/config");
    let good = server.add_response("/config", bytes.clone(), "application/json", None, None);
    server.add_response(
        "/bad",
        b"<html><script>fetch('/executed')</script></html>".to_vec(),
        "text/html",
        None,
        None,
    );
    let error = server.add_http_response(
        "/error",
        bytes.clone(),
        "application/json",
        500,
        true,
        None,
        None,
    );
    let forbidden = Server::new().await;
    let target = forbidden.add_response("/blocked", bytes.clone(), "application/json", None, None);
    server.add_redirect(
        "/refused",
        &format!("http://localhost:{}/blocked", forbidden.address.port()),
    );
    let statuses = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
    let observed = statuses.clone();
    let listener = app.listen("embedding:startup-changed", move |event| {
        observed
            .lock()
            .unwrap()
            .push(serde_json::from_str(event.payload()).unwrap())
    });
    let load = |path: &str, timeout: u64| {
        let app = app.clone();
        let url = if path.starts_with("http") {
            path.to_owned()
        } else {
            format!("http://localhost:{}{path}", server.address.port())
        };
        let config = network_proxy::ProxyConfig::deny_all()
            .with_local_endpoint("localhost".into(), server.address)
            .unwrap();
        tauri::async_runtime::spawn(async move {
            let proxy = Arc::new(network_proxy::start_scoped(config).await.unwrap());
            let attempt = app
                .state::<article_diagnostics::ArticleDiagnostics>()
                .create_attempt("model_download");
            article_loader::load_via_webview(
                &app,
                &app.state::<article_loader::PendingRequests>(),
                &url,
                timeout,
                false,
                article_loader::LoaderPurpose::Model(file),
                false,
                false,
                false,
                Ok(None),
                &[],
                false,
                proxy,
                attempt,
            )
            .await
        })
    };
    let initial_refusal = format!("http://localhost:{}/blocked", forbidden.address.port());
    assert!(load(&initial_refusal, 10).await.unwrap().is_err());
    assert_eq!(target.requests.load(Ordering::SeqCst), 0);
    let capture = load("/redirect", 10).await.unwrap().unwrap();
    assert!(capture.html.is_empty());
    assert!(
        capture.download_error.is_none(),
        "{:?}",
        capture.download_error
    );
    let accepted = capture.model_file.unwrap();
    assert_eq!(std::fs::read(accepted.path()).unwrap(), bytes);
    let staging = accepted.path().parent().unwrap().to_owned();
    assert!(staging.exists());
    drop(accepted);
    assert!(!staging.exists());
    for response in [&redirected, &good] {
        assert_eq!(response.requests.load(Ordering::SeqCst), 1);
        let heads = response.headers.lock().unwrap();
        let ua = heads[0]
            .lines()
            .find(|line| line.to_ascii_lowercase().starts_with("user-agent:"))
            .expect("WebKit user agent is visible to the host");
        assert!(ua.contains("AppleWebKit"), "{ua}");
        assert!(!ua.contains("Xaga"), "{ua}");
    }
    for path in ["/bad", "/error", "/refused"] {
        let capture = load(path, 10).await.unwrap().unwrap();
        assert!(capture.model_file.is_none());
        assert!(capture.download_error.is_some(), "{path}");
        assert!(capture.html.is_empty());
    }
    assert_eq!(error.requests.load(Ordering::SeqCst), 1);
    assert_eq!(
        target.requests.load(Ordering::SeqCst),
        0,
        "redirect must be refused before connecting"
    );
    for known in [false, true] {
        let gate = Arc::new(Gate::default());
        let path = if known { "/known" } else { "/unknown" };
        let response = server.add_http_response(
            path,
            bytes.clone(),
            "application/json",
            200,
            known,
            None,
            Some(gate.clone()),
        );
        let pending = load(path, 10);
        tokio::time::timeout(Duration::from_secs(5), async {
            while response.body_bytes_written.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(350)).await;
        assert!(
            statuses
                .lock()
                .unwrap()
                .iter()
                .any(|status| status["state"] == "downloading"
                    && status["bytesReceived"].as_u64().is_some_and(|n| n > 0)
                    && if known {
                        status["totalBytes"].as_u64() == Some(bytes.len() as u64)
                    } else {
                        status["totalBytes"].is_null()
                    }),
            "expected live native byte counts; known={known}; statuses={:?}",
            statuses.lock().unwrap()
        );
        for window in app.webview_windows().values() {
            let (tx, rx) = tokio::sync::oneshot::channel();
            window
                .with_webview(move |platform| {
                    // Wry's URL getter unwraps an absent document URL. Direct
                    // downloads can leave the loader without any committed page.
                    let url =
                        unsafe { (&*platform.inner().cast::<objc2_web_kit::WKWebView>()).URL() }
                            .and_then(|url| url.absoluteString())
                            .map(|url| url.to_string());
                    let _ = tx.send(url);
                })
                .unwrap();
            let document = rx.await.unwrap();
            assert!(
                document.is_none() || document.as_deref() == Some("about:blank"),
                "model response became a document: {document:?}"
            );
        }
        gate.release();
        let accepted = pending.await.unwrap().unwrap().model_file.unwrap();
        drop(accepted);
    }
    let timeout_gate = Arc::new(Gate::default());
    server.add_response(
        "/timeout",
        bytes.clone(),
        "application/json",
        Some(timeout_gate.clone()),
        None,
    );
    assert!(load("/timeout", 1).await.unwrap().is_err());
    timeout_gate.release();
    let cancel_gate = Arc::new(Gate::default());
    let held = server.add_response(
        "/cancel",
        bytes,
        "application/json",
        None,
        Some(cancel_gate.clone()),
    );
    let cancelled = load("/cancel", 20);
    tokio::time::timeout(Duration::from_secs(5), async {
        while held.body_bytes_written.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    cancelled.abort();
    let _ = cancelled.await;
    cancel_gate.release();
    if std::env::var_os("XAGA_MODEL_LIVE_PROBE").is_some() {
        let config = network_proxy::ProxyConfig::new(
            Arc::new(RwLock::new(false)),
            Arc::new(RwLock::new(false)),
        );
        let proxy = Arc::new(network_proxy::start_scoped(config).await.unwrap());
        let attempt = app
            .state::<article_diagnostics::ArticleDiagnostics>()
            .create_attempt("model_live_probe");
        let proxy_port = proxy.port;
        let result = article_loader::load_via_webview(
            &app,
            &app.state::<article_loader::PendingRequests>(),
            &file.download_url(),
            90,
            false,
            article_loader::LoaderPurpose::Model(file),
            false,
            false,
            false,
            Ok(None),
            &[],
            false,
            proxy,
            attempt.clone(),
        )
        .await;
        if result.is_err() {
            let control = fetch_client::build(
                proxy_port,
                fetch_client::DEFAULT_MAX_REDIRECTS,
                false,
                false,
            )
            .get(file.download_url())
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .bytes()
            .await
            .unwrap();
            assert_eq!(
                control.as_ref(),
                include_bytes!("fixtures/model-config.bin")
            );
            eprintln!("PASS: live HTTPS through production proxy with the reqwest control");
            eprintln!(
                "live native diagnostic: {}",
                serde_json::to_value(attempt.get_diagnostic()).unwrap()
            );
        }
        let result = result.unwrap();
        assert!(
            result.download_error.is_none(),
            "live host: {:?}",
            result.download_error
        );
        let staged = result
            .model_file
            .expect("live pinned JSON must pass model validation");
        assert_eq!(
            std::fs::read(staged.path()).unwrap(),
            include_bytes!("fixtures/model-config.bin")
        );
        drop(staged);
        eprintln!(
            "PASS: live pinned Hugging Face JSON over WebKit HTTPS and production destination policy; no model installation"
        );
    }
    main.destroy().unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !app.webview_windows().is_empty() || list_staging_directories() != before {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        app.state::<article_loader::PendingRequests>()
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(
        statuses
            .lock()
            .unwrap()
            .iter()
            .any(|status| status["state"] == "validating")
    );
    app.unlisten(listener);
    eprintln!(
        "PASS: model JSON download, host signature and redirects, checksum rejection, HTTP failure, destination refusal, progress, timeout, cancellation and cleanup"
    );
}
#[cfg(target_os = "macos")]
fn main() {
    let completed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let passed = completed.clone();
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    tauri::Builder::default()
        .manage(article_loader::PendingRequests::default())
        .manage(article_diagnostics::ArticleDiagnostics::default())
        .manage(loader_identity::LoaderSessions::default())
        .setup(move |app| {
            let app = app.handle().clone();
            let watchdog = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(180)).await;
                watchdog.exit(1);
            });
            tauri::async_runtime::spawn(async move {
                let result = tauri::async_runtime::spawn(model_checks(app.clone())).await;
                if let Err(error) = &result {
                    eprintln!("FAIL: {error}");
                }
                passed.store(result.is_ok(), std::sync::atomic::Ordering::SeqCst);
                app.exit(if result.is_ok() { 0 } else { 1 });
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
    assert!(completed.load(std::sync::atomic::Ordering::SeqCst));
}
#[cfg(not(target_os = "macos"))]
fn main() {}
