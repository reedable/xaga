//! A load uses the site icon that the library already has, and never waits for one.
//! Drives the production load and save commands against a temporary library and a local
//! server; no account settings or user library are opened. Requires a macOS desktop session.
//! Run with `--features tauri/custom-protocol` and a built frontend.
#![allow(dead_code, unused_imports)]
include!("../src/lib.rs");

#[cfg(not(target_os = "macos"))]
fn main() {}

use xaga_core::library::LibraryLocation;
#[cfg(target_os = "macos")]
#[path = "support/resource_server.rs"]
mod resource_server;

#[cfg(target_os = "macos")]
#[path = "support/app_state.rs"]
mod app_state;

#[cfg(target_os = "macos")]
mod saved_favicon {
    use super::resource_server::{Gate, Response, Server};
    use super::*;
    use std::{
        path::{Path, PathBuf},
        sync::atomic::Ordering,
        time::{Duration, SystemTime},
    };
    use tauri::Listener;
    use xaga_core::{library_writer::LibraryWriter, persistence::articles, types::Article};

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    /// Shorter than the 10-second load timeout, which ends a load that waits for its icon.
    const WITHOUT_ICON: Duration = Duration::from_secs(6);
    type Check = Result<(), String>;

    fn check(met: bool, failure: impl Into<String>) -> Check {
        if met { Ok(()) } else { Err(failure.into()) }
    }

    fn png(shade: u8) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            8,
            8,
            image::Rgba([shade, 0, 0, 255]),
        ))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
        bytes.into_inner()
    }

    struct Fixture {
        app: tauri::AppHandle,
        server: Server,
        library: PathBuf,
        /// IDs from the `favicon:changed` events, in order.
        changed: Arc<Mutex<Vec<String>>>,
    }

    impl Fixture {
        fn page(&self, path: &str, icons: &[&str]) {
            let links: String = icons
                .iter()
                .map(|icon| format!("<link rel=\"icon\" href=\"{icon}\">"))
                .collect();
            let text = "<p>Article text that is long enough to extract.</p>".repeat(20);
            let html =
                format!("<!doctype html><title>{path}</title>{links}<article>{text}</article>");
            self.server
                .add_response(path, html.into_bytes(), "text/html", None, None);
        }

        fn icon(&self, path: &str, shade: u8, gate: Option<Arc<Gate>>) -> Arc<Response> {
            self.server
                .add_response(path, png(shade), "image/png", gate, None)
        }

        async fn load(&self, path: &str) -> Result<serde_json::Value, String> {
            let url = format!("http://localhost:{}{path}", self.server.address.port());
            commands::articles::load_article(
                url,
                false,
                None,
                self.app.state(),
                self.app.state(),
                self.app.clone(),
                self.app.state(),
                self.app.state(),
            )
            .await
            .map(|result| serde_json::to_value(result).unwrap())
            .map_err(|error| error.to_string())
        }

        /// Loads and saves a page the way the reading pane does.
        async fn open(&self, path: &str) -> Result<Article, String> {
            let result = self.load(path).await?;
            let article = &result["article"];
            commands::articles::create_article(
                format!("http://localhost:{}{path}", self.server.address.port()),
                article["title"].as_str().unwrap().into(),
                None,
                None,
                None,
                article["favicon"].as_str().map(Into::into),
                article["markdown"].as_str().unwrap().into(),
                serde_json::from_value(article["imageData"].clone()).unwrap(),
                serde_json::from_value(result["faviconCandidates"].clone()).unwrap(),
                crate::library_switch::LibraryUse::start(&self.app.state()).unwrap(),
                self.app.state(),
                None,
                self.app.state(),
                self.app.clone(),
            )
            .await
            .map_err(|error| error.to_string())
        }

        async fn open_without_icon(&self, path: &str) -> Result<Article, String> {
            tokio::time::timeout(WITHOUT_ICON, self.open(path))
                .await
                .map_err(|_| "the article waited for its icon".to_string())?
        }

        /// Opens a page and returns the file of the icon that the library saved for it.
        async fn save_icon(&self, path: &str) -> Result<PathBuf, String> {
            let article = self.open(path).await?;
            self.saved_icon(&article.meta.id).await
        }

        async fn saved_icon(&self, id: &str) -> Result<PathBuf, String> {
            wait_for("the article has no saved icon", || async {
                let article = articles::read_article(&self.library, id).await.ok()?;
                let reference = article.favicon?;
                let file = self
                    .library
                    .join("metadata/favicons")
                    .join(reference.rsplit('/').next()?);
                file.is_file().then_some(file)
            })
            .await
        }

        fn changes(&self, id: &str) -> usize {
            let changed = self.changed.lock().unwrap();
            changed.iter().filter(|changed| *changed == id).count()
        }
    }

    async fn wait_for<T, F: Future<Output = Option<T>>>(
        failure: &str,
        mut poll: impl FnMut() -> F,
    ) -> Result<T, String> {
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                if let Some(value) = poll().await {
                    return value;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .map_err(|_| failure.to_string())
    }

    /// Long enough for a request that should not happen to reach the server.
    async fn let_requests_arrive() {
        tokio::time::sleep(Duration::from_secs(2)).await;
    }

    fn set_age(file: &Path, age: Duration) {
        std::fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(SystemTime::now() - age)
            .unwrap();
    }

    fn age(file: &Path) -> Duration {
        let modified = std::fs::metadata(file).unwrap().modified().unwrap();
        SystemTime::now()
            .duration_since(modified)
            .unwrap_or_default()
    }

    fn requests(response: &Response) -> usize {
        response.requests.load(Ordering::SeqCst)
    }

    async fn recent_icon_is_not_requested(f: &Fixture) -> Check {
        f.page("/recent/1", &["/recent/icon"]);
        f.page("/recent/2", &["/recent/icon"]);
        f.icon("/recent/icon", 10, None);
        let file = f.save_icon("/recent/1").await?;
        set_age(&file, DAY * 29);
        let again = f.icon("/recent/icon", 20, None);
        let article = f.open("/recent/2").await?;
        check(
            f.saved_icon(&article.meta.id).await? == file,
            "another icon was saved",
        )?;
        let_requests_arrive().await;
        check(
            requests(&again) == 0,
            format!("{} icon requests", requests(&again)),
        )
    }

    async fn recent_alternative_is_not_requested(f: &Fixture) -> Check {
        let icons = ["/choice/second", "/choice/first"];
        f.page("/choice/1", &icons);
        f.page("/choice/2", &icons);
        // The later declaration is preferred, but its address has no image.
        let missing = f.server.add_http_response(
            "/choice/first",
            b"missing".to_vec(),
            "text/plain",
            404,
            true,
            None,
            None,
        );
        let second = f.icon("/choice/second", 10, None);
        let file = f.save_icon("/choice/1").await?;
        let before = (requests(&missing), requests(&second));
        let article = f.open("/choice/2").await?;
        check(
            f.saved_icon(&article.meta.id).await? == file,
            "another icon was saved",
        )?;
        let_requests_arrive().await;
        let after = (requests(&missing), requests(&second));
        check(
            before == after,
            format!("icon requests went from {before:?} to {after:?}"),
        )
    }

    async fn old_icon_is_replaced_later(f: &Fixture) -> Check {
        f.page("/old/1", &["/old/icon"]);
        f.page("/old/2", &["/old/icon"]);
        f.icon("/old/icon", 10, None);
        let file = f.save_icon("/old/1").await?;
        let original = std::fs::read(&file).unwrap();
        set_age(&file, DAY * 31);
        let gate = Arc::new(Gate::default());
        let again = f.icon("/old/icon", 20, Some(gate.clone()));
        let article = f.open_without_icon("/old/2").await;
        let shown = article.as_ref().ok().and_then(|a| a.favicon.clone());
        wait_for("the old icon was not requested", || async {
            (requests(&again) > 0).then_some(())
        })
        .await?;
        let kept = std::fs::read(&file).unwrap() == original;
        let changes = article.as_ref().map_or(0, |a| f.changes(&a.meta.id));
        gate.release();
        let article = article?;
        check(
            shown.is_some(),
            "the article was saved without the old icon",
        )?;
        check(kept, "the old icon was gone before the new one arrived")?;
        wait_for("the icon was not replaced", || async {
            (std::fs::read(&file).ok()? != original).then_some(())
        })
        .await?;
        check(age(&file) < DAY, "the new icon still counts as old")?;
        wait_for("the app was not told about the new icon", || async {
            (f.changes(&article.meta.id) > changes).then_some(())
        })
        .await
    }

    async fn first_icon_arrives_later(f: &Fixture) -> Check {
        f.page("/first/1", &["/first/icon"]);
        let gate = Arc::new(Gate::default());
        f.icon("/first/icon", 10, Some(gate.clone()));
        let article = f.open_without_icon("/first/1").await;
        let changes = article.as_ref().map_or(0, |a| f.changes(&a.meta.id));
        gate.release();
        let article = article?;
        f.saved_icon(&article.meta.id).await?;
        wait_for("the app was not told about the icon", || async {
            (f.changes(&article.meta.id) > changes).then_some(())
        })
        .await
    }

    async fn articles_share_one_request(f: &Fixture) -> Check {
        f.page("/shared/1", &["/shared/icon"]);
        f.page("/shared/2", &["/shared/icon"]);
        let gate = Arc::new(Gate::default());
        let icon = f.icon("/shared/icon", 10, Some(gate.clone()));
        let (first, second) = tokio::join!(
            f.open_without_icon("/shared/1"),
            f.open_without_icon("/shared/2")
        );
        let_requests_arrive().await;
        let count = requests(&icon);
        gate.release();
        let (first, second) = (first?, second?);
        check(count == 1, format!("{count} icon requests"))?;
        let files = (
            f.saved_icon(&first.meta.id).await?,
            f.saved_icon(&second.meta.id).await?,
        );
        check(files.0 == files.1, "the articles have different icons")
    }

    async fn page_without_article_requests_no_icon(f: &Fixture) -> Check {
        f.server.add_response(
            "/empty/1",
            b"<!doctype html><link rel=\"icon\" href=\"/empty/icon\"><body></body>".to_vec(),
            "text/html",
            None,
            None,
        );
        let icon = f.icon("/empty/icon", 10, None);
        check(f.load("/empty/1").await.is_err(), "the page had an article")?;
        let_requests_arrive().await;
        check(
            requests(&icon) == 0,
            format!("{} icon requests", requests(&icon)),
        )
    }

    async fn unchanged_icon_counts_as_checked(f: &Fixture) -> Check {
        f.page("/same/1", &["/same/icon"]);
        f.page("/same/2", &["/same/icon"]);
        f.icon("/same/icon", 10, None);
        let file = f.save_icon("/same/1").await?;
        set_age(&file, DAY * 31);
        f.open("/same/2").await?;
        wait_for("the icon still counts as old", || async {
            (age(&file) < DAY).then_some(())
        })
        .await
    }

    async fn failed_request_keeps_the_icon(f: &Fixture) -> Check {
        f.page("/failed/1", &["/failed/icon"]);
        f.page("/failed/2", &["/failed/icon"]);
        f.icon("/failed/icon", 10, None);
        let file = f.save_icon("/failed/1").await?;
        let original = std::fs::read(&file).unwrap();
        set_age(&file, DAY * 31);
        let broken = f.server.add_response(
            "/failed/icon",
            b"not an image".to_vec(),
            "image/png",
            None,
            None,
        );
        let article = f.open("/failed/2").await?;
        wait_for("the old icon was not requested", || async {
            (requests(&broken) > 0).then_some(())
        })
        .await?;
        let_requests_arrive().await;
        check(
            std::fs::read(&file).unwrap() == original,
            "the saved icon changed",
        )?;
        check(
            f.saved_icon(&article.meta.id).await? == file,
            "another icon was saved",
        )
    }

    async fn setting_off_requests_no_icon(f: &Fixture) -> Check {
        f.page("/off/1", &["/off/icon"]);
        let icon = f.icon("/off/icon", 10, None);
        *f.app.state::<AppState>().load_remote_image.write().unwrap() = false;
        let opened = f.open("/off/1").await;
        let_requests_arrive().await;
        *f.app.state::<AppState>().load_remote_image.write().unwrap() = true;
        opened?;
        check(
            requests(&icon) == 0,
            format!("{} icon requests", requests(&icon)),
        )
    }

    pub(super) async fn verify(app: tauri::AppHandle) -> bool {
        let server = Server::new().await;
        app.add_capability(
            tauri::ipc::CapabilityBuilder::new("saved-favicon-fixture")
                .window("loader-*")
                .local(false)
                .remote(format!("http://localhost:{}/*", server.address.port()))
                .permission("allow-loader-callbacks"),
        )
        .unwrap();
        app.manage(
            network_proxy::ProxyConfig::deny_all()
                .with_local_endpoint("localhost".into(), server.address)
                .unwrap(),
        );
        let location = app.state::<AppState>().library_location();
        let library = location.root().to_owned();
        let writer = LibraryWriter::start(
            location.clone(),
            xaga_core::library::acquire_lock(&location).unwrap(),
        );
        app.state::<AppState>().library.write().unwrap().writer = Some(writer);
        let changed = Arc::new(Mutex::new(Vec::new()));
        let events = changed.clone();
        app.listen_any("favicon:changed", move |event| {
            let article: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
            let id = article["id"].as_str().unwrap().to_string();
            events.lock().unwrap().push(id);
        });
        let f = Fixture {
            app,
            server,
            library,
            changed,
        };

        let (recent, alternative, old, first, shared, empty, same, failed) = tokio::join!(
            recent_icon_is_not_requested(&f),
            recent_alternative_is_not_requested(&f),
            old_icon_is_replaced_later(&f),
            first_icon_arrives_later(&f),
            articles_share_one_request(&f),
            page_without_article_requests_no_icon(&f),
            unchanged_icon_counts_as_checked(&f),
            failed_request_keeps_the_icon(&f),
        );
        // This one changes a setting that the others read.
        let off = setting_off_requests_no_icon(&f).await;

        let mut passed = true;
        for (name, result) in [
            ("NEW a recent saved icon is not requested", recent),
            (
                "NEW a recent saved alternative icon is not requested",
                alternative,
            ),
            ("NEW an old icon is shown, then replaced", old),
            ("NEW a first icon arrives after its article", first),
            ("NEW articles share one icon request", shared),
            ("NEW a page without an article requests no icon", empty),
            ("NEW a failed request keeps the saved icon", failed),
            ("PROTECT an unchanged icon counts as checked", same),
            (
                "PROTECT no icon is requested when saving images is off",
                off,
            ),
        ] {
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

    if tauri::is_dev() {
        eprintln!("Run this test with --features tauri/custom-protocol and a built frontend.");
        return;
    }
    let library = tempfile::tempdir().unwrap();
    let passed = Arc::new(AtomicBool::new(false));
    let completed = passed.clone();
    let mut context = app_context();
    context.config_mut().app.windows.clear();
    let handler: Box<tauri::ipc::InvokeHandler<tauri::Wry>> = Box::new(tauri::generate_handler![
        article_processor::read_processor_capture,
        article_processor::receive_processed_article,
        commands::loader_capture::receive_html,
        commands::loader_capture::receive_image,
        commands::loader_capture::add_loader_diagnostic_event,
        commands::loader_capture::loader_will_unload,
        commands::loader_capture::loader_page_loaded,
    ]);
    tauri::Builder::default()
        .plugin(desktop::window_address::plugin())
        .manage(app_state::test_state(library.path().to_path_buf()))
        .manage(article_loader::PendingRequests::default())
        .manage(commands::articles::FaviconRequests::default())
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
                eprintln!("FAIL: saved favicon watchdog");
                watchdog.exit(1);
            });
            tauri::async_runtime::spawn(async move {
                let verify = tauri::async_runtime::spawn(saved_favicon::verify(app.clone()));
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
