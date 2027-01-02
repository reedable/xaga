use super::*;

fn select_library_path(default: PathBuf, configured: Option<&str>) -> std::io::Result<PathBuf> {
    if let Some(path) = configured {
        return Ok(PathBuf::from(path));
    }
    std::fs::create_dir_all(&default)?;
    Ok(default)
}

/// The path of the copied library that the user last opened, if it is still there. iOS
/// moves the app's folder, so the name is saved instead of the path.
#[cfg(any(mobile, test))]
fn copied_library(default: &Path, name: &str) -> Option<String> {
    let path = crate::library_switch::copied_library_path(default.parent()?, name)?;
    path.is_dir().then(|| path.to_string_lossy().into_owned())
}

pub(super) fn library_document_indexing(path: &Path) -> bool {
    xaga_core::library::LibraryManifest::read(path)
        .ok()
        .flatten()
        .is_none_or(|manifest| manifest.document_indexing())
}

#[cfg(test)]
#[path = "startup_first_launch_tests.rs"]
mod first_launch_tests;

#[cfg(test)]
mod library_path_tests {
    use super::*;
    use xaga_core::library::{self, LibraryLocation, LibraryManifest, LibraryVersion};

    #[test]
    fn first_launch_initializes_a_missing_default_library() {
        let directory = tempfile::tempdir().unwrap();
        let default = directory.path().join("xaga");
        assert!(!default.exists());

        let path = select_library_path(default.clone(), None).unwrap();
        assert_eq!(path, default);
        let version = LibraryVersion::new(0, 18);
        let _lock = library::open(&LibraryLocation::local(&path), version)
            .unwrap()
            .unwrap();
        let manifest = LibraryManifest::read(&path).unwrap().unwrap();
        assert!(manifest.matches_version(version));
    }

    #[test]
    fn a_missing_configured_library_is_not_created_at_startup() {
        let directory = tempfile::tempdir().unwrap();
        let default = directory.path().join("xaga");
        let configured = directory.path().join("configured");

        let path =
            select_library_path(default.clone(), Some(configured.to_str().unwrap())).unwrap();
        assert_eq!(path, configured);
        assert!(!path.exists());
        assert!(!default.exists());
    }

    #[test]
    fn a_copied_library_is_found_by_name_while_it_exists() {
        let folder = tempfile::tempdir().unwrap();
        let default = folder.path().join("xaga");
        std::fs::create_dir(folder.path().join("sample")).unwrap();
        assert_eq!(
            copied_library(&default, "sample").map(PathBuf::from),
            Some(folder.path().join("sample"))
        );
        assert_eq!(copied_library(&default, "removed"), None);
        assert_eq!(
            copied_library(&default, folder.path().to_str().unwrap()),
            None
        );
    }

    #[tokio::test]
    async fn opening_another_library_reads_its_own_indexing_preference() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let version = LibraryVersion::new(0, 21);
        let (writer, error) =
            library_writer_for_startup(&LibraryLocation::local(first.path()), version);
        assert!(error.is_none());
        let writer = writer.unwrap();
        writer.set_document_indexing(version, false).await.unwrap();
        writer.shutdown().await;

        let default = first.path().to_path_buf();
        let other = select_library_path(default.clone(), second.path().to_str()).unwrap();
        let _other_lock = library::open(&LibraryLocation::local(&other), version)
            .unwrap()
            .unwrap();
        assert!(library_document_indexing(&other));
        let previous = select_library_path(default, first.path().to_str()).unwrap();
        assert!(!library_document_indexing(&previous));
    }
}

/// Library mode is decided independently for each runtime path. Metadata errors
/// select read-only mode and are returned for the startup UI to report.
pub(super) fn library_writer_for_startup(
    location: &xaga_core::library::LibraryLocation,
    version: xaga_core::library::LibraryVersion,
) -> (
    Option<xaga_core::library_writer::LibraryWriter>,
    Option<xaga_core::library::LibraryFormatError>,
) {
    // iOS only reads a copied library, so it never takes the lock.
    if cfg!(mobile) {
        return (None, None);
    }
    match xaga_core::library::open(location, version) {
        Ok(lock) => (
            lock.map(|lock| {
                xaga_core::library_writer::LibraryWriter::start(location.clone(), lock)
            }),
            None,
        ),
        Err(error) => (None, Some(error)),
    }
}

pub(crate) use xaga_core::embeddings::{EmbeddingStartupState, EmbeddingStartupStatus};

pub(crate) fn emit_embedding_status(app: &tauri::AppHandle, status: EmbeddingStartupStatus) {
    if let Some(state) = app.try_state::<AppState>() {
        *state.embedding_startup_state.write().unwrap() = status.clone();
    }
    if let Some(main) = app.get_webview_window("main") {
        events::emit_domain(
            &main,
            xaga_core::events::DomainEvent::EmbeddingStartupChanged(status),
        );
    }
    library_index::publish_status(app);
}

pub(crate) fn emit_embedding_startup(app: &tauri::AppHandle, state: EmbeddingStartupState) {
    emit_embedding_status(app, state.into());
}

async fn await_library_choice(
    gate: &tokio::sync::Notify,
    startup: &RwLock<EmbeddingStartupStatus>,
) {
    gate.notified().await;
    *startup.write().unwrap() = EmbeddingStartupState::Loading.into();
}

#[cfg(test)]
mod embedding_startup_state_tests {
    use super::EmbeddingStartupState;

    #[tokio::test]
    async fn model_work_is_not_started_until_explicit_choice_even_if_it_would_fail_or_stall() {
        use std::sync::{
            RwLock,
            atomic::{AtomicBool, Ordering},
        };
        let gate = tokio::sync::Notify::new();
        let startup = RwLock::new(EmbeddingStartupState::AwaitingLibraryChoice.into());
        let model_called = AtomicBool::new(false);
        let initialization = async {
            super::await_library_choice(&gate, &startup).await;
            model_called.store(true, Ordering::SeqCst);
            // Offline/failed initialization is independent of the choice gate.
            Err::<(), _>("fixture offline model")
        };
        tokio::pin!(initialization);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(10), &mut initialization)
                .await
                .is_err()
        );
        assert!(!model_called.load(Ordering::SeqCst));
        assert_eq!(
            startup.read().unwrap().state,
            EmbeddingStartupState::AwaitingLibraryChoice
        );
        gate.notify_one();
        assert!(initialization.await.is_err());
        assert!(model_called.load(Ordering::SeqCst));
        assert_eq!(
            startup.read().unwrap().state,
            EmbeddingStartupState::Loading
        );
        // A click arriving before the task waits is retained, not lost.
        gate.notify_one();
        super::await_library_choice(&gate, &startup).await;
    }

    #[test]
    fn states_serialize_for_the_frontend_contract() {
        for (state, expected) in [
            (EmbeddingStartupState::Loading, "\"loading\""),
            (
                EmbeddingStartupState::AwaitingLibraryChoice,
                "\"awaiting_library_choice\"",
            ),
            (EmbeddingStartupState::Available, "\"available\""),
            (EmbeddingStartupState::Disabled, "\"disabled\""),
            (EmbeddingStartupState::Unavailable, "\"unavailable\""),
        ] {
            assert_eq!(serde_json::to_string(&state).unwrap(), expected);
        }
    }
}

pub(super) struct Startup {
    pub(super) state: AppState,
    pub(super) proxy_config: network_proxy::ProxyConfig,
}

pub(super) fn prepare() -> Startup {
    let named_stores_supported = article_loader::supports_named_data_stores();

    // The "HTTP allowed" handle, created before the proxy so the proxy can
    // enforce it from its first request. Seeded from settings.json in setup;
    // false (blocked) until then.
    let http_allowed = fetch_client::http_allowed_handle();
    // Same startup-ordering reason as `http_allowed`: false (443 only) until
    // settings load.
    let connect_nonstandard_ports_allowed: Arc<std::sync::RwLock<bool>> =
        Arc::new(std::sync::RwLock::new(false));

    // Start the local SSRF-filtering proxy that every loader webview and every
    // fetch client is routed through. Fail fast: binding 127.0.0.1:0
    // essentially never fails, and running the loader without this proxy would
    // silently reopen the SSRF hole.
    let proxy_config = network_proxy::ProxyConfig::new(
        Arc::clone(&http_allowed),
        Arc::clone(&connect_nonstandard_ports_allowed),
    );
    let network_proxy_port =
        tauri::async_runtime::block_on(network_proxy::start(proxy_config.clone()))
            .expect("failed to start SSRF filtering proxy for the article loader");

    // Pre-created Arcs shared between .manage() and the .setup() closure.
    let library: Arc<RwLock<LibraryHandle>> = Arc::new(RwLock::new(LibraryHandle {
        document_indexing: true,
        location: xaga_core::library::LibraryLocation::local(PathBuf::new()),
        writer: None,
    }));
    let account_lock: Arc<Mutex<AccountLock>> = Arc::new(Mutex::new(AccountLock::default()));
    let theme: Arc<RwLock<String>> = Arc::new(RwLock::new("auto".to_string()));
    let refresh_on_startup: Arc<RwLock<bool>> = Arc::new(RwLock::new(false));
    let loader_timeout_secs: Arc<RwLock<u64>> = Arc::new(RwLock::new(DEFAULT_LOADER_TIMEOUT_SECS));
    let feed_timeout_secs: Arc<RwLock<u64>> = Arc::new(RwLock::new(DEFAULT_FEED_TIMEOUT_SECS));
    let feed_max_body_bytes: Arc<RwLock<u64>> = Arc::new(RwLock::new(DEFAULT_FEED_MAX_BODY_BYTES));
    let import_max_bytes: Arc<RwLock<u64>> = Arc::new(RwLock::new(DEFAULT_IMPORT_MAX_BYTES));
    let max_redirects: Arc<RwLock<u32>> =
        Arc::new(RwLock::new(fetch_client::DEFAULT_MAX_REDIRECTS));
    let referer_allowed: Arc<RwLock<bool>> = Arc::new(RwLock::new(false));
    let gzip_allowed: Arc<RwLock<bool>> = Arc::new(RwLock::new(false));
    let html_reader_font_family: Arc<RwLock<String>> = Arc::new(RwLock::new("system".to_string()));
    let html_reader_font_size: Arc<RwLock<f64>> = Arc::new(RwLock::new(16.0));
    let html_reader_line_height: Arc<RwLock<f64>> = Arc::new(RwLock::new(1.75));
    let show_sidebar: Arc<RwLock<bool>> = Arc::new(RwLock::new(true));
    let embedding_service: Arc<Mutex<Option<EmbeddingService>>> = Arc::new(Mutex::new(None));
    let embedding_query_model: Arc<Mutex<Option<Arc<Embedder>>>> = Arc::new(Mutex::new(None));
    let embedding_startup_state = Arc::new(RwLock::new(EmbeddingStartupStatus::default()));
    let embeddings_read = Arc::new(Mutex::new(Err(library_index::ClosedIndex::Preparing)));
    let allowed_domains: Arc<RwLock<Vec<String>>> = Arc::new(RwLock::new(Vec::new()));
    let load_remote_image = Arc::new(RwLock::new(DEFAULT_LOAD_REMOTE_IMAGE));
    let remote_images_allowed =
        Arc::new(RwLock::new(crate::settings::DEFAULT_REMOTE_IMAGES_ALLOWED));
    let publisher_javascript_allowed = Arc::new(RwLock::new(DEFAULT_PUBLISHER_JAVASCRIPT_ALLOWED));
    let indexed_db_allowed = Arc::new(RwLock::new(DEFAULT_INDEXED_DB_ALLOWED));
    let inline_pdf_reader: Arc<RwLock<bool>> = Arc::new(RwLock::new(false));
    let html_reader_view: Arc<RwLock<String>> = Arc::new(RwLock::new(
        crate::settings::DEFAULT_HTML_READER_VIEW.to_owned(),
    ));
    let settings_baseline: Arc<RwLock<Option<std::time::SystemTime>>> = Arc::new(RwLock::new(None));

    let read_only_startup = Arc::new(tokio::sync::Notify::new());
    let state = AppState {
        shutdown_started: std::sync::atomic::AtomicBool::new(false),
        library_open_gate: Arc::new(std::sync::atomic::AtomicBool::new(true)),
        library_switching: Default::default(),
        library_uses: Default::default(),
        shutdown_requested: Default::default(),
        write_reacquisition_eligible: Default::default(),
        embedding_initialization: Mutex::new(None),
        indexing_transition: tokio::sync::Mutex::new(()),
        indexing_reads: tokio::sync::RwLock::new(()),
        read_only_startup,
        library_upgrade: Arc::new(Mutex::new(Default::default())),
        library,
        account_lock,
        theme: theme.clone(),
        xaga_colors: Arc::new(RwLock::new(crate::settings::DEFAULT_XAGA_COLORS)),
        refresh_on_startup,
        loader_timeout_secs,
        feed_timeout_secs,
        feed_max_body_bytes,
        import_max_bytes,
        html_reader_font_family,
        html_reader_font_size,
        html_reader_line_height,
        show_sidebar,
        show_inspector: RwLock::new(true),
        embedding_service: embedding_service.clone(),
        embedding_query_model,
        model_download_requested: Default::default(),
        model_download_prompt: Arc::new(RwLock::new(true)),
        index_rebuild: Default::default(),
        embedding_startup_state,
        embeddings_read,
        waiting_build: Default::default(),
        published_index_status: Default::default(),
        allowed_domains,
        named_stores_supported,
        inline_pdf_reader,
        easyprivacy_refresh_days: Arc::new(RwLock::new(easyprivacy::MIN_REFRESH_DAYS)),
        easyprivacy_enabled: Arc::new(RwLock::new(true)),
        load_remote_image,
        remote_images_allowed,
        publisher_javascript_allowed,
        indexed_db_allowed,
        persist_main_window_view: RwLock::new(false),
        html_reader_view,
        network_proxy_port,
        http_allowed,
        connect_nonstandard_ports_allowed,
        max_redirects,
        referer_allowed,
        gzip_allowed,
        settings_baseline,
    };
    Startup {
        state,
        proxy_config,
    }
}

pub(super) fn open_main_window(
    app: &tauri::App,
    theme: &str,
    xaga_colors: bool,
    persist_view: bool,
) -> Result<tauri::WebviewWindow, Box<dyn std::error::Error>> {
    // The config's `create: false` lets native policy precede navigation.
    let proxy = ui_network::start(app.handle(), "main")?;
    let dev_url = app
        .config()
        .build
        .dev_url
        .clone()
        .filter(|_| tauri::is_dev());
    let builder = ui_network::configure_main_window(
        WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
            .initialization_script(theme_bootstrap_script(theme, xaga_colors))
            .on_navigation(move |url| ui_network::is_app_page(url, dev_url.as_ref())),
        proxy.port,
        persist_view,
    )?;
    let window = builder.build()?;
    ui_network::retain_for_window(&window, proxy);
    Ok(window)
}

pub(super) fn initialize(
    app: &tauri::App,
    state: &AppState,
) -> Result<(), Box<dyn std::error::Error>> {
    let setup_allowed_domains = Arc::clone(&state.allowed_domains);
    let setup_load_remote_image = Arc::clone(&state.load_remote_image);
    let setup_remote_images_allowed = Arc::clone(&state.remote_images_allowed);
    let setup_publisher_javascript_allowed = Arc::clone(&state.publisher_javascript_allowed);
    let setup_indexed_db_allowed = Arc::clone(&state.indexed_db_allowed);
    let setup_inline_pdf_reader = Arc::clone(&state.inline_pdf_reader);
    let setup_html_reader_view = Arc::clone(&state.html_reader_view);
    let setup_show_sidebar = Arc::clone(&state.show_sidebar);
    let setup_library = Arc::clone(&state.library);
    let setup_theme = Arc::clone(&state.theme);
    let setup_refresh_on_startup = Arc::clone(&state.refresh_on_startup);
    let setup_loader_timeout = Arc::clone(&state.loader_timeout_secs);
    let setup_feed_timeout = Arc::clone(&state.feed_timeout_secs);
    let setup_feed_max_body = Arc::clone(&state.feed_max_body_bytes);
    let setup_import_max_bytes = Arc::clone(&state.import_max_bytes);
    let setup_http_allowed = Arc::clone(&state.http_allowed);
    let setup_connect_nonstandard_ports_allowed =
        Arc::clone(&state.connect_nonstandard_ports_allowed);
    let setup_max_redirects = Arc::clone(&state.max_redirects);
    let setup_referer_allowed = Arc::clone(&state.referer_allowed);
    let setup_gzip_allowed = Arc::clone(&state.gzip_allowed);
    let setup_reader_font_family = Arc::clone(&state.html_reader_font_family);
    let setup_reader_font_size = Arc::clone(&state.html_reader_font_size);
    let setup_reader_line_height = Arc::clone(&state.html_reader_line_height);
    let setup_settings_baseline = Arc::clone(&state.settings_baseline);

    // Resolve settings before creating the webview so its document-start script can apply
    // the persisted theme before the first page paint.
    let settings_path = settings_path()?;
    let settings = load_settings(&settings_path);
    *setup_settings_baseline.write().unwrap() = settings_mtime(&settings_path);
    if settings.easyprivacy_enabled() {
        if let Err(error) = settings::install_easyprivacy_at_startup(
            app.handle(),
            &state.account_lock,
            &settings_path,
        ) {
            log::error!("startup: EasyPrivacy installation failed: {error}");
        }
    }
    *state.easyprivacy_enabled.write().unwrap() = settings.easyprivacy_enabled();
    *state.easyprivacy_refresh_days.write().unwrap() = settings.easyprivacy_refresh_days();
    let theme = settings.theme.clone().unwrap_or_else(|| "auto".to_string());
    let default_library =
        xaga_core::fs::default_library().ok_or("cannot determine platform data directory")?;
    #[cfg(mobile)]
    let configured = settings
        .library
        .as_deref()
        .and_then(|name| copied_library(&default_library, name));
    #[cfg(desktop)]
    let configured = settings.library.clone();
    let lib_path = select_library_path(default_library, configured.as_deref())?;
    let location = xaga_core::library::LibraryLocation::local(&lib_path);
    // Acquire the library lock (or learn we are read-only) BEFORE any command can
    // run, and — if we won it — start the LibraryWriter that takes ownership of the
    // lock. The writer's presence is the single source of truth for the runtime
    // mode, and the write-command gate derives from it. Focus can later replace
    // or remove the writer (`write_ownership`). The restart path drops it
    // (releasing the lock) before spawning the successor.
    let (mut writer, mut metadata_error) = library_writer_for_startup(
        &location,
        xaga_core::library::LibraryVersion::new(
            app.package_info().version.major,
            app.package_info().version.minor,
        ),
    );
    if let Some(active_writer) = &writer
        && let Err(error) = tauri::async_runtime::block_on(active_writer.resume_trash_deletions())
    {
        log::error!("startup: could not resume Empty Trash: {error}");
        metadata_error = Some(xaga_core::library::LibraryFormatError::TrashRecovery(
            std::io::Error::other(error),
        ));
        writer = None;
    }
    if let Some(active_writer) = &writer
        && let Err(error) = tauri::async_runtime::block_on(active_writer.resume_smart_folders())
    {
        // The journal stays, and the next Smart Folder change retries it.
        log::error!("startup: could not finish a Smart Folder change: {error}");
    }
    let status = xaga_core::library::LibraryStatus::read(
        &lib_path,
        xaga_core::library::LibraryVersion::new(
            app.package_info().version.major,
            app.package_info().version.minor,
        ),
        writer.is_some(),
    );
    if let Some(error) = metadata_error {
        log::error!("startup: library metadata could not be read: {error}");
        if !status.open_blocked {
            use tauri_plugin_dialog::DialogExt;
            app.dialog()
                .message(format!(
                    "{} Check the library options before opening this library.",
                    error.user_message()
                ))
                .title("Library could not open for writing.")
                .kind(tauri_plugin_dialog::MessageDialogKind::Error)
                .blocking_show();
        }
    }
    state
        .library_open_gate
        .store(status.open_blocked, std::sync::atomic::Ordering::SeqCst);
    state.write_reacquisition_eligible.store(
        status.read_only_cause == Some(xaga_core::library::LibraryReadOnlyCause::LockUnavailable),
        std::sync::atomic::Ordering::SeqCst,
    );
    let document_indexing = library_document_indexing(&lib_path);
    // The EmbeddingService shares the writer's lock for its lifetime.
    let service_lock = writer.as_ref().map(|w| w.lock());
    if let Some(writer) = writer.as_ref() {
        forward_tag_updates(app.handle(), writer);
    }
    if writer.is_none() {
        log::warn!("startup: opening library in read-only mode");
    }
    *setup_library.write().unwrap() = LibraryHandle {
        document_indexing,
        location,
        writer,
    };

    let html_reader_view_str = settings
        .html_reader_view
        .as_deref()
        .unwrap_or(crate::settings::DEFAULT_HTML_READER_VIEW);
    *setup_html_reader_view.write().unwrap() = html_reader_view_str.to_owned();
    *setup_load_remote_image.write().unwrap() = settings.load_remote_image();
    *setup_remote_images_allowed.write().unwrap() = settings.remote_images_allowed();
    *setup_publisher_javascript_allowed.write().unwrap() = settings.publisher_javascript_allowed();
    *setup_indexed_db_allowed.write().unwrap() = settings.indexed_db_allowed();
    let persist_view = settings.persist_main_window_view();
    *state.persist_main_window_view.write().unwrap() = persist_view;
    let xaga_colors = settings
        .xaga_colors
        .unwrap_or(crate::settings::DEFAULT_XAGA_COLORS);
    *state.xaga_colors.write().unwrap() = xaga_colors;
    #[cfg(target_os = "macos")]
    crate::website_data_policy::delete_before_webkit_starts(app.handle());
    let _main = open_main_window(app, &theme, xaga_colors, persist_view)?;
    #[cfg(target_os = "ios")]
    crate::mobile::hide_status_bar_blur(&_main)?;
    app.manage(crate::website_data_policy::MainStoreOpen(persist_view));
    crate::website_data_policy::remove_unkept(app.handle());
    let refresh = settings.refresh_on_startup.unwrap_or(false);
    let timeout = settings
        .loader_timeout_secs
        .unwrap_or(DEFAULT_LOADER_TIMEOUT_SECS);
    let feed_timeout = settings
        .feed_timeout_secs
        .unwrap_or(DEFAULT_FEED_TIMEOUT_SECS);
    let feed_max_body = settings
        .feed_max_body_bytes
        .unwrap_or(DEFAULT_FEED_MAX_BODY_BYTES);
    let import_max = settings
        .import_max_bytes
        .unwrap_or(DEFAULT_IMPORT_MAX_BYTES);
    let http_allowed_setting = settings.http_allowed.unwrap_or(false);
    let connect_nonstandard_ports_allowed_setting =
        settings.connect_nonstandard_ports_allowed.unwrap_or(false);
    let max_redirects_setting = fetch_client::effective_max_redirects(settings.max_redirects);
    let referer_allowed_setting = settings.referer_allowed.unwrap_or(false);
    let gzip_allowed_setting = settings.gzip_allowed.unwrap_or(false);
    let font_family = settings
        .html_reader_font_family
        .unwrap_or_else(|| "system".to_string());
    let font_size = settings.html_reader_font_size.unwrap_or(16.0);
    let line_height = settings.html_reader_line_height.unwrap_or(1.75);
    let show_sidebar = settings.show_sidebar.unwrap_or(true);
    #[cfg(desktop)]
    {
        desktop::library_menu::update_imports(app.handle(), service_lock.is_some())?;
        if status.open_blocked {
            desktop::library_menu::disable_when_library_cannot_open(app.handle())?;
        }
    }
    // Announce the mode to any already-loaded frontend; late-loading frontends
    // read it via the `is_library_read_only` command instead. Later changes come
    // from focus checks.
    events::emit_domain(
        app.handle(),
        xaga_core::events::DomainEvent::LibraryModeChanged {
            is_library_read_only: service_lock.is_none(),
        },
    );
    *setup_theme.write().unwrap() = theme.clone();
    *state.model_download_prompt.write().unwrap() = settings.model_download_prompt.unwrap_or(true);
    *setup_refresh_on_startup.write().unwrap() = refresh;
    *setup_loader_timeout.write().unwrap() = timeout;
    *setup_feed_timeout.write().unwrap() = feed_timeout;
    *setup_feed_max_body.write().unwrap() = feed_max_body;
    *setup_import_max_bytes.write().unwrap() = import_max;
    *setup_http_allowed.write().unwrap() = http_allowed_setting;
    *setup_connect_nonstandard_ports_allowed.write().unwrap() =
        connect_nonstandard_ports_allowed_setting;
    *setup_max_redirects.write().unwrap() = max_redirects_setting;
    *setup_referer_allowed.write().unwrap() = referer_allowed_setting;
    *setup_gzip_allowed.write().unwrap() = gzip_allowed_setting;
    *setup_reader_font_family.write().unwrap() = font_family;
    *setup_reader_font_size.write().unwrap() = font_size;
    *setup_reader_line_height.write().unwrap() = line_height;
    *setup_show_sidebar.write().unwrap() = show_sidebar;
    *state.show_inspector.write().unwrap() = settings.show_inspector.unwrap_or(true);
    *setup_allowed_domains.write().unwrap() = settings.allowed_domains.unwrap_or_default();
    *setup_inline_pdf_reader.write().unwrap() = settings.inline_pdf_reader.unwrap_or(false);

    if *state.easyprivacy_enabled.read().unwrap() {
        let app_handle = app.handle().clone();
        let account_lock = Arc::clone(&state.account_lock);
        let settings_path = settings_path.clone();
        let proxy_port = state.network_proxy_port;
        tauri::async_runtime::spawn(async move {
            if let Err(error) =
                easyprivacy::refresh_at_launch(app_handle, account_lock, settings_path, proxy_port)
                    .await
            {
                log::warn!("startup: EasyPrivacy update check failed: {error}");
            }
        });
    }

    // Correct the menu checkmarks now that we know the persisted values.
    #[cfg(desktop)]
    {
        update_theme_checkmarks(app.handle(), &theme);
        update_show_sidebar_checkmark(app.handle(), show_sidebar);
        update_view_checkmarks(app.handle(), html_reader_view_str);
    }

    // The main window is created hidden ("visible": false in
    // tauri.conf.json). Paint it the theme color, then reveal it, so it
    // never shows the white default frame before the frontend loads (A3).
    if let Some(main) = app.get_webview_window("main") {
        let color = theme_background_color(&theme, &main);
        let _ = main.set_background_color(Some(color));
        let _ = main.show();
    }

    #[cfg(desktop)]
    desktop::favorites_menu::set_visible(app.handle(), document_indexing)?;
    start_document_indexing(app.handle(), settings_path);

    // Logging is installed in every build so recovery and startup diagnostics are captured.
    // Targets are set explicitly (`.targets` replaces the plugin defaults) so the destination
    // is deterministic: every build persists to
    // this run's own directory (macOS: ~/Library/Logs/xaga/<run>/Xaga.log — the plain
    // `xaga` name, not Tauri's identifier-derived `app.xaga`, matching the data-root
    // rule), which a normal shutdown deletes. The file omits URLs and IDs; dev
    // additionally mirrors to stdout and the webview console. Release logs at Info
    // (recovery's key lines are info!/warn!); dev stays at Debug.
    //
    // `lance` is pinned to Warn. At Info it logs one line per row during
    // compaction (~1800 lines per pass), which fills the plugin's 40 KB
    // default log file and rotates our startup/recovery lines away within
    // seconds. The file cap is raised for the same reason.
    {
        use tauri_plugin_log::{Target, TargetKind};

        let crate_level = if cfg!(debug_assertions) {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Info
        };

        // macOS: ~/Library/Logs/xaga. Other
        // platforms: logs under the data root — no platform-native log
        // dir convention is asserted for them (cross-platform spike).
        let log_dir = if cfg!(target_os = "macos") {
            dirs::home_dir().map(|h| h.join("Library/Logs/xaga"))
        } else {
            xaga_core::fs::data_root().map(|d| d.join("logs"))
        }
        .ok_or("cannot determine log directory")?;
        let run = crate::run_log::RunLog::start(&log_dir)?;
        let mut targets = vec![
            Target::new(TargetKind::Folder {
                path: run.directory().to_owned(),
                file_name: Some("Xaga".into()),
            })
            .format(|out, message, _| {
                out.finish(format_args!(
                    "{}",
                    crate::run_log::redact(&message.to_string())
                ))
            }),
        ];
        crate::run_log::manage(app, run);
        if cfg!(debug_assertions) {
            targets.push(Target::new(TargetKind::Stdout));
            targets.push(Target::new(TargetKind::Webview));
        }

        app.handle().plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Info)
                .level_for("xaga_lib", crate_level)
                .level_for("xaga_core", crate_level)
                .level_for("lance", log::LevelFilter::Warn)
                .max_file_size(5_000_000)
                .targets(targets)
                .build(),
        )?;
    }
    Ok(())
}

pub(super) fn forward_tag_updates(
    app: &tauri::AppHandle,
    writer: &xaga_core::library_writer::LibraryWriter,
) {
    let updates = writer.subscribe_to_tag_updates();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Ok(update) = updates.recv_async().await {
            match update {
                Ok(snapshot) => {
                    events::emit_domain(&app, xaga_core::events::DomainEvent::TagsChanged(snapshot))
                }
                Err(error) => events::emit_error(
                    &app,
                    "main",
                    crate::error::AppError::from(error).serialized(),
                ),
            }
        }
    });
}

pub(super) fn resume_tag_renames(
    app: &tauri::AppHandle,
    writer: xaga_core::library_writer::LibraryWriter,
) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let Ok(_indexing) = state.require_document_indexing().await else {
            return;
        };
        if let Err(error) = writer.resume_tag_renames().await {
            events::emit_error(
                &app,
                "main",
                crate::error::AppError::from(error).serialized(),
            );
        }
    });
}

pub(super) fn forward_service_events(app: &tauri::AppHandle, svc: &EmbeddingService) {
    let embeddings_app_handle = app.clone();
    let priority_drained_rx = svc.subscribe_to_priority_drained();
    tauri::async_runtime::spawn(async move {
        loop {
            if priority_drained_rx.recv_async().await.is_err() {
                break;
            }
            events::emit_domain(
                &embeddings_app_handle,
                xaga_core::events::DomainEvent::EmbeddingChanged,
            );
        }
    });

    let embeddings_app_handle = app.clone();
    let background_drained_rx = svc.subscribe_to_background_drained();
    tauri::async_runtime::spawn(async move {
        loop {
            if background_drained_rx.recv_async().await.is_err() {
                break;
            }
            events::emit_domain(
                &embeddings_app_handle,
                xaga_core::events::DomainEvent::EmbeddingChanged,
            );
        }
    });

    let unread_app_handle = app.clone();
    let unread_rx = svc.subscribe_to_unread_changed();
    tauri::async_runtime::spawn(async move {
        loop {
            match unread_rx.recv_async().await {
                Ok(entries) => {
                    events::emit_domain(
                        &unread_app_handle,
                        xaga_core::events::DomainEvent::UnreadChanged(entries),
                    );
                }
                Err(_) => break,
            }
        }
    });

    let bookmarked_app_handle = app.clone();
    let bookmarked_rx = svc.subscribe_to_bookmarked_changed();
    tauri::async_runtime::spawn(async move {
        loop {
            match bookmarked_rx.recv_async().await {
                Ok(entry) => {
                    events::emit_domain(
                        &bookmarked_app_handle,
                        xaga_core::events::DomainEvent::BookmarkChanged(entry),
                    );
                }
                Err(_) => break,
            }
        }
    });

    let annotation_app_handle = app.clone();
    let annotation_rx = svc.subscribe_to_annotation_changed();
    tauri::async_runtime::spawn(async move {
        loop {
            match annotation_rx.recv_async().await {
                Ok(item) => {
                    events::emit_domain(
                        &annotation_app_handle,
                        xaga_core::events::DomainEvent::AnnotationChanged(item),
                    );
                }
                Err(_) => break,
            }
        }
    });
}

pub(crate) fn start_document_indexing(app: &tauri::AppHandle, account_settings_path: PathBuf) {
    let state = app.state::<AppState>();
    let lib_path = state.library_path();
    let service_writer = state.writer();
    let service_lock = service_writer.as_ref().map(|writer| writer.lock());
    let app_handle = app.clone();
    // iOS is always read-only, so there is no choice to wait for.
    let awaits_choice = service_lock.is_none() && cfg!(desktop);
    if awaits_choice {
        emit_embedding_startup(app, EmbeddingStartupState::AwaitingLibraryChoice);
    }
    if let Some(writer) = service_writer.clone().filter(|_| state.document_indexing()) {
        resume_tag_renames(app, writer);
    }
    let read_only_startup = Arc::clone(&state.read_only_startup);
    let embedding_startup_state = Arc::clone(&state.embedding_startup_state);
    let initialization = tauri::async_runtime::spawn(async move {
        if awaits_choice {
            await_library_choice(&read_only_startup, &embedding_startup_state).await;
        }
        let state = app_handle.state::<AppState>();
        let publish = |status| {
            emit_embedding_startup(&app_handle, status);
        };
        if !state.document_indexing() {
            publish(EmbeddingStartupState::Disabled);
            return;
        }
        let missing = !xaga_core::embeddings::model_present();
        if !missing {
            publish(EmbeddingStartupState::Initializing);
        }
        // Reads do not need the model. With write access and a model, the service opens
        // the index below.
        let writable = service_lock.is_some();
        if missing || !writable {
            state.open_index_reader(writable).await;
        }
        if missing {
            publish(EmbeddingStartupState::Missing);
            loop {
                let request = state.model_download_requested.notified();
                tokio::pin!(request);
                request.as_mut().enable();
                if !state.document_indexing() {
                    return;
                }
                request.await;
                if !state.document_indexing()
                    || state
                        .shutdown_started
                        .load(std::sync::atomic::Ordering::SeqCst)
                {
                    return;
                }
                let Some(lease) = account_lease(&state.account_lock, &account_settings_path) else {
                    publish(EmbeddingStartupState::DownloadBusy);
                    continue;
                };
                let result = if xaga_core::embeddings::model_present() {
                    Ok(())
                } else {
                    crate::model_download::download(&app_handle, Arc::new(lease)).await
                };
                match result {
                    Ok(_) => {
                        publish(EmbeddingStartupState::Initializing);
                        break;
                    }
                    Err(error) => {
                        log::error!("startup: model download failed: {error}");
                        let mut status = state.embedding_startup_state.read().unwrap().clone();
                        status.state = EmbeddingStartupState::DownloadFailed;
                        status.error = Some(error.to_string());
                        emit_embedding_status(&app_handle, status);
                    }
                }
            }
        }
        let model = match xaga_core::embeddings::load_default_embedder().await {
            Ok(model) => model,
            Err(xaga_core::embeddings::EmbeddingsError::InvalidModelFile { filename, detail }) => {
                log::error!("startup: invalid model: {detail}");
                let status = match account_lease(&state.account_lock, &account_settings_path) {
                    Some(_lease) => {
                        match xaga_core::embeddings::model::delete_invalid_model_file(filename)
                            .await
                        {
                            Ok(true) => EmbeddingStartupState::InvalidRemoved,
                            Ok(false) => EmbeddingStartupState::InvalidReplaced,
                            Err(error) => {
                                log::error!("startup: invalid model file removal failed: {error}");
                                EmbeddingStartupState::InvalidRetained
                            }
                        }
                    }
                    None => EmbeddingStartupState::InvalidBusy,
                };
                if writable {
                    state.open_index_reader(true).await;
                }
                publish(status);
                return;
            }
            Err(error) => {
                log::error!("startup: model initialization failed: {error}");
                if writable {
                    state.open_index_reader(true).await;
                }
                emit_embedding_status(
                    &app_handle,
                    EmbeddingStartupStatus {
                        error: Some(error.to_string()),
                        ..EmbeddingStartupState::Unavailable.into()
                    },
                );
                return;
            }
        };
        if !state.document_indexing()
            || state
                .shutdown_started
                .load(std::sync::atomic::Ordering::SeqCst)
        {
            return;
        }

        // Writer status was decided at setup (the LibraryWriter in the
        // LibraryHandle); a read-only instance runs without the service —
        // embeddings stay readable, nothing is written. The service holds its own
        // Arc of the writer's lock for its lifetime, preserving its invariant of
        // never running unlocked.
        let Some(_library_lock) = service_lock else {
            log::warn!("startup: read-only library — embedding service not started");
            // The handle opened above serves reads without the lock. Each read moves it to
            // the latest version that the writer saved.
            let db_available = state.embeddings_read.lock().unwrap().is_ok();
            if db_available {
                // This also recovers a handle that the reopen after an upgrade lacked.
                use commands::library::UpgradeState;
                if let UpgradeState::Failed { read_error, .. }
                | UpgradeState::Succeeded { read_error, .. } =
                    &mut *state.library_upgrade.lock().unwrap()
                {
                    *read_error = None;
                }
            }
            *state.embedding_query_model.lock().unwrap() = Some(model);
            emit_embedding_status(
                &app_handle,
                EmbeddingStartupStatus {
                    error: (!db_available).then(|| "the library index is not open".into()),
                    ..if db_available {
                        EmbeddingStartupState::Available
                    } else {
                        EmbeddingStartupState::Unavailable
                    }
                    .into()
                },
            );
            return;
        };

        match EmbeddingService::start_with_model(service_writer.unwrap(), model).await {
            Ok(svc) => {
                let build = svc.unfinished_build(&state.library_location()).await;
                *state.embedding_query_model.lock().unwrap() = Some(svc.embedder());
                forward_service_events(&app_handle, &svc);
                let recovery = svc.enqueue_recovery(lib_path.clone(), build);
                // Before the handle, so that a partial index is never reported as complete.
                if let Some(progress) = recovery.progress {
                    commands::index_rebuild::track(&app_handle, progress);
                }
                state.install_service_index(svc.read_handle());
                *state.embedding_service.lock().unwrap() = Some(svc);
                publish(EmbeddingStartupState::Available);
            }
            Err(e) => {
                log::error!("startup: embedding service failed: {e}");
                state.open_index_reader(true).await;
                emit_embedding_status(
                    &app_handle,
                    EmbeddingStartupStatus {
                        error: Some(e.to_string()),
                        ..EmbeddingStartupState::Unavailable.into()
                    },
                );
            }
        }
    });

    *app.state::<AppState>()
        .embedding_initialization
        .lock()
        .unwrap() = Some(initialization);
}
