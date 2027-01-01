//! Verify the production processor with embedded frontend assets in native WebKit.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");

use xaga_core::library::LibraryLocation;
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
        <img src="https://fixture.example/captured.png" alt="Captured image">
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
            std::collections::HashMap::from([(
                "https://fixture.example/captured.png".into(),
                "data:image/png;base64,AAAA".into(),
            )]),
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
            Default::default(),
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
        Default::default(),
        true,
    );
    let second = article_processor::process_capture(
        &app,
        &attempt,
        source_url,
        "<title>Second</title><p>Second capture.</p>".into(),
        Default::default(),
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
        Default::default(),
        true,
    )
    .await;
    assert_eq!(
        outcome.err().expect("empty capture must fail").code(),
        "article:processing"
    );
    assert_eq!(attempt.get_last_step(), "readability");

    let feed = article_processor::sanitize_feed(
        &app,
        xaga_core::atom::FeedHtml {
            text: vec!["Drawing with &lt;canvas&gt;<img src=x onerror=steal()>".into()],
            html: vec![
                "<p onclick=\"steal()\">Learn <b>shapes</b></p><script>steal()</script>".into(),
            ],
        },
    )
    .await
    .unwrap();
    assert_eq!(feed.text, ["Drawing with &lt;canvas&gt;"]);
    assert_eq!(feed.html, ["<p>Learn <b>shapes</b></p>"]);
    tokio::time::timeout(Duration::from_secs(1), async {
        while has_processor(&app, "article_processor-feed-") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the Feed's window did not close");

    verify_library_upgrade(&app).await;

    // Closing a window must not take the next one with it, so that every Feed of a refresh
    // gets its result.
    let refreshes = (0..8).map(|_| {
        let app = app.clone();
        tokio::spawn(async move {
            for _ in 0..12 {
                let feed = xaga_core::atom::FeedHtml {
                    text: vec!["Title".into()],
                    html: vec!["<p>Summary</p>".into()],
                };
                article_processor::sanitize_feed(&app, feed).await.unwrap();
            }
        })
    });
    for refresh in refreshes.collect::<Vec<_>>() {
        refresh.await.unwrap();
    }

    verify_visible_load_waits_for_article(&app, &server).await;
}

/// The upgrade cleans what earlier versions saved, with the production DOMPurify.
#[cfg(target_os = "macos")]
async fn verify_library_upgrade(app: &tauri::AppHandle) {
    use xaga_core::library;

    let dir = tempfile::tempdir().unwrap();
    let write = |path: std::path::PathBuf, contents: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, contents).unwrap();
        path
    };
    write(
        dir.path().join("metadata/library.yaml"),
        "format_version: \"0.36\"\n",
    );
    let unsafe_html = "<p onclick=\"steal()\">Learn <b>shapes</b></p><script>steal()</script><iframe src=\"https://example.test\"></iframe>";
    let article = write(
        library::entry_path(dir.path(), "article"),
        &format!(
            "---\nid: article\nsource: https://example.test/a\ntitle: T\nsummary: '{unsafe_html}'\n---\n\nBody\n"
        ),
    );
    let escaped = unsafe_html.replace('<', "&lt;").replace('>', "&gt;");
    let feed = write(
        library::feed_path(dir.path(), "feed"),
        &format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>feed</id><title>Feed</title><updated>2026-01-01T00:00:00Z</updated><entry><id>urn:a</id><title>A</title><updated>2026-01-01T00:00:00Z</updated><author><name>Name{escaped}</name></author><summary>{escaped}</summary><content type="html">{escaped}</content></entry></feed>"#
        ),
    );
    let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
    let report = library::upgrade_library(
        &LibraryLocation::local(dir.path()),
        &lock,
        library::LibraryVersion::new(0, 37),
        &|html| article_processor::sanitize_feed(app, html),
        |_| {},
    )
    .await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(report.converted, 2);
    let article = std::fs::read_to_string(article).unwrap();
    assert!(
        article.contains(r#"summary: "<p>Learn <b>shapes</b></p>""#),
        "{article}"
    );
    let feed = std::fs::read_to_string(feed).unwrap();
    let feed = xaga_core::atom::parse_atom(&feed).unwrap();
    let entry = &feed.entries()[0];
    let clean = "<p>Learn <b>shapes</b></p>";
    assert_eq!(entry.summary().unwrap().value, clean);
    assert_eq!(entry.content().unwrap().value(), Some(clean));
    assert_eq!(entry.authors()[0].name(), "NameLearn shapes");
    eprintln!("PASS: the library upgrade cleans saved Feed data");
}

/// A bot check answers the article's address first and reloads into the article.
#[cfg(target_os = "macos")]
async fn verify_visible_load_waits_for_article(
    app: &tauri::AppHandle,
    server: &resource_server::Server,
) {
    let origin = format!("http://localhost:{}", server.address.port());
    app.add_capability(
        tauri::ipc::CapabilityBuilder::new("visible-load-fixture")
            .window("loader-*")
            .local(false)
            .remote(format!("{origin}/*"))
            .permission("allow-loader-callbacks"),
    )
    .unwrap();

    let (reloaded, unsettled, unchanged, elsewhere, closed) = tokio::join!(
        load_visible(app, server, &origin, "reloaded", "location.reload()", ""),
        // The page changes more often than the loader's settle delay.
        load_visible(
            app,
            server,
            &origin,
            "unsettled",
            "location.reload()",
            "<b id=ad></b><script>setInterval(() => { ad.textContent = Date.now(); }, 50);</script>",
        ),
        load_visible(app, server, &origin, "unchanged", "", ""),
        load_visible(
            app,
            server,
            &origin,
            "elsewhere",
            "location.href = '/elsewhere/other'",
            "",
        ),
        load_visible(app, server, &origin, "closed", "CLOSE", ""),
    );

    for (name, load) in [("reloaded", &reloaded), ("unsettled", &unsettled)] {
        let article = load.article.as_ref().unwrap_or_else(|error| {
            panic!("{name}: {error}; {}", load.report);
        });
        assert!(
            article["markdown"]
                .as_str()
                .unwrap()
                .contains(&format!("Text of {name}.")),
            "{name}: {article}"
        );
    }
    assert!(reloaded.elapsed < VISIBLE_DEADLINE, "waited for deadline");
    for (name, load) in [
        ("unchanged", &unchanged),
        ("elsewhere", &elsewhere),
        ("closed", &closed),
    ] {
        assert_eq!(
            load.article.as_ref().err().map(String::as_str),
            Some("Article processing failed: Could not extract article content"),
            "{name}: {}",
            load.report
        );
    }
    assert!(closed.elapsed < VISIBLE_DEADLINE, "close did not end wait");
    eprintln!("PASS: a visible load waits for the article after a page without one");
}

#[cfg(target_os = "macos")]
const VISIBLE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(8);

#[cfg(target_os = "macos")]
struct VisibleLoad {
    article: Result<serde_json::Value, String>,
    elapsed: std::time::Duration,
    report: serde_json::Value,
}

/// Loads a page without an article, which runs `action` after its capture.
/// The same address then returns the article followed by `article_extra`.
#[cfg(target_os = "macos")]
async fn load_visible(
    app: &tauri::AppHandle,
    server: &resource_server::Server,
    origin: &str,
    name: &str,
    action: &str,
    article_extra: &str,
) -> VisibleLoad {
    use std::{sync::atomic::Ordering, time::Duration};

    let path = format!("/{name}");
    let article = |text: &str| {
        let paragraph = format!(
            "<p>Text of {text}. {}</p>",
            "Several words here, and more. ".repeat(12)
        );
        format!(
            "<!doctype html><title>{text}</title><article><h1>{text}</h1>{}</article>{article_extra}",
            paragraph.repeat(4)
        )
        .into_bytes()
    };
    let closes = action == "CLOSE";
    let script = if closes { "" } else { action };
    // Later than the first capture, which follows 300 ms without DOM changes.
    let check = server.add_response(
        &path,
        format!(
            "<!doctype html><title>Check</title><body><script>setTimeout(() => {{ {script} }}, 900)</script></body>"
        )
        .into_bytes(),
        "text/html",
        None,
        None,
    );
    server.add_response(
        &format!("{path}/other"),
        article("another page"),
        "text/html",
        None,
        None,
    );

    let attempt = app
        .state::<article_diagnostics::ArticleDiagnostics>()
        .create_attempt("visible");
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
    let url = format!("{origin}{path}");
    let started = std::time::Instant::now();
    let deadline = tokio::time::Instant::now() + VISIBLE_DEADLINE;
    let load = async {
        let capture = article_loader::load_via_webview(
            app,
            &pending,
            &url,
            VISIBLE_DEADLINE.as_secs(),
            Some(fetch_client::DEFAULT_MAX_REDIRECTS),
            true,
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
        )
        .await
        .unwrap();
        article_processor::process_loader_capture(app, &attempt, &url, capture, deadline, true)
            .await
    };
    let window = || {
        let sessions = app.state::<loader_identity::LoaderSessions>();
        app.webview_windows()
            .into_iter()
            .find(|(label, _)| sessions.source_url(label).as_deref() == Some(&url))
            .map(|(_, window)| window)
    };
    let serve = async {
        while !check.seen.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        server.add_response(&path, article(name), "text/html", None, None);
        if closes {
            let waiting = || {
                let report = serde_json::to_value(attempt.get_diagnostic()).unwrap();
                report["events"].as_array().unwrap().iter().any(|event| {
                    event["step"] == "capture_wait"
                        && event["detail"].as_str().unwrap().contains("another page")
                })
            };
            // Close regardless, so a load that never waits fails its assertion.
            let _ = tokio::time::timeout(Duration::from_secs(5), async {
                while !waiting() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await;
            window().unwrap().close().unwrap();
        }
    };
    let (result, ()) = tokio::join!(load, serve);
    let elapsed = started.elapsed();
    assert!(
        !pending
            .lock()
            .unwrap()
            .values()
            .any(|request| request.attempt.get_id() == attempt.get_id()),
        "{name}: request outlived its load"
    );
    if closes {
        tokio::time::timeout(Duration::from_secs(5), async {
            while window().is_some() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("closed window is still open");
    } else {
        window()
            .unwrap_or_else(|| panic!("{name}: visible window did not stay open"))
            .destroy()
            .unwrap();
    }
    VisibleLoad {
        article: result
            .map(|(_, article)| serde_json::to_value(article).unwrap())
            .map_err(|error| error.to_string()),
        elapsed,
        report: serde_json::to_value(attempt.get_diagnostic()).unwrap(),
    }
}

#[cfg(target_os = "macos")]
fn has_processor(app: &tauri::AppHandle, label_prefix: &str) -> bool {
    app.webview_windows()
        .keys()
        .any(|label| label.starts_with(label_prefix))
}
