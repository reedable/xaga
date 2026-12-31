//! Exercise the real loader, IPC handlers, downloads and teardown without
//! starting the application or opening a library. Requires a macOS desktop.
//! Include the crate privately so tests need no additional production API.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
#[path = "support/https_fixture.rs"]
mod https_fixture;
#[cfg(target_os = "macos")]
#[path = "support/pdf_fixture.rs"]
mod pdf_fixture;
#[cfg(target_os = "macos")]
#[path = "support/resource_server.rs"]
mod resource_server;

#[cfg(target_os = "macos")]
mod lifecycle {
    use super::resource_server::{Gate, Server, list_staging_directories};
    use super::*;
    use std::{sync::atomic::Ordering, time::Duration};
    use tauri::Listener;

    async fn until(message: &str, mut condition: impl FnMut() -> bool) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while !condition() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timed out: {message}"));
    }

    struct Load {
        label: String,
        attempt: article_diagnostics::ArticleLoadAttempt,
        proxy: std::sync::Weak<network_proxy::ScopedProxy>,
        port: u16,
        result:
            Option<tauri::async_runtime::JoinHandle<Result<article_loader::LoaderCapture, String>>>,
    }
    struct ViewOptions {
        purpose: article_loader::LoaderPurpose,
        max_redirects: u32,
        easyprivacy_rules: Option<article_loader::RuleList>,
        keep_open: bool,
        remote_images_allowed: bool,
        save_images: bool,
        is_favicon: bool,
        publisher_javascript_allowed: bool,
        indexed_db_allowed: bool,
    }

    async fn start(app: &tauri::AppHandle, server: &Server, name: &str, timeout: u64) -> Load {
        start_with_options(app, server, name, timeout, true, true, false).await
    }
    /// Requests one icon the way a saved article does. An unavailable icon is an error.
    async fn start_favicon(
        app: &tauri::AppHandle,
        server: &Server,
        path: &str,
        timeout: u64,
    ) -> Load {
        start_with_proxy(
            app,
            server,
            path,
            timeout,
            ViewOptions {
                purpose: article_loader::LoaderPurpose::Image,
                max_redirects: fetch_client::DEFAULT_MAX_REDIRECTS,
                easyprivacy_rules: None,
                keep_open: false,
                remote_images_allowed: true,
                save_images: true,
                is_favicon: true,
                publisher_javascript_allowed: false,
                indexed_db_allowed: false,
            },
            network_proxy::ProxyConfig::deny_all(),
        )
        .await
    }
    async fn start_with_options(
        app: &tauri::AppHandle,
        server: &Server,
        name: &str,
        timeout: u64,
        remote_images_allowed: bool,
        images: bool,
        publisher_javascript_allowed: bool,
    ) -> Load {
        start_with_proxy(
            app,
            server,
            name,
            timeout,
            ViewOptions {
                purpose: article_loader::LoaderPurpose::Article,
                max_redirects: fetch_client::DEFAULT_MAX_REDIRECTS,
                easyprivacy_rules: None,
                keep_open: false,
                remote_images_allowed,
                save_images: images,
                is_favicon: false,
                publisher_javascript_allowed,
                indexed_db_allowed: false,
            },
            network_proxy::ProxyConfig::deny_all(),
        )
        .await
    }

    async fn start_with_proxy(
        app: &tauri::AppHandle,
        server: &Server,
        name: &str,
        timeout: u64,
        options: ViewOptions,
        config: network_proxy::ProxyConfig,
    ) -> Load {
        let origin = format!("http://localhost:{}", server.address.port());
        start_at(app, &origin, server.address, name, timeout, options, config).await
    }

    async fn start_at(
        app: &tauri::AppHandle,
        origin: &str,
        address: std::net::SocketAddr,
        name: &str,
        timeout: u64,
        options: ViewOptions,
        config: network_proxy::ProxyConfig,
    ) -> Load {
        let attempt = app
            .state::<article_diagnostics::ArticleDiagnostics>()
            .create_attempt("load");
        let proxy_attempt = attempt.clone();
        let proxy = Arc::new(
            network_proxy::start_scoped(
                config
                    .with_local_endpoint("localhost".into(), address)
                    .unwrap()
                    .with_observer(Arc::new(move |code, detail| {
                        proxy_attempt.add_event(
                            "proxy",
                            "network",
                            article_diagnostics::ArticleDiagnosticOutcome::Warning,
                            code,
                            detail,
                        );
                    })),
            )
            .await
            .unwrap(),
        );
        let weak = Arc::downgrade(&proxy);
        let port = proxy.port;
        let load_app = app.clone();
        let pending = app
            .state::<article_loader::PendingRequests>()
            .inner()
            .clone();
        let load_attempt = attempt.clone();
        let url = format!("{origin}/{name}");
        let result = tauri::async_runtime::spawn(async move {
            if options.is_favicon {
                return article_loader::load_favicon(
                    &load_app,
                    &pending,
                    &url,
                    timeout,
                    options.max_redirects,
                    options.indexed_db_allowed,
                    Ok(options.easyprivacy_rules),
                    proxy,
                    load_attempt,
                )
                .await
                .map(|data| article_loader::LoaderCapture {
                    image_data: Some(data),
                    ..Default::default()
                })
                .ok_or_else(|| "favicon unavailable".into());
            }
            article_loader::load_via_webview(
                &load_app,
                &pending,
                &url,
                timeout,
                Some(options.max_redirects),
                options.keep_open,
                options.purpose,
                options.remote_images_allowed,
                options.save_images,
                options.publisher_javascript_allowed,
                options.indexed_db_allowed,
                Ok(options.easyprivacy_rules),
                &[],
                true,
                proxy,
                load_attempt,
            )
            .await
        });
        let mut label = None;
        until("pending loader registered", || {
            label = app
                .state::<article_loader::PendingRequests>()
                .lock()
                .unwrap()
                .iter()
                .find(|(_, r)| r.attempt.get_id() == attempt.get_id())
                .map(|(id, _)| format!("loader-{id}"));
            label.is_some()
        })
        .await;
        Load {
            label: label.unwrap(),
            attempt,
            proxy: weak,
            port,
            result: Some(result),
        }
    }
    async fn cancel(app: &tauri::AppHandle, load: &Load) {
        commands::articles::cancel_article_load(
            load.attempt.get_id(),
            app.clone(),
            app.state(),
            app.state(),
        )
        .await
        .unwrap();
    }
    async fn assert_cleanup(app: &tauri::AppHandle, load: &Load) {
        until("proxy owner released", || load.proxy.upgrade().is_none()).await;
        assert!(app.get_webview_window(&load.label).is_none());
        // The window's Destroyed handler releases the proxy before it removes
        // the session, so the session can outlive the proxy owner briefly.
        until("loader session removed", || {
            app.state::<loader_identity::LoaderSessions>()
                .source_url(&load.label)
                .is_none()
        })
        .await;
        // ScopedProxy drops by aborting its accept task. Its last Arc can
        // disappear before Tokio has polled that task's cancellation.
        tokio::time::timeout(Duration::from_secs(3), async {
            while tokio::net::TcpStream::connect(("127.0.0.1", load.port))
                .await
                .is_ok()
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("scoped proxy listener still open");
        assert!(
            !app.state::<article_loader::PendingRequests>()
                .lock()
                .unwrap()
                .values()
                .any(|r| r.attempt.get_id() == load.attempt.get_id())
        );
    }

    async fn verify_rule_attachment(app: &tauri::AppHandle, server: &Server) {
        let routes = [
            "easyprivacy-filtered",
            "easyprivacy-off",
            "easyprivacy-installed",
        ];
        for name in routes {
            server.add_article(name, None, None, None, false);
            let image = server.add_response(
                &format!("/{name}/blocked-image"),
                Vec::new(),
                "image/png",
                None,
                None,
            );
            let redirect = server.add_redirect(
                &format!("/{name}/redirect-image"),
                &format!("/{name}/blocked-image"),
            );
            server.add_response(
                &format!("/{name}"),
                format!(
                    r#"<!doctype html><title>Policy fixture</title><p>article-{name}</p><img src="/{name}/redirect-image">"#
                )
                .into_bytes(),
                "text/html",
                None,
                None,
            );

            let mut load = start_with_proxy(
                app,
                server,
                name,
                8,
                ViewOptions {
                    purpose: article_loader::LoaderPurpose::Article,
                    max_redirects: fetch_client::DEFAULT_MAX_REDIRECTS,
                    easyprivacy_rules: match name {
                        "easyprivacy-filtered" => Some((
                            "xaga-test-easyprivacy-image-fixture-v1".into(),
                            Box::new(|| Ok(r#"[{"trigger":{"url-filter":"/easyprivacy-filtered/blocked-image$"},"action":{"type":"block"}}]"#.into())),
                        )),
                        "easyprivacy-installed" => Some((
                            "xaga-test-easyprivacy-bundled-revision-v1".into(),
                            Box::new(|| easyprivacy_rules::compile(include_str!("../resources/easyprivacy/easyprivacy.txt"))),
                        )),
                        _ => None,
                    },
                    keep_open: false,
                    remote_images_allowed: true,
                    save_images: false,
                    is_favicon: false,
                    publisher_javascript_allowed: false,
                    indexed_db_allowed: false,
                },
                network_proxy::ProxyConfig::deny_all(),
            )
            .await;
            let capture = load.result.take().unwrap().await.unwrap().unwrap();
            assert!(capture.html.contains(&format!("article-{name}")));
            assert_eq!(
                image.requests.load(Ordering::SeqCst),
                usize::from(name != routes[0])
            );
            assert_eq!(redirect.requests.load(Ordering::SeqCst), 1);
            assert_cleanup(app, &load).await;
        }
    }

    async fn verify_easyprivacy_navigation_redirects(app: &tauri::AppHandle, server: &Server) {
        for (kind, purpose) in [
            ("article", article_loader::LoaderPurpose::Article),
            ("image", article_loader::LoaderPurpose::Image),
            ("favicon", article_loader::LoaderPurpose::Image),
        ] {
            for filtered in [true, false] {
                let name = format!("easyprivacy-{kind}-{filtered}");
                let redirect_source = format!("/{name}");
                let destination_path = format!("/{name}/target");
                let target = if kind == "article" {
                    server.add_response(
                        &destination_path,
                        b"<!doctype html><p>Redirected article</p>".to_vec(),
                        "text/html",
                        None,
                        None,
                    )
                } else {
                    server.add_article(&format!("{name}-icon"), None, None, None, true)
                };
                let destination_path = if kind == "article" {
                    destination_path
                } else {
                    format!("/{name}-icon/icon")
                };
                let redirect = server.add_redirect(&redirect_source, &destination_path);
                let mut load = start_with_proxy(
                    app,
                    server,
                    &name,
                    5,
                    ViewOptions {
                        purpose,
                        max_redirects: fetch_client::DEFAULT_MAX_REDIRECTS,
                        easyprivacy_rules: filtered.then(|| {
                            let rules = serde_json::json!([{
                                "trigger": { "url-filter": format!("{destination_path}$") },
                                "action": { "type": "block" }
                            }])
                            .to_string();
                            (
                                format!("xaga-test-{name}-v1"),
                                Box::new(move || Ok(rules)) as _,
                            )
                        }),
                        keep_open: false,
                        remote_images_allowed: true,
                        save_images: false,
                        is_favicon: kind == "favicon",
                        publisher_javascript_allowed: false,
                        indexed_db_allowed: false,
                    },
                    network_proxy::ProxyConfig::deny_all(),
                )
                .await;
                let result = load.result.take().unwrap().await.unwrap();
                assert!(
                    redirect.seen.load(Ordering::SeqCst),
                    "{name} did not reach first hop: {:?}; {}",
                    result.as_ref().err(),
                    serde_json::to_string(&load.attempt.get_diagnostic()).unwrap()
                );
                assert_eq!(
                    target.seen.load(Ordering::SeqCst),
                    !filtered,
                    "{name} target"
                );
                if kind == "favicon" {
                    assert_eq!(result.is_ok(), !filtered);
                }
                assert_cleanup(app, &load).await;
            }
        }
    }

    async fn verify_rule_preparation_failure(app: &tauri::AppHandle, server: &Server) {
        let page = server.add_response(
            "/easyprivacy-setup-failure",
            b"<!doctype html><p>Setup should fail before navigation</p>".to_vec(),
            "text/html",
            None,
            None,
        );
        let proxy = Arc::new(
            network_proxy::start_scoped(
                network_proxy::ProxyConfig::deny_all()
                    .with_local_endpoint("localhost".into(), server.address)
                    .unwrap(),
            )
            .await
            .unwrap(),
        );
        let attempt = app
            .state::<article_diagnostics::ArticleDiagnostics>()
            .create_attempt("load");
        let result = article_loader::load_via_webview(
            app,
            &app.state::<article_loader::PendingRequests>(),
            &format!(
                "http://localhost:{}/easyprivacy-setup-failure",
                server.address.port()
            ),
            5,
            Some(fetch_client::DEFAULT_MAX_REDIRECTS),
            false,
            article_loader::LoaderPurpose::Article,
            true,
            false,
            false,
            false,
            Err("fixture preparation error".into()),
            &[],
            true,
            proxy,
            attempt.clone(),
        )
        .await;
        assert!(matches!(result, Err(error) if error == "fixture preparation error"));
        assert!(!page.seen.load(Ordering::SeqCst));
        let report = serde_json::to_value(attempt.get_diagnostic()).unwrap();
        assert!(
            report["events"]
                .as_array()
                .unwrap()
                .iter()
                .any(|event| event["code"] == "article:webview-create")
        );
    }

    async fn verify_reachable_redirect(
        app: &tauri::AppHandle,
        server: &Server,
        endpoint: std::net::SocketAddrV4,
        keep_open: bool,
        child_frame: bool,
    ) {
        assert!(
            endpoint.ip().is_private(),
            "use the isolated fixture's private IPv4 address"
        );
        let staging_before = list_staging_directories();
        let visibility = if keep_open { "visible" } else { "hidden" };
        let frame = if child_frame {
            "child-frame"
        } else {
            "top-frame"
        };
        let name = format!("reachable-refusal-{visibility}-{frame}");
        let redirect_path = if keep_open || child_frame {
            let path = format!("/{name}/image");
            let image = format!(r#"<img src="{path}">"#);
            let content = if child_frame {
                let frame = format!("/{name}/frame");
                server.add_response(
                    &frame,
                    format!("<!doctype html>{image}").into_bytes(),
                    "text/html",
                    None,
                    None,
                );
                format!(r#"<iframe src="{frame}"></iframe>"#)
            } else {
                image
            };
            server.add_response(
                &format!("/{name}"),
                format!(
                    "<!doctype html><title>Routing fixture</title><p>article-{name}</p>{content}"
                )
                .into_bytes(),
                "text/html",
                None,
                None,
            );
            path
        } else {
            format!("/{name}")
        };
        let redirect = server.add_redirect(
            &redirect_path,
            &format!("http://{endpoint}/routing-fixture.png"),
        );
        let mut load = start_with_proxy(
            app,
            server,
            &name,
            7,
            ViewOptions {
                purpose: article_loader::LoaderPurpose::Article,
                max_redirects: fetch_client::DEFAULT_MAX_REDIRECTS,
                easyprivacy_rules: None,
                keep_open,
                remote_images_allowed: true,
                save_images: !keep_open && !child_frame,
                is_favicon: !keep_open && !child_frame,
                publisher_javascript_allowed: false,
                indexed_db_allowed: false,
            },
            // Allow HTTP and nonstandard CONNECT ports in this fixture so
            // the application must enforce its private-address policy.
            network_proxy::ProxyConfig::new(
                Arc::new(RwLock::new(true)),
                Arc::new(RwLock::new(true)),
            ),
        )
        .await;
        let result = load.result.take().unwrap().await.unwrap();
        assert!(redirect.seen.load(Ordering::SeqCst));
        if keep_open || child_frame {
            let capture = result.unwrap();
            assert!(capture.html.contains(&format!("article-{name}")));
            assert!(capture.pdf_bytes.is_none());
            assert!(capture.download_error.is_none());
        } else {
            assert!(result.is_err());
        }
        until("private-address refusal in the loader diagnostics", || {
            let report = serde_json::to_value(load.attempt.get_diagnostic()).unwrap();
            report["events"]
                .as_array()
                .unwrap()
                .iter()
                .any(|event| event["source"] == "proxy" && event["code"] == "proxy:address-blocked")
        })
        .await;
        if keep_open {
            app.get_webview_window(&load.label)
                .expect("visible loader remains open after capture")
                .close()
                .unwrap();
        }
        assert_cleanup(app, &load).await;
        until("reachable redirect leaves staging unchanged", || {
            list_staging_directories() == staging_before
        })
        .await;
        println!(
            "PASS: {visibility} {frame} production WebKit loader records private-address refusal and preserves capture"
        );
    }

    async fn verify_proxy_redirect_refusal(server: &Server) {
        let destination = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let destination_port = destination.local_addr().unwrap().port();
        let refused = format!("http://localhost:{destination_port}/refused");
        let redirect = server.add_redirect("/proxy-refusal", &refused);
        let reports = Arc::new(Mutex::new(Vec::new()));
        let observed = reports.clone();
        let config = network_proxy::ProxyConfig::deny_all()
            .with_local_endpoint("localhost".into(), server.address)
            .unwrap()
            .with_observer(Arc::new(move |code, detail| {
                observed
                    .lock()
                    .unwrap()
                    .push((code.to_owned(), detail.to_owned()));
            }));
        let proxy = network_proxy::start_scoped(config).await.unwrap();
        let response = fetch_client::build(
            proxy.port,
            fetch_client::DEFAULT_MAX_REDIRECTS,
            false,
            false,
        )
        .get(format!(
            "http://localhost:{}/proxy-refusal",
            server.address.port()
        ))
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
        assert_eq!(response.url().as_str(), refused);
        assert_eq!(redirect.requests.load(Ordering::SeqCst), 1);
        assert!(reports.lock().unwrap().iter().any(|(code, detail)| {
            code == "proxy:blocked"
                && detail.contains(&format!("destination=localhost:{destination_port}"))
        }));
        assert!(
            tokio::time::timeout(Duration::from_millis(100), destination.accept())
                .await
                .is_err()
        );
        println!("PASS: proxy-routed client refuses redirect before connecting to the destination");
    }

    /// Serves `/{name}` through `hops` redirects that alternate between two
    /// origins. Returns every response in request order, ending with the page.
    fn add_redirect_chain(
        server: &Server,
        origin: &str,
        name: &str,
        hops: usize,
        body: Vec<u8>,
        mime: &'static str,
    ) -> Vec<Arc<super::resource_server::Response>> {
        let path = |hop: usize| match hop {
            0 => format!("/{name}"),
            _ => format!("/{name}/{hop}"),
        };
        let mut chain: Vec<_> = (0..hops)
            .map(|hop| {
                let origin = if hop % 2 == 0 {
                    origin.replace("localhost", "127.0.0.1")
                } else {
                    origin.to_owned()
                };
                server.add_redirect(&path(hop), &format!("{origin}{}", path(hop + 1)))
            })
            .collect();
        chain.push(server.add_response(&path(hops), body, mime, None, None));
        chain
    }

    async fn verify_redirect_cap(app: &tauri::AppHandle, server: &Server) {
        let tls = https_fixture::serve(server.address);
        app.add_capability(
            tauri::ipc::CapabilityBuilder::new("redirect-fixture")
                .window("loader-*")
                .local(false)
                .remote(format!("http://127.0.0.1:{}/*", server.address.port()))
                .remote(format!("https://localhost:{}/*", tls.port()))
                .remote(format!("https://127.0.0.1:{}/*", tls.port()))
                .permission("allow-loader-callbacks"),
        )
        .unwrap();
        // Every loader shares Wry's delegate class, so later loaders accept
        // the fixture certificate from their first request.
        let setup = tauri::WebviewWindowBuilder::new(
            app,
            "tls-setup",
            tauri::WebviewUrl::External("about:blank".parse().unwrap()),
        )
        .visible(false)
        .build()
        .unwrap();
        let (installed, ready) = tokio::sync::oneshot::channel();
        setup
            .with_webview(move |native| {
                // SAFETY: Tauri provides the live WKWebView on the main thread.
                let webview = unsafe { &*native.inner().cast::<objc2::runtime::AnyObject>() };
                https_fixture::install_challenge_callback(webview);
                let _ = installed.send(());
            })
            .unwrap();
        ready.await.unwrap();
        setup.destroy().unwrap();

        let page = b"<!doctype html><title>Redirects</title><p>redirected page</p>".to_vec();
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(2, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let article = article_loader::LoaderPurpose::Article;
        for (scheme, address) in [("http", server.address), ("https", tls)] {
            let origin = format!("{scheme}://localhost:{}", address.port());
            for (kind, purpose, keep_open, max_redirects, body, mime) in [
                ("page", article, false, 0, page.clone(), "text/html"),
                ("page", article, false, 2, page.clone(), "text/html"),
                ("visible", article, true, 1, page.clone(), "text/html"),
                (
                    "pdf",
                    article,
                    false,
                    1,
                    super::pdf_fixture::pdf_fixture(),
                    "application/pdf",
                ),
                (
                    "image",
                    article_loader::LoaderPurpose::Image,
                    false,
                    1,
                    png.get_ref().clone(),
                    "image/png",
                ),
            ] {
                for hops in [max_redirects, max_redirects + 1] {
                    let name = format!("redirects-{scheme}-{kind}-{max_redirects}-{hops}");
                    let chain = add_redirect_chain(
                        server,
                        &origin,
                        &name,
                        hops as usize,
                        body.clone(),
                        mime,
                    );
                    let staging = list_staging_directories();
                    let started = std::time::Instant::now();
                    let mut load = start_at(
                        app,
                        &origin,
                        address,
                        &name,
                        30,
                        ViewOptions {
                            purpose,
                            max_redirects,
                            easyprivacy_rules: None,
                            keep_open,
                            remote_images_allowed: true,
                            save_images: purpose == article_loader::LoaderPurpose::Image,
                            is_favicon: false,
                            publisher_javascript_allowed: false,
                            indexed_db_allowed: false,
                        },
                        network_proxy::ProxyConfig::deny_all(),
                    )
                    .await;
                    let result = load.result.take().unwrap().await.unwrap();
                    let elapsed = started.elapsed();
                    let report = serde_json::to_value(load.attempt.get_diagnostic()).unwrap();
                    let refusal =
                        report["events"].as_array().unwrap().iter().find(|event| {
                            event["code"] == loader_redirects::TOO_MANY_REDIRECTS_CODE
                        });
                    let requested: Vec<_> = chain
                        .iter()
                        .map(|response| response.seen.load(Ordering::SeqCst))
                        .collect();
                    if hops <= max_redirects {
                        let capture =
                            result.unwrap_or_else(|error| panic!("{name}: {error}; {report}"));
                        match kind {
                            "pdf" => assert_eq!(capture.pdf_bytes, Some(body.clone()), "{name}"),
                            "image" => assert!(capture.image_data.is_some(), "{name}: {report}"),
                            _ => assert!(capture.html.contains("redirected page"), "{name}"),
                        }
                        assert!(requested.iter().all(|seen| *seen), "{name}: {requested:?}");
                        assert!(refusal.is_none(), "{name}: {report}");
                        if keep_open {
                            app.get_webview_window(&load.label)
                                .expect("visible loader remains open after capture")
                                .close()
                                .unwrap();
                        }
                    } else {
                        assert!(
                            matches!(
                                &result,
                                Err(error) if error == loader_redirects::TOO_MANY_REDIRECTS
                            ),
                            "{name}: {result:?}; {report}"
                        );
                        assert_eq!(
                            refusal.map(|event| &event["outcome"]),
                            Some(&serde_json::json!("failed")),
                            "{name}: {report}"
                        );
                        assert!(elapsed < Duration::from_secs(15), "{name}: {elapsed:?}");
                    }
                    assert_cleanup(app, &load).await;
                    if hops > max_redirects {
                        // The refused request would have arrived by now.
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        let (last, permitted) = chain.split_last().unwrap();
                        assert!(
                            permitted.iter().all(|r| r.seen.load(Ordering::SeqCst)),
                            "{name}: {requested:?}"
                        );
                        assert!(!last.seen.load(Ordering::SeqCst), "{name} sent the request");
                    }
                    until("redirect staging removed", || {
                        list_staging_directories() == staging
                    })
                    .await;
                    println!("PASS: {name} in {elapsed:?}");
                }
            }

            // Later navigations redirect more often than the cap allows.
            let name = format!("redirects-{scheme}-later");
            let frame = format!("{name}-frame");
            let next = format!("{name}-next");
            server.add_response(
                &format!("/{name}"),
                format!(
                    "<!doctype html><title>First page</title><p>first page</p>\
                     <iframe src=\"/{frame}\"></iframe>"
                )
                .into_bytes(),
                "text/html",
                None,
                None,
            );
            let frame = add_redirect_chain(server, &origin, &frame, 2, page.clone(), "text/html");
            let next_page =
                add_redirect_chain(server, &origin, &next, 2, page.clone(), "text/html");
            let mut load = start_at(
                app,
                &origin,
                address,
                &name,
                15,
                ViewOptions {
                    purpose: article,
                    max_redirects: 0,
                    easyprivacy_rules: None,
                    keep_open: true,
                    remote_images_allowed: true,
                    save_images: false,
                    is_favicon: false,
                    publisher_javascript_allowed: true,
                    indexed_db_allowed: false,
                },
                network_proxy::ProxyConfig::deny_all(),
            )
            .await;
            let capture = load.result.take().unwrap().await.unwrap().unwrap();
            assert!(capture.html.contains("first page"));
            until("the iframe followed its redirects", || {
                frame.last().unwrap().seen.load(Ordering::SeqCst)
            })
            .await;
            let window = app
                .get_webview_window(&load.label)
                .expect("visible loader remains open after capture");
            window.eval(format!("location.href = '/{next}'")).unwrap();
            until("the script navigation followed its redirects", || {
                next_page.last().unwrap().seen.load(Ordering::SeqCst)
            })
            .await;
            window.destroy().unwrap();
            assert_cleanup(app, &load).await;
            println!("PASS: {name}: the cap does not refuse iframe or script navigations");
        }
        assert!(https_fixture::ACCEPTED.load(Ordering::SeqCst));
    }

    async fn verify_stalled_resources(app: &tauri::AppHandle, server: &Server) {
        let baseline = list_staging_directories();
        let gate = Arc::new(Gate::default());
        server.add_article("good", None, None, None, true);
        server.add_article("bad", None, None, None, false);
        let stalled = server.add_article("stalled", None, Some(gate.clone()), None, true);
        let stalled_download =
            server.add_article("stalled-download", None, None, Some(gate.clone()), true);
        let headers_start = std::time::Instant::now();
        let slow = start_favicon(app, server, "stalled/icon", 5).await;
        until("stalled favicon requested", || {
            stalled.seen.load(Ordering::SeqCst)
        })
        .await;
        let download_start = std::time::Instant::now();
        let slow_download = start_favicon(app, server, "stalled-download/icon", 5).await;
        until("native download stalled after first byte", || {
            app.state::<article_loader::PendingRequests>()
                .lock()
                .unwrap()
                .values()
                .any(|r| r.attempt.get_id() == slow_download.attempt.get_id() && r.download_active)
        })
        .await;
        let good = start_favicon(app, server, "good/icon", 15).await;
        let bad = start_favicon(app, server, "bad/icon", 15).await;
        for (name, mut load) in [
            ("good", good),
            ("bad", bad),
            ("stalled", slow),
            ("stalled-download", slow_download),
        ] {
            let result = load.result.take().unwrap().await.unwrap();
            assert_eq!(result.is_ok(), name == "good", "{name}");
            if name != "good" {
                let diagnostic = serde_json::to_value(load.attempt.get_diagnostic()).unwrap();
                assert!(
                    diagnostic["events"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|event| event["step"] == "favicon" && event["outcome"] == "warning")
                );
            }
            if name == "stalled" || name == "stalled-download" {
                let (response, started) = if name == "stalled" {
                    (&stalled, headers_start)
                } else {
                    (&stalled_download, download_start)
                };
                let bytes = response.body_bytes_written.load(Ordering::SeqCst);
                assert_eq!(bytes, usize::from(name == "stalled-download"));
                println!(
                    "OBSERVED: {name}: {bytes} body bytes written, {:?}",
                    started.elapsed()
                );
            }
            assert_cleanup(app, &load).await;
            cancel(app, &load).await; // completion followed by cancellation is harmless
            println!("PASS: concurrent icon request {name} has its own result");
        }
        gate.release();
        until("stalled resource staging removed", || {
            list_staging_directories() == baseline
        })
        .await;
    }

    async fn verify_image_document_bounds(app: &tauri::AppHandle, server: &Server) {
        use image::{ExtendedColorType, ImageEncoder, codecs::png};

        let baseline = list_staging_directories();
        let (width, height) = (2048, 1280);
        // An uncompressed PNG exceeds the byte limit without generating and
        // compressing random pixels during the native fixture.
        let pixels = vec![0; (width * height * 4) as usize];
        let mut image = Vec::new();
        png::PngEncoder::new_with_quality(
            &mut image,
            png::CompressionType::Uncompressed,
            png::FilterType::NoFilter,
        )
        .write_image(&pixels, width, height, ExtendedColorType::Rgba8)
        .unwrap();
        let image_bytes = image.len();
        assert!(image_bytes as u64 > resource_download::IMAGE_MAX_BYTES);
        let response = server.add_response("/oversized-image.png", image, "image/png", None, None);

        let started = std::time::Instant::now();
        let mut load = start_with_proxy(
            app,
            server,
            "oversized-image.png",
            5,
            ViewOptions {
                purpose: article_loader::LoaderPurpose::Image,
                max_redirects: fetch_client::DEFAULT_MAX_REDIRECTS,
                easyprivacy_rules: None,
                keep_open: false,
                remote_images_allowed: true,
                save_images: true,
                is_favicon: false,
                publisher_javascript_allowed: false,
                indexed_db_allowed: false,
            },
            network_proxy::ProxyConfig::deny_all(),
        )
        .await;
        let result = load.result.take().unwrap().await.unwrap();
        let requests = response.requests.load(Ordering::SeqCst);
        let written = response.body_bytes_written.load(Ordering::SeqCst);
        let first = response.first_body_bytes_written.load(Ordering::SeqCst);
        let outcome = match &result {
            Ok(capture) => capture
                .download_error
                .as_deref()
                .unwrap_or("image accepted"),
            Err(error) => error,
        };
        println!(
            "OBSERVED: oversized image document: {image_bytes} response bytes, {requests} requests, {first} first-response body bytes, {written} total body bytes, {:?}, {outcome}",
            started.elapsed()
        );
        assert!(response.seen.load(Ordering::SeqCst));
        assert!(match result {
            Ok(capture) => capture.image_data.is_none() && capture.download_error.is_some(),
            Err(_) => true,
        });
        assert_cleanup(app, &load).await;
        until("oversized image staging removed", || {
            list_staging_directories() == baseline
        })
        .await;
    }

    async fn verify_capture_isolation(app: &tauri::AppHandle, server: &Server) {
        server.add_response(
            "/publisher-scripts",
            br#"<!doctype html><title>Publisher scripts</title>
                <article id="article"><p>Article text</p></article>
                <script>
                  const dataset = document.getElementById("article").dataset;
                  dataset.executed = "yes";
                  dataset.indexedDb = String(
                    typeof indexedDB === "object" && typeof IDBObjectStore === "function");
                  const globals = [
                    "__LOADER_ID__", "__LOADER_LABEL__", "__LOADER_URL__",
                    "__LOADER_KEEP_OPEN__", "__LOADER_TIMEOUT_MS__",
                    "__LOADER_IMAGE_ONLY__", "__LOAD_REMOTE_IMAGE__",
                    "__xagaCaptureImage", "__xagaCaptureOnTimeout", "__captureAndClose"
                  ];
                  dataset.captureVisible = String(globals.some(name => name in window) ||
                    Boolean(window.webkit?.messageHandlers?.xagaCapture));
                </script>"#
                .to_vec(),
            "text/html",
            None,
            None,
        );
        for (allowed, indexed_db_allowed) in [(false, false), (true, false), (true, true)] {
            let mut load = start_with_proxy(
                app,
                server,
                "publisher-scripts",
                15,
                ViewOptions {
                    purpose: article_loader::LoaderPurpose::Article,
                    max_redirects: fetch_client::DEFAULT_MAX_REDIRECTS,
                    easyprivacy_rules: None,
                    keep_open: allowed,
                    remote_images_allowed: true,
                    save_images: false,
                    is_favicon: false,
                    publisher_javascript_allowed: allowed,
                    indexed_db_allowed,
                },
                network_proxy::ProxyConfig::deny_all(),
            )
            .await;
            let capture = load.result.take().unwrap().await.unwrap().unwrap();
            assert!(capture.html.contains("<p>Article text</p>"));
            assert_eq!(capture.html.contains("data-executed=\"yes\""), allowed);
            if allowed {
                assert!(
                    capture
                        .html
                        .contains(&format!("data-indexed-db=\"{indexed_db_allowed}\""))
                );
                assert!(capture.html.contains("data-capture-visible=\"false\""));
                let window = app
                    .get_webview_window(&load.label)
                    .expect("visible loader remains open after capture");
                let (changed, mut changes) = tokio::sync::mpsc::unbounded_channel();
                let listener = app.listen("loader:page-loaded", move |event| {
                    let _ = changed.send(event.payload().to_owned());
                });
                window
                    .eval("history.pushState({}, '', '/publisher-changed-url')")
                    .unwrap();
                tokio::time::timeout(Duration::from_secs(5), async {
                    while let Some(payload) = changes.recv().await {
                        if payload.contains("/publisher-changed-url") {
                            return;
                        }
                    }
                    panic!("navigation listener closed");
                })
                .await
                .expect("publisher History navigation did not reach the app");
                app.unlisten(listener);
                window.close().unwrap();
            }
            assert_cleanup(app, &load).await;
        }

        let stalled = server.add_response(
            "/capture-deadline.png",
            Vec::new(),
            "image/png",
            Some(Arc::new(Gate::default())),
            None,
        );
        server.add_response(
            "/capture-deadline",
            br#"<!doctype html><p>available before load</p><img src="/capture-deadline.png">"#
                .to_vec(),
            "text/html",
            None,
            None,
        );
        let mut load =
            start_with_options(app, server, "capture-deadline", 5, true, false, false).await;
        until("the image request is stalled", || {
            stalled.seen.load(Ordering::SeqCst)
        })
        .await;
        let capture = load.result.take().unwrap().await.unwrap().unwrap();
        assert!(capture.html.contains("available before load"));
        assert_cleanup(app, &load).await;
        println!(
            "PASS: isolated capture, visible in-page navigation and close, and deadline snapshot"
        );
    }

    pub(super) async fn verify(app: tauri::AppHandle) {
        let server = Server::new().await;
        // Production's remote URL patterns cover default ports. Grant only
        // this fixture's random local origin the existing loader callbacks.
        app.add_capability(
            tauri::ipc::CapabilityBuilder::new("lifecycle-fixture")
                .window("loader-*")
                .local(false)
                .remote(format!("http://localhost:{}/*", server.address.port()))
                .permission("allow-loader-callbacks"),
        )
        .unwrap();
        if let Ok(endpoint) = std::env::var("XAGA_LOADER_ROUTING_DESTINATION") {
            let endpoint = endpoint.parse().unwrap();
            for keep_open in [false, true] {
                for child_frame in [false, true] {
                    verify_reachable_redirect(&app, &server, endpoint, keep_open, child_frame)
                        .await;
                }
            }
            return;
        }
        if std::env::var_os("XAGA_LOADER_RESOURCE_BOUNDS_ONLY").is_some() {
            verify_image_document_bounds(&app, &server).await;
            verify_stalled_resources(&app, &server).await;
            return;
        }
        verify_redirect_cap(&app, &server).await;
        if std::env::var_os("XAGA_LOADER_REDIRECTS_ONLY").is_some() {
            return;
        }
        verify_capture_isolation(&app, &server).await;
        verify_proxy_redirect_refusal(&server).await;
        verify_rule_attachment(&app, &server).await;
        verify_easyprivacy_navigation_redirects(&app, &server).await;
        verify_rule_preparation_failure(&app, &server).await;
        if std::env::var_os("XAGA_LOADER_EASYPRIVACY_ONLY").is_some() {
            return;
        }
        let baseline = list_staging_directories();
        let origin = format!("http://localhost:{}", server.address.port());
        let pdf = pdf_fixture::pdf_fixture();
        for (route, destination, bytes) in [
            ("redirected-pdf", "/paper", pdf.clone()),
            (
                "redirected-invalid-pdf",
                "/invalid-paper",
                b"not a PDF".to_vec(),
            ),
        ] {
            let redirect = server.add_redirect(&format!("/{route}"), destination);
            let ready = Arc::new(Gate::default());
            let resource = server.add_response(
                destination,
                bytes,
                "application/pdf",
                Some(ready.clone()),
                None,
            );
            let mut load = start(&app, &server, route, 15).await;
            ready.release();
            let capture = load.result.take().unwrap().await.unwrap().unwrap();
            if route == "redirected-pdf" {
                assert_eq!(capture.pdf_bytes.as_deref(), Some(pdf.as_slice()));
                assert!(capture.download_error.is_none());
            } else {
                assert!(capture.pdf_bytes.is_none());
                assert!(capture.download_error.is_some());
            }
            assert_eq!(redirect.requests.load(Ordering::SeqCst), 1);
            assert_eq!(resource.requests.load(Ordering::SeqCst), 1);
            let report = serde_json::to_value(load.attempt.get_diagnostic()).unwrap();
            assert!(report["events"].as_array().unwrap().iter().any(|event| {
                event["step"] == "download_requested"
                    && event["download"]["sourceUrl"] == format!("{origin}/{route}")
                    && event["download"]["downloadUrl"] == format!("{origin}{destination}")
            }));
            assert_cleanup(&app, &load).await;
            until("PDF staging removed", || {
                list_staging_directories() == baseline
            })
            .await;
            println!("PASS: {route} reaches the production PDF consumer and releases staging");
        }
        let icon = server.add_article("favicon-destination", None, None, None, true);
        let icon_redirect = server.add_redirect("/redirected-favicon", "/favicon-destination/icon");
        let mut load = start_favicon(&app, &server, "redirected-favicon", 15).await;
        assert!(load.result.take().unwrap().await.unwrap().is_ok());
        assert_eq!(icon_redirect.requests.load(Ordering::SeqCst), 1);
        assert_eq!(icon.requests.load(Ordering::SeqCst), 1);
        assert_cleanup(&app, &load).await;
        until("favicon staging removed", || {
            list_staging_directories() == baseline
        })
        .await;
        println!("PASS: redirected favicon is available");

        for (name, rejected, mime) in [
            ("favicon-fallback-pdf", pdf.clone(), "application/pdf"),
            (
                "favicon-fallback-image",
                b"invalid image".to_vec(),
                "image/png",
            ),
        ] {
            server.add_response(
                &format!("/{name}"),
                format!(
                    r#"<!doctype html><title>Favicon retry</title>
                       <link rel="icon" sizes="32x32" href="/favicon-destination/icon">
                       <link rel="icon" sizes="32x32" href="/{name}/rejected">
                       <article>original article HTML</article>"#
                )
                .into_bytes(),
                "text/html",
                None,
                None,
            );
            let failed =
                server.add_response(&format!("/{name}/rejected"), rejected, mime, None, None);
            let mut load = start(&app, &server, name, 15).await;
            let capture = load.result.take().unwrap().await.unwrap().unwrap();
            assert!(capture.html.contains("original article HTML"));
            assert_eq!(
                capture.favicon_candidates,
                [
                    format!("{origin}/{name}/rejected"),
                    format!("{origin}/favicon-destination/icon"),
                ]
            );
            assert_eq!(
                failed.requests.load(Ordering::SeqCst),
                0,
                "{name}: the article load requested an icon"
            );
            assert_cleanup(&app, &load).await;
            let mut load = start_favicon(&app, &server, &format!("{name}/rejected"), 15).await;
            assert!(load.result.take().unwrap().await.unwrap().is_err());
            assert!(
                failed.requests.load(Ordering::SeqCst) > 0,
                "{name} did not request the rejected candidate: {}",
                serde_json::to_value(load.attempt.get_diagnostic()).unwrap()
            );
            assert_cleanup(&app, &load).await;
            println!("PASS: {name} is rejected without its bytes reaching the article");
        }

        let refusal = server.add_redirect(
            "/refused-favicon",
            "https://routing-refusal.example.invalid/icon.png",
        );
        let mut load = start_favicon(&app, &server, "refused-favicon", 7).await;
        assert!(load.result.take().unwrap().await.unwrap().is_err());
        let report = serde_json::to_value(load.attempt.get_diagnostic()).unwrap();
        assert_eq!(
            refusal.requests.load(Ordering::SeqCst),
            1,
            "favicon was not requested: {report}"
        );
        assert!(
            report["events"].as_array().unwrap().iter().any(|event| {
                event["source"] == "proxy"
                    && event["code"] == "proxy:blocked"
                    && event["detail"].as_str().is_some_and(|detail| {
                        detail.contains("destination=routing-refusal.example.invalid:443")
                    })
            }),
            "missing refusal diagnostics: {report}"
        );
        assert_cleanup(&app, &load).await;
        until("refused favicon releases staging", || {
            list_staging_directories() == baseline
        })
        .await;
        println!("PASS: refused favicon redirect releases the production loader");

        for stage in ["before-capture", "before-icon", "during-download"] {
            let gate = Arc::new(Gate::default());
            let icon = server.add_article(
                stage,
                (stage == "before-capture").then(|| gate.clone()),
                (stage == "before-icon").then(|| gate.clone()),
                (stage == "during-download").then(|| gate.clone()),
                true,
            );
            let mut load = if stage == "before-capture" {
                start(&app, &server, stage, 20).await
            } else {
                start_favicon(&app, &server, &format!("{stage}/icon"), 20).await
            };
            until(stage, || {
                let pending = app.state::<article_loader::PendingRequests>();
                let map = pending.lock().unwrap();
                map.values().any(|r| {
                    r.attempt.get_id() == load.attempt.get_id()
                        && match stage {
                            "before-capture" => server.responses.lock().unwrap()
                                [&format!("/{stage}")]
                                .seen
                                .load(Ordering::SeqCst),
                            "before-icon" => icon.seen.load(Ordering::SeqCst),
                            _ => {
                                r.download_active
                                    && list_staging_directories().len() > baseline.len()
                            }
                        }
                })
            })
            .await;
            let survivor_name = format!("survivor-{stage}");
            server.add_article(&survivor_name, None, None, None, true);
            let mut survivor = start(&app, &server, &survivor_name, 15).await;
            let survivor_icon = format!("{survivor_name}/icon");
            let mut icon_survivor = start_favicon(&app, &server, &survivor_icon, 15).await;
            cancel(&app, &load).await;
            gate.release();
            // A cancelled capture must not be delivered as a successful load.
            assert!(load.result.take().unwrap().await.unwrap().is_err());
            assert_cleanup(&app, &load).await;
            let capture = survivor
                .result
                .take()
                .unwrap()
                .await
                .unwrap()
                .unwrap_or_else(|error| {
                    panic!(
                        "{error}; diagnostics: {}",
                        serde_json::to_string(&survivor.attempt.get_diagnostic()).unwrap()
                    )
                });
            assert!(capture.html.contains(&format!("article-{survivor_name}")));
            assert!(!survivor.attempt.is_cancelled());
            assert_cleanup(&app, &survivor).await;
            assert!(icon_survivor.result.take().unwrap().await.unwrap().is_ok());
            assert_cleanup(&app, &icon_survivor).await;
            until("cancelled staging removed", || {
                list_staging_directories() == baseline
            })
            .await;
            println!("PASS: cancellation {stage}");
        }

        // Exercise actual WebKit responsive selection through production HTML delivery.
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(2, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let selected = server.add_response(
            "/responsive-selected.png",
            png.into_inner(),
            "image/png",
            None,
            None,
        );
        server.add_response("/responsive", br#"<!doctype html><title>Responsive images</title>
          <article><p>Responsive image selection</p>
          <img srcset="/responsive-selected.png 1x" alt="srcset only" title="selected image">
          <picture><source srcset="/responsive-selected.png"><img src="/fallback.png" alt="picture fallback"></picture>
          <picture><source srcset="/responsive-selected.png"><img alt="picture only"></picture>
          </article>"#.to_vec(), "text/html", None, None);
        for enabled in [false, true] {
            let before = selected.requests.load(Ordering::SeqCst);
            let mut load =
                start_with_options(&app, &server, "responsive", 15, true, enabled, false).await;
            let capture = load.result.take().unwrap().await.unwrap().unwrap();
            let marker = format!("data-xaga-selected-src=\"{origin}/responsive-selected.png\"");
            if !enabled {
                assert_eq!(
                    capture.html.matches(&marker).count(),
                    3,
                    "responsive selections missing: {}",
                    capture.html
                );
            }
            assert!(capture.html.contains("title=\"selected image\""));
            assert_eq!(
                capture.html.matches("data-xaga-url=").count(),
                if enabled { 3 } else { 0 }
            );
            let requests = selected.requests.load(Ordering::SeqCst) - before;
            if enabled {
                assert!(
                    requests >= 4,
                    "expected browser load and three capture fetches"
                );
                let captured = format!("data-xaga-url=\"{origin}/responsive-selected.png\"");
                assert_eq!(capture.html.matches(&captured).count(), 3);
            } else {
                // Snapshotting must not trigger an additional resource load.
                assert_eq!(requests, 1);
            }
            assert_cleanup(&app, &load).await;
            println!("PASS: responsive URLs retained with image capture enabled={enabled}");
        }
        let element =
            server.add_response("/blocked-element.png", Vec::new(), "image/png", None, None);
        let css = server.add_response("/blocked-css.png", Vec::new(), "image/png", None, None);
        let icon = server.add_response("/blocked-icon.png", Vec::new(), "image/png", None, None);
        let fallback = server.add_response("/favicon.ico", Vec::new(), "image/x-icon", None, None);
        for (name, icon_link) in [
            (
                "blocked-explicit-icon",
                "<link rel=icon href=/blocked-icon.png>",
            ),
            ("blocked-fallback-icon", ""),
        ] {
            server.add_response(
                &format!("/{name}"),
                format!("<!doctype html>{icon_link}<style>p {{ background-image: url(/blocked-css.png) }}</style><p>Article text</p><img src=/blocked-element.png>").into_bytes(),
                "text/html", None, None,
            );
            let mut load = start_with_options(&app, &server, name, 15, false, false, false).await;
            let capture = load.result.take().unwrap().await.unwrap().unwrap();
            assert!(capture.html.contains("<p>Article text</p>"));
            assert!(capture.favicon_candidates.is_empty());
            assert_cleanup(&app, &load).await;
        }
        for resource in [&element, &css, &icon, &fallback] {
            assert_eq!(resource.requests.load(Ordering::SeqCst), 0);
        }
        let mut load = start_with_options(
            &app,
            &server,
            "blocked-explicit-icon",
            15,
            true,
            false,
            false,
        )
        .await;
        let capture = load.result.take().unwrap().await.unwrap().unwrap();
        assert!(element.requests.load(Ordering::SeqCst) > 0);
        assert!(css.requests.load(Ordering::SeqCst) > 0);
        assert!(capture.favicon_candidates.is_empty());
        let diagnostic = serde_json::to_value(load.attempt.get_diagnostic()).unwrap();
        assert!(
            diagnostic["events"]
                .as_array()
                .unwrap()
                .iter()
                .all(|event| event["step"] != "favicon")
        );
        assert_cleanup(&app, &load).await;
        // Finish the responsive and image-policy checks before introducing
        // stalled resource responses in this WebKit process.
        verify_image_document_bounds(&app, &server).await;
        verify_stalled_resources(&app, &server).await;
        until("all loader windows closed", || {
            app.webview_windows().is_empty()
        })
        .await;
        assert!(
            app.state::<article_loader::PendingRequests>()
                .lock()
                .unwrap()
                .is_empty()
        );
        until("all staging removed", || {
            list_staging_directories() == baseline
        })
        .await;
    }
}

#[cfg(target_os = "macos")]
fn main() {
    let passed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let completed = passed.clone();
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    let handler: Box<tauri::ipc::InvokeHandler<tauri::Wry>> = Box::new(tauri::generate_handler![
        article_processor::read_processor_capture,
        article_processor::receive_processed_article,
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
            if !article_loader_bridge::authorizes(&invoke.message) {
                invoke.resolver.reject(error::AppError::Unauthorized);
                return true;
            }
            handler(invoke)
        })
        .setup(move |app| {
            let app = app.handle().clone();
            let watchdog = app.clone();
            tauri::async_runtime::spawn(async move {
                // Blocked top-level navigation and favicon cases can consume
                // their individual loader deadlines before the lifecycle cases run.
                tokio::time::sleep(std::time::Duration::from_secs(150)).await;
                eprintln!("FAIL: loader lifecycle suite timed out");
                watchdog.exit(1);
            });
            tauri::async_runtime::spawn(async move {
                let result = tauri::async_runtime::spawn(lifecycle::verify(app.clone())).await;
                if let Err(error) = &result {
                    eprintln!("FAIL: {error}");
                }
                completed.store(result.is_ok(), std::sync::atomic::Ordering::SeqCst);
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
    assert!(
        passed.load(std::sync::atomic::Ordering::SeqCst),
        "lifecycle verification did not complete"
    );
}
