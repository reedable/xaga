use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::oneshot;

use crate::article_diagnostics::{ArticleDiagnosticOutcome, ArticleLoadAttempt};
use crate::loader_redirects::{RedirectCap, TOO_MANY_REDIRECTS, TOO_MANY_REDIRECTS_CODE};

/// What one loader window captured. A struct rather than a tuple because the
/// loader is the only context permitted to fetch remote content: anything the
/// app must not fetch later has to travel back on this payload. The favicon
/// bytes ride here alongside the page HTML for exactly that reason.
#[derive(Debug, Default)]
pub struct LoaderCapture {
    pub(crate) model_file: Option<crate::resource_download::StagedFile>,
    pub pdf_bytes: Option<Vec<u8>>,
    pub image_data: Option<String>,
    pub download_error: Option<String>,
    pub mime_type: String,
    pub html: String,
    /// The URL the loader resolved the favicon from, if it found one.
    pub favicon: Option<String>,
    /// That favicon's bytes as a `data:` URI, if the fetch succeeded.
    pub favicon_data: Option<String>,
    pub(crate) favicon_candidates: Vec<String>,
    /// Set for a visible article load, whose window can still load the article
    /// after a page that has none, such as a bot check.
    pub(crate) next: Option<NextCapture>,
}

/// Waits for the capture after the one that carries it. Dropping it ends the wait,
/// so later pages in the window have no request to complete.
pub(crate) struct NextCapture {
    pending: PendingRequests,
    id: String,
    rx: oneshot::Receiver<LoaderCapture>,
    registered: bool,
}

impl std::fmt::Debug for NextCapture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NextCapture").field("id", &self.id).finish()
    }
}

impl Drop for NextCapture {
    fn drop(&mut self) {
        if self.registered {
            self.pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&self.id);
        }
    }
}

impl NextCapture {
    /// Returns `None` if the window closes, the load is cancelled, or the
    /// deadline passes without a usable snapshot.
    pub(crate) async fn receive(
        mut self,
        app: &AppHandle,
        deadline: tokio::time::Instant,
        attempt: &ArticleLoadAttempt,
    ) -> Option<LoaderCapture> {
        attempt.add_event(
            "native",
            "capture_wait",
            ArticleDiagnosticOutcome::Started,
            "",
            "captured page has no article; waiting for the window to load another page",
        );
        let mut result = tokio::time::timeout_at(deadline, &mut self.rx).await;
        if result.is_err() {
            attempt.add_failed_event(
                "capture_wait",
                "article:timeout",
                "capture deadline expired; attempting immediate snapshot of available content",
            );
            let window = app.get_webview_window(&format!("loader-{}", self.id))?;
            evaluate_capture_script(&window, "window.__xagaCaptureOnTimeout()").ok()?;
            result = tokio::time::timeout(std::time::Duration::from_secs(1), &mut self.rx).await;
        }
        let capture = result.ok()?.ok()?;
        // Delivery replaced this request with the one that `capture.next` owns.
        self.registered = false;
        attempt.add_succeeded_event("capture");
        Some(capture)
    }
}

/// Native purpose chooses the consumer, independently of page-reported MIME.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoaderPurpose {
    Article,
    Image,
    Model(xaga_core::embeddings::model::ModelFile),
}

/// One in-flight loader request.
pub struct PendingRequest {
    /// Delivers the finished capture back to `load_via_webview`.
    pub tx: oneshot::Sender<LoaderCapture>,
    pub keep_open: bool,
    pub(crate) acquire_images: bool,
    pub purpose: LoaderPurpose,
    pub attempt: ArticleLoadAttempt,
    pub diagnostic_event_count: usize,
    pub download_active: bool,
    /// Set while the window is being navigated to the favicon to read its bytes:
    /// the article HTML is already captured and waiting here for the favicon to
    /// arrive (or fail) before the capture is completed. `None` at every other
    /// moment.
    pub partial: Option<LoaderCapture>,
    /// Native URL of the article whose HTML is already captured.
    pub(super) favicon_source: Option<tauri::Url>,
    /// Addresses of the article, set once a visible load has delivered a capture.
    /// Only a capture from one of them can complete this request: the user can
    /// browse elsewhere in the window.
    pub(crate) follow_up_pages: Option<Vec<String>>,
}

impl PendingRequest {
    pub(crate) fn accepts_page(&self, url: Option<&tauri::Url>, mime_type: &str) -> bool {
        self.follow_up_pages.as_ref().is_none_or(|pages| {
            mime_type != "application/pdf"
                && url.is_some_and(|url| {
                    pages
                        .iter()
                        .any(|page| crate::loader_identity::same_page(page, url.as_str()))
                })
        })
    }

    /// Delivers `capture` and leaves a request registered for the window's next
    /// page. Registering under the caller's lock leaves no gap in which that page
    /// could be captured without a request.
    pub(crate) fn deliver_and_await_next(
        mut self,
        mut capture: LoaderCapture,
        id: String,
        article_pages: Vec<String>,
        pending: &PendingRequests,
        mut map: std::sync::MutexGuard<'_, HashMap<String, PendingRequest>>,
    ) {
        let (tx, rx) = oneshot::channel();
        let delivery = std::mem::replace(&mut self.tx, tx);
        self.follow_up_pages.get_or_insert(article_pages);
        capture.next = Some(NextCapture {
            pending: pending.clone(),
            id: id.clone(),
            rx,
            registered: true,
        });
        map.insert(id, self);
        // An undelivered capture is dropped here, and its `next` takes the lock.
        drop(map);
        let _ = delivery.send(capture);
    }
}

pub type PendingRequests = Arc<Mutex<HashMap<String, PendingRequest>>>;

// A visible loader stays open after its load ends, with no pending request. That
// absence must still allow a fresh capture when the user closes it.
fn capture_on_close(request: Option<&PendingRequest>, closing: &AtomicBool) -> bool {
    !request.is_some_and(|request| request.download_active) && !closing.swap(true, Ordering::SeqCst)
}

#[cfg(test)]
#[path = "article_loader_close_tests.rs"]
mod close_tests;

/// Aborting model initialization drops the receiver as well as its native
/// loader. This guard also covers shutdown while waiting for headers or DNS.
struct ModelLoaderLifetime {
    app: AppHandle,
    pending: PendingRequests,
    downloads: crate::loader_download::LoaderDownloads,
    id: String,
    label: String,
}
impl Drop for ModelLoaderLifetime {
    fn drop(&mut self) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
        self.downloads.cancel();
        let app = self.app.clone();
        let id = self.id.clone();
        let label = self.label.clone();
        let _ = self.app.run_on_main_thread(move || {
            #[cfg(target_os = "macos")]
            crate::model_download_native::cancel(&id);
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.destroy();
            }
        });
    }
}

static REQUEST_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns true when WKWebsiteDataStore named identifiers are available.
///
/// Named data stores require macOS 14+, which is the app's minimum supported
/// version (`bundle.macOS.minimumSystemVersion`), so on macOS this is always
/// true; other platforms don't support them. This is now a compile-time
/// constant — no runtime version probe needed.
pub fn supports_named_data_stores() -> bool {
    cfg!(target_os = "macos")
}

/// Deterministically maps a registered domain to a 16-byte WKWebsiteDataStore identifier.
/// The versioned prefix ensures the namespace is unique to Xaga.
pub(crate) fn domain_store_id(domain: &str) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"xaga-domain-store-v1:");
    h.update(domain.as_bytes());
    h.finalize()[..16].try_into().unwrap()
}

/// Returns the allow-listed domain entry that matches `host`, or None.
/// An entry of "nytimes.com" matches both "nytimes.com" and "www.nytimes.com".
fn find_matching_domain<'a>(host: &str, allowed: &'a [String]) -> Option<&'a str> {
    allowed.iter().find_map(|domain| {
        if host == domain.as_str() || host.ends_with(&format!(".{domain}")) {
            Some(domain.as_str())
        } else {
            None
        }
    })
}

pub(super) type RuleList = (String, Box<dyn FnOnce() -> Result<String, String> + Send>);

pub(super) fn easyprivacy_rules(enabled: bool) -> Result<Option<RuleList>, String> {
    #[cfg(target_os = "macos")]
    if enabled {
        let root = xaga_core::fs::data_root().ok_or("Cannot determine EasyPrivacy directory")?;
        let snapshot = crate::easyprivacy::RuleSnapshot::read(&root)?;
        return Ok(Some((
            snapshot.identifier,
            Box::new(move || crate::easyprivacy_rules::compile(&snapshot.source)),
        )));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = enabled;
    Ok(None)
}

/// `max_redirects` limits the redirects before the first page starts loading,
/// in this load and in each favicon candidate it tries. `None` sets no limit;
/// only model downloads, which do not navigate the webview, use it.
pub async fn load_via_webview(
    app: &AppHandle,
    pending: &PendingRequests,
    url: &str,
    timeout_secs: u64,
    max_redirects: Option<u32>,
    keep_open: bool,
    purpose: LoaderPurpose,
    remote_images_allowed: bool,
    load_remote_image: bool,
    publisher_javascript_allowed: bool,
    indexed_db_allowed: bool,
    rules: Result<Option<RuleList>, String>,
    allowed_domains: &[String],
    named_stores_supported: bool,
    proxy: Arc<xaga_core::network_proxy::ScopedProxy>,
    attempt: ArticleLoadAttempt,
) -> Result<LoaderCapture, String> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
    let use_easyprivacy = matches!(&rules, Ok(Some(_)));
    let mut capture = load_one(
        app,
        pending,
        url,
        deadline,
        max_redirects,
        false,
        keep_open,
        purpose,
        remote_images_allowed,
        load_remote_image,
        publisher_javascript_allowed,
        indexed_db_allowed,
        rules,
        allowed_domains,
        named_stores_supported,
        proxy.clone(),
        attempt.clone(),
    )
    .await?;

    let candidates = std::mem::take(&mut capture.favicon_candidates);
    if candidates.len() <= 1 {
        return Ok(capture);
    }

    let mut candidates = candidates.into_iter().peekable();
    while let Some(candidate) = candidates.next() {
        if attempt.is_cancelled() || tokio::time::Instant::now() >= deadline {
            break;
        }
        let candidate_deadline = if candidates.peek().is_some() {
            let now = tokio::time::Instant::now();
            now + deadline.saturating_duration_since(now) / (candidates.len() as u32 + 1)
        } else {
            deadline
        };
        attempt.add_started_event("favicon");
        let resource = load_one(
            app,
            pending,
            &candidate,
            candidate_deadline,
            max_redirects,
            true,
            false,
            LoaderPurpose::Image,
            true,
            true,
            false,
            indexed_db_allowed,
            easyprivacy_rules(use_easyprivacy),
            &[],
            false,
            proxy.clone(),
            attempt.clone(),
        )
        .await;
        if let Some(data) = resource.ok().and_then(|resource| resource.image_data)
            && let Ok(Ok(Ok(data))) = tokio::time::timeout_at(
                deadline,
                tauri::async_runtime::spawn_blocking(move || {
                    crate::resource_download::prepare_favicon(data)
                }),
            )
            .await
        {
            capture.favicon = Some(candidate);
            capture.favicon_data = Some(data);
            attempt.add_succeeded_event("favicon");
            break;
        }
        attempt.add_event(
            "native",
            "favicon",
            ArticleDiagnosticOutcome::Warning,
            "article:favicon-unavailable",
            "favicon candidate did not return usable bytes",
        );
    }

    if attempt.is_cancelled() {
        return Err("load cancelled".into());
    }
    Ok(capture)
}

async fn load_one(
    app: &AppHandle,
    pending: &PendingRequests,
    url: &str,
    deadline: tokio::time::Instant,
    max_redirects: Option<u32>,
    favicon_retry: bool,
    keep_open: bool,
    purpose: LoaderPurpose,
    remote_images_allowed: bool,
    load_remote_image: bool,
    publisher_javascript_allowed: bool,
    indexed_db_allowed: bool,
    easyprivacy_rules: Result<Option<RuleList>, String>,
    allowed_domains: &[String],
    named_stores_supported: bool,
    proxy: Arc<xaga_core::network_proxy::ScopedProxy>,
    attempt: ArticleLoadAttempt,
) -> Result<LoaderCapture, String> {
    if attempt.is_cancelled() {
        return Err("load cancelled".into());
    }
    let is_model = matches!(purpose, LoaderPurpose::Model(_));
    if is_model {
        let parsed = url
            .parse::<tauri::Url>()
            .map_err(|error| error.to_string())?;
        tokio::time::timeout_at(deadline, proxy.validate_destination(&parsed))
            .await
            .map_err(|_| "model destination validation timed out")??;
    }
    attempt.add_started_event("url_validation");
    let parsed: tauri::Url = url.parse().map_err(|e| format!("invalid URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        if !favicon_retry {
            attempt.add_failed_event(
                "url_validation",
                "article:scheme",
                "only HTTP and HTTPS are accepted",
            );
        }
        return Err("refusing to load non-web URL scheme".into());
    }
    attempt.add_succeeded_event("url_validation");
    if purpose == LoaderPurpose::Article {
        attempt.add_event(
            "native",
            "image_capture",
            if load_remote_image {
                ArticleDiagnosticOutcome::Started
            } else {
                ArticleDiagnosticOutcome::Skipped
            },
            if load_remote_image {
                "image:enabled"
            } else {
                "image:disabled"
            },
            if load_remote_image {
                "additional article image capture enabled; awaiting page readiness"
            } else {
                "additional article image capture disabled by preference"
            },
        );
    }

    let id = REQUEST_COUNTER.fetch_add(1, Ordering::Relaxed).to_string();
    let label = format!("loader-{}", id);

    let (tx, rx) = oneshot::channel::<LoaderCapture>();

    pending.lock().map_err(|e| e.to_string())?.insert(
        id.clone(),
        PendingRequest {
            tx,
            keep_open,
            acquire_images: load_remote_image,
            purpose,
            attempt: attempt.clone(),
            diagnostic_event_count: 0,
            download_active: false,
            partial: None,
            favicon_source: None,
            follow_up_pages: None,
        },
    );

    // Prepend window globals so the static init script can reference them.
    // serde_json::to_string produces valid JSON string literals, preventing
    // any injection via special characters in the ID.
    let vars = format!(
        "window.__LOADER_ID__={id};window.__LOADER_KEEP_OPEN__={keep_open};window.__LOADER_TIMEOUT_MS__={timeout_ms};window.__LOADER_IMAGE_ONLY__={image_only};window.__LOAD_REMOTE_IMAGE__={load_remote_image};",
        id = serde_json::to_string(&id).unwrap_or_default(),
        keep_open = keep_open,
        image_only = purpose == LoaderPurpose::Image,
        load_remote_image = load_remote_image,
        timeout_ms = deadline
            .saturating_duration_since(tokio::time::Instant::now())
            .as_millis(),
    );

    let init_script = if is_model {
        String::new()
    } else {
        format!("{}\n{}", vars, include_str!("article_loader.js"))
    };

    let host = parsed.host_str().unwrap_or("");
    let matched = if is_model {
        None
    } else {
        find_matching_domain(host, allowed_domains)
    };
    let identifier = matched
        .filter(|_| named_stores_supported)
        .map(domain_store_id);

    // WKWebViewConfiguration must be created on the main thread and hardened
    // BEFORE WebView construction starts the first navigation.
    let build_app = app.clone();
    let build_label = label.clone();
    let (built_tx, built_rx) = oneshot::channel();
    attempt.add_started_event("webview_create");
    let redirect_cap = max_redirects.map(|max| Arc::new(RedirectCap::new(max)));
    let navigation_cap = redirect_cap.clone();
    let page_cap = redirect_cap.clone();
    let navigation_attempt = attempt.clone();
    let page_attempt = attempt.clone();
    let page_app = app.clone();
    let build_pending = pending.clone();
    let build_id = id.clone();
    let build_proxy = proxy.clone();
    let sessions = app
        .state::<crate::loader_identity::LoaderSessions>()
        .inner()
        .clone();
    let source_url = url.to_owned();
    let download_source_url = source_url.clone();
    let download_attempt = attempt.clone();
    let downloads =
        crate::loader_download::LoaderDownloads::new(pending.clone(), id.clone(), attempt.clone());
    let model_app = app.clone();
    let downloads = downloads
        .with_model_status(move |status| crate::startup::emit_embedding_status(&model_app, status));
    let _model_lifetime = is_model.then(|| ModelLoaderLifetime {
        app: app.clone(),
        pending: pending.clone(),
        downloads: downloads.clone(),
        id: id.clone(),
        label: label.clone(),
    });
    let download_handler = downloads.clone();
    let download_cleanup = downloads.clone();
    let build_attempt = attempt.clone();
    let native_downloads = downloads.clone();
    let native_url = url.to_owned();
    let native_proxy = proxy.clone();
    let native_id = id.clone();
    let build = move |configuration: Result<_, String>| {
        if build_attempt.is_cancelled() {
            build_pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&build_id);
            return;
        }
        // A timed-out scheduling request must not create an orphan webview.
        if !build_pending
            .lock()
            .map(|p| p.contains_key(&build_id))
            .unwrap_or(false)
        {
            return;
        }
        let result = (|| {
            let configuration = configuration?;
            let mut builder = WebviewWindowBuilder::new(
                &build_app,
                &build_label,
                WebviewUrl::External(if is_model {
                    "about:blank".parse().unwrap()
                } else {
                    parsed
                }),
            )
            .on_download(move |webview, event| {
                use tauri::webview::DownloadEvent;
                let (requested, url, destination, success, accepted) = match event {
                    DownloadEvent::Requested { url, destination } => {
                        let result = download_handler.request(url.as_str());
                        let accepted = match result {
                            Ok(path) => {
                                *destination = path;
                                true
                            }
                            Err(reason) => {
                                download_handler.rejected(reason);
                                false
                            }
                        };
                        (
                            true,
                            url,
                            Some(destination.to_string_lossy().into_owned()),
                            None,
                            accepted,
                        )
                    }
                    DownloadEvent::Finished { url, path, success } => {
                        download_handler.finish(url.as_str(), success);
                        (
                            false,
                            url,
                            path.map(|p| p.to_string_lossy().into_owned()),
                            Some(success),
                            false,
                        )
                    }
                    _ => return false,
                };
                download_attempt.record_download(
                    requested,
                    accepted,
                    crate::article_diagnostics::DownloadDiagnostic::from_download(
                        &webview,
                        &download_source_url,
                        &url,
                        destination,
                        success,
                    ),
                );
                accepted
            })
            .on_navigation(move |_| {
                if navigation_cap
                    .as_ref()
                    .is_some_and(|cap| !cap.allows_navigation())
                {
                    return false;
                }
                navigation_attempt.add_event(
                    "native",
                    "navigation",
                    ArticleDiagnosticOutcome::Started,
                    "",
                    "navigation requested; not a verified redirect hop",
                );
                true
            })
            .on_page_load(move |window, payload| {
                if let Some(cap) = &page_cap {
                    cap.stop_counting();
                }
                if keep_open && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                    // A finished page can change what Back and Forward reach.
                    crate::history_navigation::refresh(&page_app);
                }
                if !is_model && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                    let url = serde_json::to_string(payload.url().as_str()).unwrap_or_default();
                    let _ = evaluate_capture_script(
                        &window,
                        &format!("window.__xagaPageFinished({url})"),
                    );
                }
                page_attempt.add_event(
                    "native",
                    "navigation",
                    match payload.event() {
                        tauri::webview::PageLoadEvent::Started => ArticleDiagnosticOutcome::Started,
                        tauri::webview::PageLoadEvent::Finished => {
                            ArticleDiagnosticOutcome::Succeeded
                        }
                    },
                    "",
                    &format!("{:?}", payload.event()),
                );
            })
            // Do not let remote content create unmanaged browser windows.
            .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);

            let proxy = xaga_core::network_proxy::proxy_url(build_proxy.port)
                .parse::<tauri::Url>()
                .map_err(|e| e.to_string())?;
            builder = builder.proxy_url(proxy);

            #[cfg(target_os = "macos")]
            {
                build_attempt.add_started_event("webview_policy");
                // On WebKit this controls publisher scripts and preserves user scripts.
                if !publisher_javascript_allowed {
                    builder = builder.disable_javascript();
                }
                if !is_model {
                    crate::article_loader_bridge::install(
                        &configuration,
                        build_app.clone(),
                        build_label.clone(),
                        &init_script,
                    )?;
                }
                builder = builder.with_webview_configuration(configuration);
                build_attempt.add_succeeded_event("webview_policy");
            }
            #[cfg(not(target_os = "macos"))]
            {
                // Other webview engines have different JavaScript controls.
                let _ = (
                    configuration,
                    publisher_javascript_allowed,
                    indexed_db_allowed,
                );
                builder = builder.initialization_script(&init_script);
                builder = match identifier {
                    Some(id) => builder.data_store_identifier(id),
                    None => builder.incognito(true),
                };
            }

            builder = if keep_open {
                builder
                    .visible(true)
                    .inner_size(1200.0, 900.0)
                    .position(100.0, 100.0)
            } else {
                // Building a focused window brings Xaga to the front, even when it is hidden.
                builder
                    .visible(false)
                    .focused(false)
                    .position(-10000.0, -10000.0)
            };
            build_attempt.add_started_event("webview_create");
            let window = builder.build().map_err(|e| e.to_string())?;
            sessions.register(build_label.clone(), source_url);
            // Keep the dedicated proxy alive until the native window is destroyed.
            let lifetime = Arc::new(Mutex::new(Some(build_proxy)));
            let destroyed_native_id = native_id.clone();
            let destroyed_app = build_app.clone();
            window.on_window_event(move |event| {
                if matches!(event, tauri::WindowEvent::Destroyed) {
                    lifetime.lock().unwrap_or_else(|e| e.into_inner()).take();
                    sessions.remove(&build_label);
                    #[cfg(target_os = "macos")]
                    if is_model {
                        crate::model_download_native::cancel(&destroyed_native_id);
                    }
                    download_cleanup.cancel();
                    if identifier.is_some() {
                        // The website can have been removed while this window used its data.
                        crate::website_data_policy::remove_unkept(&destroyed_app);
                    }
                    build_pending
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&build_id);
                }
            });
            if is_model {
                #[cfg(target_os = "macos")]
                crate::model_download_native::start(
                    &window,
                    native_id.clone(),
                    native_url,
                    native_downloads,
                    native_proxy,
                )?;
                #[cfg(not(target_os = "macos"))]
                return Err("WebKit model downloads are unavailable on this platform".into());
            }
            Ok(window)
        })();
        if let Err(Ok(window)) = built_tx.send(result) {
            // The deadline may expire while native construction is running.
            let _ = window.destroy();
        }
    };
    let scheduled = app.run_on_main_thread(move || {
        let easyprivacy_rules = match easyprivacy_rules {
            Ok(rules) => rules,
            Err(error) => return build(Err(error)),
        };
        #[cfg(target_os = "macos")]
        crate::loader_image_policy::configure_article_loader(
            identifier,
            remote_images_allowed,
            indexed_db_allowed || is_model,
            easyprivacy_rules,
            build,
        );
        #[cfg(not(target_os = "macos"))]
        build(if easyprivacy_rules.is_some() {
            Err("EasyPrivacy filtering is unavailable".into())
        } else if remote_images_allowed {
            Ok(())
        } else {
            Err("remote image blocking is unavailable".into())
        });
    });
    let built = match scheduled {
        Ok(()) => match tokio::time::timeout_at(deadline, built_rx).await {
            Ok(result) => result.map_err(|e| e.to_string()).and_then(|r| r),
            Err(_) => Err("timed out creating loader webview".into()),
        },
        Err(error) => Err(error.to_string()),
    };
    let loader = match built {
        Ok(loader) => loader,
        Err(error) => {
            pending.lock().map_err(|e| e.to_string())?.remove(&id);
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.destroy();
            }
            if !favicon_retry {
                attempt.add_failed_event(
                    &attempt.get_last_step(),
                    "article:webview-create",
                    &error,
                );
            }
            return Err(error);
        }
    };

    attempt.add_succeeded_event("webview_create");
    attempt.add_started_event("capture_wait");

    let closing = Arc::new(AtomicBool::new(false));
    if keep_open {
        let _ = loader.show();
        let _ = loader.set_focus();
        // `closing` flips to true after the first close attempt so the second
        // CloseRequested (from w.close() in capture_and_close_loader) passes through.
        let closing = closing.clone();
        let close_handle = loader.clone();
        let close_pending = pending.clone();
        let close_id = id.clone();

        loader.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let capture = capture_on_close(
                    close_pending
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get(&close_id),
                    &closing,
                );
                if !capture {
                    return;
                }
                api.prevent_close();
                let _ = evaluate_capture_script(&close_handle, "window.__captureAndClose()");
            }
        });
    } else {
        // Hidden resource loaders stay hidden even if remote content requests focus.
        let loader_handle = loader.clone();

        loader.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Focused(true)) {
                let _ = loader_handle.hide();
            }
        });
    }

    // Keep the receiver alive after the deadline so a best-effort snapshot
    // can still complete the normal extraction pipeline.
    let mut rx = rx;
    let mut result = tokio::select! {
        result = tokio::time::timeout_at(deadline, &mut rx) => result,
        () = wait_for_refused_redirect(redirect_cap.as_deref()) => {
            pending.lock().map_err(|e| e.to_string())?.remove(&id);
            // WebKit leaves the window without a page, so there is nothing to capture.
            let _ = loader.destroy();
            downloads.cancel();
            if favicon_retry {
                attempt.add_event(
                    "native",
                    "favicon",
                    ArticleDiagnosticOutcome::Warning,
                    TOO_MANY_REDIRECTS_CODE,
                    "favicon candidate redirected more times than the setting allows",
                );
            } else {
                attempt.add_failed_event(
                    "navigation",
                    TOO_MANY_REDIRECTS_CODE,
                    "refused a redirect over the maximum redirects setting",
                );
            }
            return Err(TOO_MANY_REDIRECTS.into());
        }
    };
    if result.is_err() {
        let has_partial = pending
            .lock()
            .map_err(|e| e.to_string())?
            .get(&id)
            .is_some_and(|request| request.partial.is_some() || request.download_active);
        if !has_partial && !is_model && !favicon_retry {
            attempt.add_failed_event(
                "capture_wait",
                "article:timeout",
                "capture deadline expired; attempting immediate snapshot of available content",
            );
            if evaluate_capture_script(&loader, "window.__xagaCaptureOnTimeout()").is_ok() {
                result = tokio::time::timeout(std::time::Duration::from_secs(1), &mut rx).await;
            }
        }
    }

    // A capture with a `next` owns the request that is registered now.
    let request = if matches!(&result, Ok(Ok(capture)) if capture.next.is_some()) {
        None
    } else {
        pending.lock().map_err(|e| e.to_string())?.remove(&id)
    };
    let had_download = request
        .as_ref()
        .is_some_and(|request| request.download_active);
    if result.is_err() {
        if let Some(capture) = recover_favicon_timeout(request, &attempt) {
            result = Ok(Ok(capture));
        }
    }

    if !keep_open
        || had_download
        || matches!(&result, Ok(Ok(c)) if c.pdf_bytes.is_some() || c.download_error.is_some())
    {
        if let Some(w) = app.get_webview_window(&label) {
            // Download cleanup must close directly, even after removing the request.
            closing.store(true, Ordering::SeqCst);
            let _ = w.close();
        }
    }

    downloads.cancel();
    match result {
        Ok(Ok(capture)) => {
            attempt.add_succeeded_event("capture");
            Ok(capture)
        }
        Ok(Err(_)) => {
            if !favicon_retry {
                attempt.add_failed_event(
                    "capture_delivery",
                    "article:channel-closed",
                    "channel closed before HTML was received",
                );
            }
            Err("channel closed before HTML was received".into())
        }
        Err(_) => {
            if is_model {
                return Err("search model download timed out".into());
            }
            if favicon_retry {
                return Err("favicon candidate timed out".into());
            }
            let step = attempt.get_last_step();
            attempt.add_failed_event("capture_wait", "article:timeout", &format!("deadline expired waiting for HTML delivery; last observed milestone={step}; underlying browser cause unknown"));
            Err(format!(
                "timed out waiting for HTML delivery; last observed milestone={step}; underlying browser cause unknown"
            ))
        }
    }
}

async fn wait_for_refused_redirect(cap: Option<&RedirectCap>) {
    match cap {
        Some(cap) => cap.refused().await,
        None => std::future::pending().await,
    }
}

fn recover_favicon_timeout(
    request: Option<PendingRequest>,
    attempt: &ArticleLoadAttempt,
) -> Option<LoaderCapture> {
    let capture = request?.partial?;
    attempt.add_event(
        "native",
        "favicon",
        ArticleDiagnosticOutcome::Warning,
        "article:timeout",
        "article HTML received; favicon did not finish before deadline",
    );
    Some(capture)
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;
    use crate::article_diagnostics::ArticleDiagnostics;
    #[test]
    fn favicon_timeout_preserves_captured_article() {
        let attempt = ArticleDiagnostics::default().create_attempt("load");
        let (tx, _rx) = oneshot::channel();
        let request = PendingRequest {
            tx,
            keep_open: false,
            acquire_images: true,
            purpose: LoaderPurpose::Article,
            attempt: attempt.clone(),
            diagnostic_event_count: 0,
            download_active: false,
            partial: Some(LoaderCapture {
                html: "original article".into(),
                mime_type: "text/html".into(),
                ..Default::default()
            }),
            favicon_source: None,
            follow_up_pages: None,
        };
        let recovered = recover_favicon_timeout(Some(request), &attempt).unwrap();
        assert_eq!(recovered.html, "original article");
        assert!(!attempt.is_failure_recorded());
        let report = serde_json::to_value(attempt.get_diagnostic()).unwrap();
        assert_eq!(report["events"][0]["outcome"], "warning");
        assert_eq!(report["events"][0]["step"], "favicon");
        assert!(recover_favicon_timeout(None, &attempt).is_none());
    }
}

fn evaluate_capture_script(window: &tauri::WebviewWindow, script: &str) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    return crate::article_loader_bridge::evaluate(window, script);
    #[cfg(not(target_os = "macos"))]
    window.eval(script)
}
