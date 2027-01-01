//! An article must be captured when its page finishes, even if the page's scripts keep the
//! `load` event from reaching the capture script.
//! Uses the production loader and a local server; no account settings or user library are opened.
//! Requires a macOS desktop session. One case opens a visible window for a moment.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
#[path = "support/resource_server.rs"]
mod resource_server;

#[cfg(target_os = "macos")]
mod missing_load_event {
    use super::resource_server::{Gate, Server};
    use super::*;
    use std::sync::atomic::Ordering;

    const DEADLINE_SECS: u64 = 8;

    /// WebKit removes the listeners on the window, then runs the capture script again.
    const REPLACED_DOCUMENT: &str = r#"<!doctype html><p>original</p><script>
        addEventListener("DOMContentLoaded", () => {
          document.open();
          document.write('<!doctype html><link rel="icon" href="/icon.png">' +
            '<article><p>article text</p><img src="/image.png"></article>');
          document.close();
        });
        </script>"#;
    /// Stops `load` during the capture phase, before other listeners receive it.
    const BLOCKED_EVENT: &str = r#"<!doctype html><link rel="icon" href="/icon.png">
        <script>addEventListener("load", e => e.stopImmediatePropagation(), true);</script>
        <article><p>article text</p><img src="/image.png"></article>"#;
    /// The frame's document is never closed. WebKit reports that the page finished, but sends no
    /// `load`, and `document.readyState` stays "interactive".
    const OPEN_FRAME: &str = r#"<!doctype html><link rel="icon" href="/icon.png">
        <article><p>article text</p><img src="/image.png"></article>
        <iframe id="frame"></iframe>
        <script>
          const frame = document.getElementById("frame").contentDocument;
          frame.open();
          frame.write("<p>frame text</p>");
        </script>"#;
    /// The site icon's address returns a page with an open frame instead of an image.
    const PAGE_AS_ICON: &str = r#"<!doctype html><link rel="icon" href="/icon-page">
        <article><p>article text</p><img src="/image.png"></article>"#;
    const ICON_PAGE: &str = r#"<!doctype html><p>icon page text</p><iframe id="frame"></iframe>
        <script>
          const frame = document.getElementById("frame").contentDocument;
          frame.open();
          frame.write("<p>frame text</p>");
        </script>"#;
    const ORDINARY: &str = r#"<!doctype html><link rel="icon" href="/icon.png">
        <article><p>article text</p><img src="/image.png"></article>"#;
    const STALLED: &str = r#"<!doctype html>
        <article><p>article text</p><img src="/stalled.png"></article>"#;

    /// One frame never answers, so WebKit never reports that the page finished.
    const UNFINISHED: &str = r#"<!doctype html><link rel="icon" href="/icon.png">
        <article><p>article text</p><img src="/loaded.png"><img src="/redirected.png">
        <img src="/stalled.png"></article><div style="height: 30000px"></div>
        <img loading="lazy" src="/lazy.png"><iframe src="/stalled-frame"></iframe>"#;

    struct Outcome {
        capture: article_loader::LoaderCapture,
        /// The result of requesting the icon that the page names.
        icon: Option<String>,
        icon_time: std::time::Duration,
        events: Vec<serde_json::Value>,
    }

    impl Outcome {
        fn count(&self, step: &str, outcome: &str, code: &str) -> usize {
            self.events
                .iter()
                .filter(|e| e["step"] == step && e["outcome"] == outcome && e["code"] == code)
                .count()
        }

        fn timed_out(&self) -> bool {
            self.count("capture_wait", "failed", "article:timeout") > 0
        }

        /// The page settled once, its image was saved once, and the deadline was not used.
        fn check_settled_capture(&self) -> Result<(), String> {
            let checks = [
                ("no capture timeout", !self.timed_out()),
                (
                    "article text captured",
                    self.capture.html.contains("<p>article text</p>"),
                ),
                (
                    "settled exactly once",
                    self.count("dom_settle", "succeeded", "") == 1,
                ),
                (
                    "image capture started exactly once",
                    self.count("image_capture", "started", "image:attempted") == 1,
                ),
                (
                    "article image saved",
                    self.capture.images.iter().any(|(url, data)| {
                        url.ends_with("/image.png") && data.starts_with("data:image/png;base64,")
                    }),
                ),
            ];
            report(&checks)
        }

        /// The page at the icon's address ended the request and did not become the icon.
        fn check_rejected_icon(&self) -> Result<(), String> {
            report(&[
                (
                    "no icon timeout",
                    self.icon_time < std::time::Duration::from_secs(DEADLINE_SECS),
                ),
                (
                    "icon rejected once",
                    self.count("favicon", "warning", "article:favicon-unavailable") == 1,
                ),
                (
                    "article text kept",
                    self.capture.html.contains("<p>article text</p>"),
                ),
                ("no icon", self.icon.is_none()),
            ])
        }

        fn check_icon(&self) -> Result<(), String> {
            report(&[("site icon captured", self.icon.is_some())])
        }
    }

    fn report(checks: &[(&str, bool)]) -> Result<(), String> {
        let failed: Vec<_> = checks.iter().filter(|c| !c.1).map(|c| c.0).collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(format!("not met: {}", failed.join("; ")))
        }
    }

    async fn load(
        app: &tauri::AppHandle,
        server: &Server,
        name: &str,
        keep_open: bool,
    ) -> Result<Outcome, String> {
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
        let capture = article_loader::load_via_webview(
            app,
            &pending,
            &format!("http://localhost:{}/{name}", server.address.port()),
            DEADLINE_SECS,
            Some(fetch_client::DEFAULT_MAX_REDIRECTS),
            keep_open,
            article_loader::LoaderPurpose::Article,
            true,
            true,
            true,
            false,
            Ok(None),
            &[],
            true,
            proxy.clone(),
            attempt.clone(),
        )
        .await?;
        let icon_start = std::time::Instant::now();
        let icon = match capture.favicon_candidates.first() {
            Some(url) => {
                article_loader::load_favicon(
                    app,
                    &pending,
                    url,
                    DEADLINE_SECS,
                    fetch_client::DEFAULT_MAX_REDIRECTS,
                    false,
                    Ok(None),
                    proxy,
                    attempt.clone(),
                )
                .await
            }
            None => None,
        };
        let diagnostic = serde_json::to_value(attempt.get_diagnostic()).unwrap();
        Ok(Outcome {
            capture,
            icon,
            icon_time: icon_start.elapsed(),
            events: diagnostic["events"].as_array().unwrap().clone(),
        })
    }

    pub(super) async fn verify(app: tauri::AppHandle) -> bool {
        let server = Server::new().await;
        app.add_capability(
            tauri::ipc::CapabilityBuilder::new("missing-load-event-fixture")
                .window("loader-*")
                .local(false)
                .remote(format!("http://localhost:{}/*", server.address.port()))
                .permission("allow-loader-callbacks"),
        )
        .unwrap();
        let png = include_bytes!("../icons/32x32.png").to_vec();
        let image = png.clone();
        for (path, body, mime) in [
            (
                "/replaced",
                REPLACED_DOCUMENT.as_bytes().to_vec(),
                "text/html",
            ),
            ("/blocked", BLOCKED_EVENT.as_bytes().to_vec(), "text/html"),
            ("/open-frame", OPEN_FRAME.as_bytes().to_vec(), "text/html"),
            (
                "/page-as-icon",
                PAGE_AS_ICON.as_bytes().to_vec(),
                "text/html",
            ),
            ("/icon-page", ICON_PAGE.as_bytes().to_vec(), "text/html"),
            ("/ordinary", ORDINARY.as_bytes().to_vec(), "text/html"),
            ("/stalled", STALLED.as_bytes().to_vec(), "text/html"),
            ("/unfinished", UNFINISHED.as_bytes().to_vec(), "text/html"),
            ("/image.png", png.clone(), "image/png"),
            ("/icon.png", png, "image/png"),
        ] {
            server.add_response(path, body, mime, None, None);
        }
        let loaded_image =
            server.add_response("/loaded.png", image.clone(), "image/png", None, None);
        let redirected_image = server.add_redirect("/redirected.png", "/redirect-target.png");
        server.add_response(
            "/redirect-target.png",
            image.clone(),
            "image/png",
            None,
            None,
        );
        let lazy_image = server.add_response("/lazy.png", image, "image/png", None, None);
        server.add_response(
            "/stalled-frame",
            Vec::new(),
            "text/html",
            Some(Arc::new(Gate::default())),
            None,
        );
        let stalled_image = server.add_response(
            "/stalled.png",
            Vec::new(),
            "image/png",
            Some(Arc::new(Gate::default())),
            None,
        );

        let (blocked, open_frame, visible, page_as_icon, replaced, ordinary, stalled, unfinished) = tokio::join!(
            load(&app, &server, "blocked", false),
            load(&app, &server, "open-frame", false),
            load(&app, &server, "open-frame", true),
            load(&app, &server, "page-as-icon", false),
            load(&app, &server, "replaced", false),
            load(&app, &server, "ordinary", false),
            load(&app, &server, "stalled", false),
            load(&app, &server, "unfinished", false),
        );

        let settled = |outcome: &Result<Outcome, String>| {
            outcome
                .as_ref()
                .map_err(String::clone)?
                .check_settled_capture()
        };
        let icon = |outcome: &Result<Outcome, String>| {
            outcome.as_ref().map_err(String::clone)?.check_icon()
        };
        let results = [
            (
                "NEW blocked load event is captured when it finishes",
                settled(&blocked),
            ),
            ("NEW blocked load event keeps its site icon", icon(&blocked)),
            (
                "NEW page with an open frame is captured when it finishes",
                settled(&open_frame),
            ),
            (
                "NEW page with an open frame keeps its site icon",
                icon(&open_frame),
            ),
            ("NEW visible window with an open frame", settled(&visible)),
            (
                "NEW page returned as the site icon ends the wait for the icon",
                page_as_icon
                    .as_ref()
                    .map_err(String::clone)
                    .and_then(Outcome::check_rejected_icon),
            ),
            (
                "PROTECT replaced document is captured once",
                settled(&replaced),
            ),
            (
                "PROTECT replaced document keeps its site icon",
                icon(&replaced),
            ),
            ("PROTECT ordinary page is captured once", settled(&ordinary)),
            ("PROTECT ordinary page keeps its site icon", icon(&ordinary)),
            (
                "NEW unfinished page keeps its downloaded images, without another request",
                unfinished
                    .as_ref()
                    .map_err(String::clone)
                    .and_then(|outcome| {
                        let mut images: Vec<_> = outcome
                            .capture
                            .images
                            .keys()
                            .filter_map(|url| url.rsplit('/').next())
                            .collect();
                        images.sort_unstable();
                        report(&[
                            ("deadline reached", outcome.timed_out()),
                            (
                                "only downloaded images",
                                images == ["loaded.png", "redirected.png"],
                            ),
                            (
                                "one request for the loaded image",
                                loaded_image.requests.load(Ordering::SeqCst) == 1,
                            ),
                            (
                                "one request for the redirected image",
                                redirected_image.requests.load(Ordering::SeqCst) == 1,
                            ),
                            (
                                "no request for the image the page did not load",
                                lazy_image.requests.load(Ordering::SeqCst) == 0,
                            ),
                        ])
                    }),
            ),
            ("NEW unfinished page keeps its site icon", icon(&unfinished)),
            (
                "PROTECT unfinished page is captured only at the deadline",
                stalled.as_ref().map_err(String::clone).and_then(|outcome| {
                    report(&[
                        (
                            "image request seen",
                            stalled_image.seen.load(Ordering::SeqCst),
                        ),
                        ("deadline reached", outcome.timed_out()),
                        (
                            "page not settled",
                            outcome.count("dom_settle", "succeeded", "") == 0,
                        ),
                        (
                            "available text captured",
                            outcome.capture.html.contains("<p>article text</p>"),
                        ),
                    ])
                }),
            ),
        ];
        let mut passed = true;
        for (name, result) in results {
            match result {
                Ok(()) => println!("PASS: {name}"),
                Err(error) => {
                    passed = false;
                    println!("FAIL: {name}: {error}");
                }
            }
        }
        passed
    }
}

#[cfg(target_os = "macos")]
fn main() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let passed = Arc::new(AtomicBool::new(false));
    let completed = passed.clone();
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    let handler: Box<tauri::ipc::InvokeHandler<tauri::Wry>> = Box::new(tauri::generate_handler![
        commands::loader_capture::receive_html,
        commands::loader_capture::capture_and_close_loader,
        commands::loader_capture::receive_image,
        commands::loader_capture::add_loader_diagnostic_event,
        commands::loader_capture::loader_will_unload,
        commands::loader_capture::loader_page_loaded,
    ]);
    tauri::Builder::default()
        .manage(article_loader::PendingRequests::default())
        .manage(article_processor::PendingProcessors::default())
        .manage(article_diagnostics::ArticleDiagnostics::default())
        .manage(loader_identity::LoaderSessions::default())
        .invoke_handler(move |invoke| {
            if !webkit::article_loader_bridge::authorizes(&invoke.message) {
                invoke.resolver.reject(error::AppError::Unauthorized);
                return true;
            }
            handler(invoke)
        })
        .setup(move |app| {
            let app = app.handle().clone();
            let watchdog = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                eprintln!("FAIL: missing load event watchdog");
                watchdog.exit(1);
            });
            tauri::async_runtime::spawn(async move {
                let verify = tauri::async_runtime::spawn(missing_load_event::verify(app.clone()));
                let success = verify.await.unwrap_or(false);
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
