//! Verify the production processor with embedded frontend assets in native WebKit.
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

    let passed = Arc::new(AtomicBool::new(false));
    let completed = passed.clone();
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    tauri::Builder::default()
        .manage(article_processor::PendingProcessors::default())
        .manage(article_diagnostics::ArticleDiagnostics::default())
        .invoke_handler(tauri::generate_handler![
            article_processor::read_processor_capture,
            article_processor::receive_processed_article
        ])
        .setup(move |app| {
            let app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let task_app = app.clone();
                let verification = tauri::async_runtime::spawn(verify(task_app));
                let result =
                    tokio::time::timeout(std::time::Duration::from_secs(50), verification).await;
                if !matches!(result, Ok(Ok(()))) {
                    eprintln!("FAIL: processor WebKit verification: {result:?}");
                }
                let success = matches!(result, Ok(Ok(())));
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
    use std::{sync::atomic::AtomicBool, time::Duration};

    let server = resource_server::Server::new().await;
    server.add_response(
        "/reader",
        b"<!doctype html><title>Reader fixture</title>".to_vec(),
        "text/html",
        None,
        None,
    );
    let heartbeat = server.add_response("/heartbeat", vec![], "text/plain", None, None);
    let ready = Arc::new(AtomicBool::new(false));
    let page_ready = ready.clone();
    let main = WebviewWindowBuilder::new(
        &app,
        "main",
        WebviewUrl::External(format!("http://{}/reader", server.address).parse().unwrap()),
    )
    .on_page_load(move |_, page| {
        if matches!(page.event(), tauri::webview::PageLoadEvent::Finished) {
            page_ready.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    })
    .build()
    .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready.load(std::sync::atomic::Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("reader fixture did not load");
    let network = server.add_response(
        "/processor-network",
        b"unexpected".to_vec(),
        "text/plain",
        None,
        None,
    );
    let image_url = format!("http://{}/processor-network", server.address);
    let source_url = "https://fixture.example/posts/article";
    let diagnostics = app.state::<article_diagnostics::ArticleDiagnostics>();
    let attempt = diagnostics.create_attempt("load");
    let label_prefix = format!("article_processor-{}-", attempt.get_id());
    let body = format!(
        r#"<!doctype html><title>Processor fixture</title><link rel="icon" href="/favicon.png"><article>
        <h1>Processor fixture</h1><img src="{image_url}" alt="Fixture image">
        <img src="../relative.png" alt="Relative image">
        <img src="data:image/png;base64,AAAA" data-xaga-url="https://fixture.example/captured.png" alt="Captured image">
        <iframe src="{image_url}"></iframe>
        <script src="{image_url}"></script>
        {}<p>End of the large capture.</p></article>"#,
        "<p>A separate WebKit view processes this captured article. The reader can respond to user input while extraction is running.</p>".repeat(4_000)
    );
    let processor_app = app.clone();
    let large_capture = body.clone();
    let processing = tokio::spawn(async move {
        article_processor::process_capture(
            &processor_app,
            &attempt,
            source_url,
            large_capture,
            None,
            None,
            true,
        )
        .await
    });

    tokio::time::timeout(Duration::from_secs(10), async {
        while !has_processor(&app, &label_prefix) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("processor window did not open");

    let mut pulses = 0;
    let mut max_reply = Duration::ZERO;
    while !processing.is_finished() {
        let started = std::time::Instant::now();
        main.eval("void fetch('/heartbeat', { cache: 'no-store' })")
            .unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while heartbeat
                .requests
                .load(std::sync::atomic::Ordering::Relaxed)
                == pulses
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("reader webview stopped responding");
        max_reply = max_reply.max(started.elapsed());
        pulses += 1;
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let article = serde_json::to_value(processing.await.unwrap().unwrap()).unwrap();
    assert_eq!(article["title"], "Processor fixture");
    let markdown = article["markdown"].as_str().unwrap();
    assert!(markdown.contains("End of the large capture."));
    assert!(markdown.contains("![Fixture image]"));
    assert!(markdown.contains("![Relative image](https://fixture.example/relative.png)"));
    assert!(markdown.contains("![Captured image](https://fixture.example/captured.png)"));
    assert!(!markdown.contains("<iframe"));
    assert_eq!(article["favicon"], "https://fixture.example/favicon.png");
    assert_eq!(
        article["imageData"]["https://fixture.example/captured.png"],
        "data:image/png;base64,AAAA"
    );
    assert_eq!(
        network.requests.load(std::sync::atomic::Ordering::Relaxed),
        0
    );
    assert!(pulses > 0, "reader response must overlap processing");
    eprintln!(
        "PASS: {pulses} reader responses during large article processing (slowest {max_reply:?}); no processor network requests"
    );

    let attempt = diagnostics.create_attempt("load");
    let label_prefix = format!("article_processor-{}-", attempt.get_id());
    let processor_app = app.clone();
    let processor_attempt = attempt.clone();
    let processing = tokio::spawn(async move {
        article_processor::process_capture(
            &processor_app,
            &processor_attempt,
            source_url,
            body,
            None,
            None,
            true,
        )
        .await
    });
    tokio::time::timeout(Duration::from_secs(5), async {
        while !has_processor(&app, &label_prefix) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("processor window did not open for cancellation test");
    attempt.cancel();
    let cancelled = tokio::time::timeout(Duration::from_secs(1), processing)
        .await
        .expect("cancelled processor did not return promptly")
        .unwrap();
    assert!(cancelled.is_err());
    tokio::time::timeout(Duration::from_secs(1), async {
        while has_processor(&app, &label_prefix) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("cancelled processor window did not close");

    let attempt = diagnostics.create_attempt("load");
    let first = article_processor::process_capture(
        &app,
        &attempt,
        source_url,
        "<title>First</title><p>First capture.</p>".into(),
        None,
        None,
        true,
    );
    let second = article_processor::process_capture(
        &app,
        &attempt,
        source_url,
        "<title>Second</title><p>Second capture.</p>".into(),
        None,
        None,
        true,
    );
    let (first, second) = tokio::join!(first, second);
    assert_eq!(
        serde_json::to_value(first.unwrap()).unwrap()["title"],
        "First"
    );
    assert_eq!(
        serde_json::to_value(second.unwrap()).unwrap()["title"],
        "Second"
    );

    let attempt = diagnostics.create_attempt("load");
    let outcome = article_processor::process_capture(
        &app,
        &attempt,
        source_url,
        String::new(),
        None,
        None,
        true,
    )
    .await;
    assert_eq!(
        outcome.err().expect("empty capture must fail").code(),
        "article:processing"
    );
    assert_eq!(attempt.get_last_step(), "readability");
}

#[cfg(target_os = "macos")]
fn has_processor(app: &tauri::AppHandle, label_prefix: &str) -> bool {
    app.webview_windows()
        .keys()
        .any(|label| label.starts_with(label_prefix))
}
