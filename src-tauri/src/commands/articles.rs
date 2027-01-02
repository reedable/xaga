use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};
use xaga_core::embeddings::{EntityRef, Message, Payload, StatePatch, Tier};
use xaga_core::library_writer::{LibraryWriter, Tier as WriteTier};
use xaga_core::persistence::articles;
use xaga_core::types::{Article, Kind};

use base64::Engine as _;

use crate::article_diagnostics::{
    ArticleDiagnosticOutcome, ArticleDiagnostics, ArticleLoadAttempt,
};
use crate::error::AppError;
use crate::{AppState, article_loader};

#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoadArticleResult {
    pub mime_type: String,
    article: Option<crate::article_processor::ProcessedArticle>,
    /// Addresses of the page's icons, best first, for the command that saves the article.
    favicon_candidates: Vec<String>,
    /// Base64-encoded validated PDF bytes for inline viewing.
    pub pdf_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub pdf_entry_id: Option<String>,
}

#[cfg(test)]
impl LoadArticleResult {
    /// An HTML and a PDF result, for the generated UI samples.
    pub(crate) fn samples(article: crate::article_processor::ProcessedArticle) -> Vec<Self> {
        vec![
            Self {
                mime_type: "text/html".into(),
                article: Some(article),
                favicon_candidates: Vec::new(),
                pdf_base64: None,
                pdf_entry_id: None,
            },
            Self {
                mime_type: "application/pdf".into(),
                article: None,
                favicon_candidates: Vec::new(),
                pdf_base64: Some("JVBERg==".into()),
                pdf_entry_id: Some("entry".into()),
            },
        ]
    }
}

fn storage_error_detail(error: &AppError) -> String {
    // Parser errors may quote article frontmatter. Preserve the classification
    // but do not put those fragments into diagnostics or the clipboard.
    if error.code() == "entry:malformed" {
        return "article frontmatter could not be parsed".into();
    }
    error_chain(error)
}

fn error_chain(error: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![error.to_string()];
    let mut source = error.source();
    while let Some(error) = source {
        if parts.len() == 8 {
            break;
        }
        parts.push(error.to_string());
        source = error.source();
    }
    parts.join("; caused by: ")
}

async fn stored_pdf_result(
    library: &std::path::Path,
    url: &str,
    writer: Option<&xaga_core::library_writer::LibraryWriter>,
    index_saved_entry: Option<&AppState>,
) -> Result<Option<LoadArticleResult>, AppError> {
    use xaga_core::persistence::pdfs;
    let saved = pdfs::read_with_writer(library, url, writer).await?;
    let pdf = match saved {
        Some(pdf) => Some(pdf),
        None => pdfs::read_trashed_pdf(library, url).await?,
    };
    let Some((_, bytes)) = pdf else {
        return Ok(None);
    };
    let article = articles::find_saved_article(library, url, writer).await?;
    let pdf_entry_id = article.as_ref().map(|article| article.meta.id.clone());
    if let (Some(state), Some(article)) = (index_saved_entry, article)
        && !article.meta.is_trashed
    {
        state.enqueue_entry(Tier::Interactive, article);
    }
    Ok(Some(LoadArticleResult {
        mime_type: "application/pdf".into(),
        article: None,
        favicon_candidates: Vec::new(),
        pdf_base64: Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
        pdf_entry_id,
    }))
}

#[tauri::command]
pub(crate) async fn read_stored_pdf(
    url: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Option<LoadArticleResult>, AppError> {
    let library = state.library_path();
    let writer = state.writer();
    let mut result = stored_pdf_result(&library, &url, writer.as_ref(), None).await?;
    if let (Some(pdf), Some(writer)) = (&mut result, writer)
        && pdf.pdf_entry_id.is_none()
    {
        match writer.ensure_history_pdf_identity(url).await {
            Ok(id) => pdf.pdf_entry_id = id,
            Err(_) => log::warn!("Could not save a local PDF identity for reading history"),
        }
    }
    Ok(result)
}

/// Read the resource on the selected Entry. Invalid or unavailable saved data
/// leaves the normal article loader free to continue.
#[tauri::command]
pub(crate) async fn read_stored_pdf_by_id(
    id: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Option<LoadArticleResult>, AppError> {
    use xaga_core::persistence::pdfs;
    let library = state.library_path();
    let bytes = match pdfs::read_by_id(&library, &id).await {
        Ok(Some((_, bytes))) => bytes,
        Ok(None) => return Ok(None),
        Err(error) => {
            log::warn!("could not read an original resource: {}", error.code());
            return Ok(None);
        }
    };
    Ok(Some(LoadArticleResult {
        mime_type: "application/pdf".into(),
        article: None,
        favicon_candidates: Vec::new(),
        pdf_base64: Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
        pdf_entry_id: Some(id),
    }))
}

/// The renderer supplies an Entry ID or source URL. Revalidate at opening.
#[tauri::command]
pub async fn open_stored_pdf(
    url: String,
    entry_id: Option<String>,
    app: AppHandle,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let library = state.library_path();
    use xaga_core::persistence::pdfs;
    let pdf = if let Some(id) = entry_id {
        pdfs::read_by_id(&library, &id).await?
    } else {
        match pdfs::read_with_writer(&library, &url, state.writer().as_ref()).await? {
            Some(pdf) => Some(pdf),
            None => pdfs::read_trashed_pdf(&library, &url).await?,
        }
    };
    let (path, _) = pdf.ok_or_else(|| AppError::Message("stored PDF is missing".into()))?;
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| AppError::Message(e.to_string()))
}

#[tauri::command]
pub async fn cancel_article_load(
    diagnostic_id: String,
    app: AppHandle,
    diagnostics: State<'_, ArticleDiagnostics>,
    pending: State<'_, article_loader::PendingRequests>,
) -> Result<(), AppError> {
    if let Some(attempt) = diagnostics.get_attempt(&diagnostic_id) {
        attempt.cancel();
    }
    let ids = {
        let mut map = pending.lock().unwrap_or_else(|e| e.into_inner());
        let ids: Vec<_> = map
            .iter()
            .filter(|(_, r)| r.attempt.get_id() == diagnostic_id)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            map.remove(id);
        }
        ids
    };
    for id in ids {
        if let Some(window) = app.get_webview_window(&format!("loader-{id}")) {
            let _ = window.destroy();
        }
    }
    Ok(())
}

/// Keeps failures that have their own explanation distinct so the user gets it.
pub(super) fn loader_error(error: String) -> AppError {
    #[cfg(target_os = "macos")]
    if error == crate::webkit::webview_policy::INDEXED_DB_POLICY_ERROR {
        return AppError::IndexedDbPolicyUnavailable;
    }
    if error == crate::loader_redirects::TOO_MANY_REDIRECTS {
        return AppError::TooManyRedirects;
    }
    AppError::from(error)
}

async fn start_proxy(
    config: &xaga_core::network_proxy::ProxyConfig,
    attempt: &ArticleLoadAttempt,
) -> Result<Arc<xaga_core::network_proxy::ScopedProxy>, AppError> {
    let attempt = attempt.clone();
    xaga_core::network_proxy::start_scoped(config.clone().with_observer(Arc::new(
        move |code, detail| {
            attempt.add_event(
                "proxy",
                "network",
                ArticleDiagnosticOutcome::Warning,
                code,
                detail,
            );
        },
    )))
    .await
    .map(Arc::new)
    .map_err(|e| AppError::Message(e.to_string()))
}

/// Icon requests in progress, by address. Articles that need the same icon share one.
#[derive(Default)]
pub(crate) struct FaviconRequests(
    Mutex<HashMap<String, Arc<tokio::sync::OnceCell<Option<String>>>>>,
);

/// Returns the saved icon for an article, and the addresses to request after its save.
async fn choose_favicon(
    state: &AppState,
    candidates: Vec<String>,
) -> (Option<String>, Vec<String>) {
    if !state.can_acquire_article_images() {
        return (None, Vec::new());
    }
    let library = state.library_path();
    match xaga_core::persistence::images::find_saved_favicon(&library, &candidates).await {
        Some(saved) if saved.is_recent => (Some(saved.url), Vec::new()),
        Some(saved) => (Some(saved.url.clone()), vec![saved.url]),
        None => (None, candidates),
    }
}

/// Requests the first available icon of `urls` for a saved article, without delaying it.
/// The load that caused the request can be over, and its article closed.
fn request_favicon(
    app: &AppHandle,
    writer: LibraryWriter,
    id: String,
    urls: Vec<String>,
    diagnostic_id: Option<&str>,
) {
    if urls.is_empty() {
        return;
    }
    let app = app.clone();
    let diagnostics = app.state::<ArticleDiagnostics>();
    let attempt = diagnostic_id
        .and_then(|id| diagnostics.get_attempt(id))
        .unwrap_or_else(|| diagnostics.create_attempt("load"));
    tauri::async_runtime::spawn(async move {
        for url in urls {
            let requests = app.state::<FaviconRequests>();
            let request = {
                let mut requests = requests.0.lock().unwrap_or_else(|e| e.into_inner());
                requests.entry(url.clone()).or_default().clone()
            };
            let data = request
                .get_or_init(|| load_favicon(&app, &url, &attempt))
                .await
                .clone();
            let is_available = data.is_some();
            if let Some(data) = data {
                match writer.save_favicon(id.clone(), url.clone(), data).await {
                    Ok(Some(article)) => crate::events::emit_domain(
                        &app,
                        xaga_core::events::DomainEvent::FaviconChanged(article),
                    ),
                    Ok(None) => {}
                    Err(error) => attempt.add_event(
                        "native",
                        "favicon",
                        ArticleDiagnosticOutcome::Warning,
                        "article:favicon-unavailable",
                        &storage_error_detail(&AppError::from(error)),
                    ),
                }
            }
            // Later loads find the saved file, or try a failed request again.
            let mut requests = requests.0.lock().unwrap_or_else(|e| e.into_inner());
            if requests
                .get(&url)
                .is_some_and(|current| Arc::ptr_eq(current, &request))
            {
                requests.remove(&url);
            }
            if is_available {
                return;
            }
        }
    });
}

async fn load_favicon(app: &AppHandle, url: &str, attempt: &ArticleLoadAttempt) -> Option<String> {
    let state = app.state::<AppState>();
    let proxy_config = app.state::<xaga_core::network_proxy::ProxyConfig>();
    let proxy = match start_proxy(&proxy_config, attempt).await {
        Ok(proxy) => proxy,
        Err(error) => {
            attempt.add_event(
                "native",
                "favicon",
                ArticleDiagnosticOutcome::Warning,
                "article:favicon-unavailable",
                &error.to_string(),
            );
            return None;
        }
    };
    let timeout_secs = *state.loader_timeout_secs.read().unwrap();
    let max_redirects = *state.max_redirects.read().unwrap();
    let indexed_db_allowed = *state.indexed_db_allowed.read().unwrap();
    let easyprivacy_enabled = *state.easyprivacy_enabled.read().unwrap();
    article_loader::load_favicon(
        app,
        &app.state::<article_loader::PendingRequests>(),
        url,
        timeout_secs,
        max_redirects,
        indexed_db_allowed,
        article_loader::easyprivacy_rules(easyprivacy_enabled),
        proxy,
        attempt.clone(),
    )
    .await
}

#[tauri::command]
pub(crate) async fn load_article(
    url: String,
    keep_open: bool,
    diagnostic_id: Option<String>,
    diagnostics: State<'_, ArticleDiagnostics>,
    proxy_config: State<'_, xaga_core::network_proxy::ProxyConfig>,
    app: AppHandle,
    pending: State<'_, article_loader::PendingRequests>,
    state: State<'_, AppState>,
) -> Result<LoadArticleResult, AppError> {
    let attempt = diagnostic_id
        .as_deref()
        .and_then(|id| diagnostics.get_attempt(id))
        .unwrap_or_else(|| diagnostics.create_attempt(if keep_open { "visible" } else { "load" }));
    let (library, writer) = {
        let library = state.library.read().unwrap();
        (library.location.root().to_owned(), library.writer.clone())
    };
    let result = async {
        attempt.add_started_event("proxy_start");
        let proxy = start_proxy(&proxy_config, &attempt).await?;
        attempt.add_succeeded_event("proxy_start");
        let timeout_secs = *state.loader_timeout_secs.read().unwrap();
        let max_redirects = *state.max_redirects.read().unwrap();
        let allowed_domains = state.allowed_domains.read().unwrap().clone();
        let remote_images_allowed = *state.remote_images_allowed.read().unwrap();
        let load_remote_image = remote_images_allowed && *state.load_remote_image.read().unwrap();
        let named_stores_supported = state.named_stores_supported;
        let publisher_javascript_allowed = *state.publisher_javascript_allowed.read().unwrap();
        let indexed_db_allowed = *state.indexed_db_allowed.read().unwrap();
        let easyprivacy_enabled = *state.easyprivacy_enabled.read().unwrap();
        let easyprivacy_rules = article_loader::easyprivacy_rules(easyprivacy_enabled);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
        let mut capture = article_loader::load_via_webview(
            &app,
            &pending,
            &url,
            timeout_secs,
            Some(max_redirects),
            keep_open,
            article_loader::LoaderPurpose::Article,
            remote_images_allowed,
            load_remote_image,
            publisher_javascript_allowed,
            indexed_db_allowed,
            easyprivacy_rules,
            &allowed_domains,
            named_stores_supported,
            proxy,
            attempt.clone(),
        )
        .await
        .map_err(loader_error)?;
        if attempt.is_cancelled() {
            return Err(AppError::Message("load cancelled".into()));
        }
        if let Some(error) = capture.download_error {
            return Err(if error == "unsupported download format" {
                AppError::UnsupportedDownload(error)
            } else {
                AppError::Message(error)
            });
        }
        if let Some(bytes) = capture.pdf_bytes {
            attempt.add_started_event("pdf_persist");
            writer
                .as_ref()
                .ok_or(AppError::ReadOnly)?
                .save_pdf(url.clone(), Some(bytes))
                .await?;
            attempt.add_succeeded_event("pdf_persist");
            return stored_pdf_result(&library, &url, writer.as_ref(), Some(&state))
                .await?
                .ok_or_else(|| AppError::Message("saved PDF is missing".into()));
        }
        if capture.mime_type == "application/pdf" {
            return Err(AppError::Message(
                "PDF bytes were not delivered by native download".into(),
            ));
        }
        let favicon_candidates = std::mem::take(&mut capture.favicon_candidates);
        let (mime_type, article) = crate::article_processor::process_loader_capture(
            &app,
            &attempt,
            &url,
            capture,
            deadline,
            keep_open || !load_remote_image,
        )
        .await?;
        Ok(LoadArticleResult {
            mime_type,
            article: Some(article),
            favicon_candidates,
            pdf_base64: None,
            pdf_entry_id: None,
        })
    }
    .await;
    if let Err(ref error) = result {
        if !attempt.is_cancelled() && !attempt.is_failure_recorded() {
            attempt.add_failed_event(&attempt.get_last_step(), error.code(), &error.to_string());
        }
    }
    result
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn save_article(
    id: String,
    url: String,
    title: String,
    published_at: Option<String>,
    updated_at: Option<String>,
    summary: Option<String>,
    favicon: Option<String>,
    markdown: String,
    image_data: std::collections::HashMap<String, String>,
    favicon_candidates: Vec<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
    diagnostic_id: Option<String>,
    diagnostics: State<'_, ArticleDiagnostics>,
    app: tauri::AppHandle,
) -> Result<Article, AppError> {
    let result: Result<_, AppError> = async {
        let writer = crate::commands::require_writer(&state)?;
        let image_data = if state.can_acquire_article_images() {
            image_data
        } else {
            Default::default()
        };
        let (saved_favicon, favicon_urls) = choose_favicon(&state, favicon_candidates).await;
        let article = writer
            .save_article(
                WriteTier::Interactive,
                id,
                url,
                title,
                published_at,
                updated_at,
                summary,
                saved_favicon.or(favicon),
                markdown,
                image_data,
            )
            .await
            .map_err(AppError::from)?;
        state.enqueue_entry(Tier::Interactive, article.clone());
        crate::events::emit_domain(
            &app,
            xaga_core::events::DomainEvent::FaviconChanged(article.clone()),
        );
        request_favicon(
            &app,
            writer,
            article.meta.id.clone(),
            favicon_urls,
            diagnostic_id.as_deref(),
        );
        Ok(article)
    }
    .await;
    if let Err(ref error) = result {
        if let Some(attempt) = diagnostic_id
            .as_deref()
            .and_then(|id| diagnostics.get_attempt(id))
        {
            attempt.add_failed_event("save", error.code(), &storage_error_detail(error));
        }
    }
    result
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn create_article(
    url: String,
    title: String,
    published_at: Option<String>,
    updated_at: Option<String>,
    summary: Option<String>,
    favicon: Option<String>,
    markdown: String,
    image_data: std::collections::HashMap<String, String>,
    favicon_candidates: Vec<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
    diagnostic_id: Option<String>,
    diagnostics: State<'_, ArticleDiagnostics>,
    app: tauri::AppHandle,
) -> Result<Article, AppError> {
    let result: Result<_, AppError> = async {
        let writer = crate::commands::require_writer(&state)?;
        let image_data = if state.can_acquire_article_images() {
            image_data
        } else {
            Default::default()
        };
        let (saved_favicon, favicon_urls) = choose_favicon(&state, favicon_candidates).await;
        let article = writer
            .create_article(
                WriteTier::Interactive,
                url,
                title,
                published_at,
                updated_at,
                summary,
                saved_favicon.or(favicon),
                markdown,
                image_data,
            )
            .await
            .map_err(AppError::from)?;
        state.enqueue_entry(Tier::Interactive, article.clone());
        crate::events::emit_domain(
            &app,
            xaga_core::events::DomainEvent::FaviconChanged(article.clone()),
        );
        request_favicon(
            &app,
            writer,
            article.meta.id.clone(),
            favicon_urls,
            diagnostic_id.as_deref(),
        );
        Ok(article)
    }
    .await;
    if let Err(ref error) = result {
        if let Some(attempt) = diagnostic_id
            .as_deref()
            .and_then(|id| diagnostics.get_attempt(id))
        {
            attempt.add_failed_event("create", error.code(), &storage_error_detail(error));
        }
    }
    result
}

#[tauri::command]
pub async fn find_article(
    url: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
    diagnostic_id: Option<String>,
    diagnostics: State<'_, ArticleDiagnostics>,
) -> Result<Option<Article>, AppError> {
    let result: Result<_, AppError> = async {
        let data_dir = state.library_path();
        articles::find_saved_article(&data_dir, &url, state.writer().as_ref())
            .await
            .map_err(AppError::from)
    }
    .await;
    if let Err(ref error) = result {
        if let Some(attempt) = diagnostic_id
            .as_deref()
            .and_then(|id| diagnostics.get_attempt(id))
        {
            attempt.add_failed_event("lookup", error.code(), &storage_error_detail(error));
        }
    }
    result
}

#[tauri::command]
pub async fn read_article(
    id: String,
    app: tauri::AppHandle,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
    diagnostic_id: Option<String>,
    diagnostics: State<'_, ArticleDiagnostics>,
) -> Result<Article, AppError> {
    let result: Result<_, AppError> = async {
        let data_dir = state.library_path();
        use xaga_core::persistence::entries::EntryError;
        match articles::read_trashed_article(&data_dir, &id).await {
            Ok(article) => return Ok(article),
            Err(EntryError::NotFound) => {}
            Err(error) => return Err(error.into()),
        }
        let article = articles::read_article_with_writer(&data_dir, &id, state.writer().as_ref())
            .await
            .map_err(AppError::from)?;

        // Side effect: read_article also writes.
        //
        // This command saves the entry "read" status. When the app is in read-only mode
        // (another app instance holds library lock), however, the write is skipped. The
        // entry remains in "unread" status.
        //
        // NOTE: This command is NOT in WRITE_COMMANDS, so the command can be called by
        //       app read-only instances.
        //
        // The reading-state update goes through the entry lane; a failure leaves the entry unread.
        let Some(writer) = state.writer() else {
            return Ok(article);
        };
        let entry = match writer
            .set_entry_unread(WriteTier::Interactive, id.clone(), false)
            .await
        {
            Ok(entry) => entry,
            Err(error) => {
                if matches!(
                    error,
                    xaga_core::library_writer::WriterError::Entry(
                        xaga_core::persistence::entries::EntryError::ExternalEdit
                    )
                ) {
                    return Err(error.into());
                }
                return Ok(article);
            }
        };
        if !state.document_indexing() {
            crate::events::emit_domain(
                &app,
                xaga_core::events::DomainEvent::UnreadChanged(vec![entry]),
            );
            return Ok(article);
        }

        state.enqueue(
            Tier::Interactive,
            Message::UpdateState {
                entity: EntityRef::new(id, Kind::Entry),
                state: StatePatch {
                    is_unread: Some(false),
                    ..Default::default()
                },
            },
        );
        Ok(article)
    }
    .await;
    if let Err(ref error) = result {
        if let Some(attempt) = diagnostic_id
            .as_deref()
            .and_then(|id| diagnostics.get_attempt(id))
        {
            attempt.add_failed_event("readback", error.code(), &storage_error_detail(error));
        }
    }
    result
}

/// Cap on how many image references one call may request, bounding the IPC
/// response. Refs past this are answered `None` without touching disk.
const MAX_IMAGE_REFS_PER_CALL: usize = 256;

/// Resolves an article's stored image references to `data:` URIs for rendering,
/// index-aligned with `refs`. A reference that is not a well-formed
/// `../images/<id>/<file>` for this entry or `../metadata/favicons/<identity>`, or whose
/// file is missing/oversize, resolves to `null` — a bad reference is data, not
/// a fault, so the reader simply leaves that image's `src` untouched.
///
/// NOT in `WRITE_COMMANDS` (it only reads, so it must work on a read-only
/// instance) and NOT in `LOADER_COMMANDS` (loader webviews render untrusted
/// remote content and must never read library files).
#[tauri::command]
pub async fn read_entry_images(
    id: String,
    refs: Vec<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<Option<String>>, AppError> {
    if refs.len() > MAX_IMAGE_REFS_PER_CALL {
        return Ok(vec![None; refs.len()]);
    }
    let data_dir = state.library_path();
    Ok(xaga_core::persistence::images::read_entry_images(&data_dir, &id, &refs).await)
}

#[tauri::command]
pub async fn clear_webview_history(app: AppHandle) -> Result<(), AppError> {
    crate::website_data_policy::clear(&app).await
}

/// Store an article or passage comment. Only passage comments enter the annotation index.
#[tauri::command]
pub(crate) async fn set_article_comment<R: tauri::Runtime>(
    id: String,
    annotation_id: Option<String>,
    comment: Option<String>,
    app: AppHandle<R>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Article, AppError> {
    let writer = crate::commands::require_writer(&state)?;
    if let Some(annotation_id) = annotation_id {
        let article = writer
            .set_annotation_comment(
                xaga_core::library_writer::Tier::Interactive,
                id,
                annotation_id,
                comment,
            )
            .await
            .map_err(AppError::from)?;
        state.enqueue_annotations(article.clone());
        state.enqueue(
            xaga_core::embeddings::Tier::Regular,
            xaga_core::embeddings::Message::UpdateVector(xaga_core::embeddings::Payload::Article(
                article.clone(),
            )),
        );
        return Ok(article);
    }
    let article = writer
        .set_article_comment(
            xaga_core::library_writer::Tier::Interactive,
            id.clone(),
            comment,
        )
        .await
        .map_err(AppError::from)?;
    // A comment makes the article Saved.
    if state.document_indexing() {
        state.enqueue(
            Tier::Interactive,
            Message::ReconcileComment {
                id,
                has_comment: article.comment.is_some(),
            },
        );
    } else {
        crate::events::emit_domain(
            &app,
            xaga_core::events::DomainEvent::BookmarkChanged(article.meta.clone()),
        );
    }
    Ok(article)
}

#[cfg(test)]
mod pdf_comment_tests {
    use tauri::{
        Manager, WebviewUrl, WebviewWindowBuilder, ipc::CallbackFn, webview::InvokeRequest,
    };
    use xaga_core::library::LibraryLocation;
    use xaga_core::library_writer::{LibraryWriter, Tier};
    use xaga_core::{library, persistence::pdfs};

    #[test]
    fn stored_pdf_comment_survives_bookmark_changes_and_read_only_access() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        let url = "https://example.org/field-notes.pdf";
        let bytes = b"%PDF-fixture".to_vec();
        let writer = LibraryWriter::start(
            LibraryLocation::local(path),
            library::acquire_lock(&LibraryLocation::local(path)).unwrap(),
        );
        tauri::async_runtime::block_on(writer.save_pdf(url.into(), Some(bytes.clone()))).unwrap();

        let state = crate::test_app_state::test_state(path.into());
        state.library.write().unwrap().writer = Some(writer.clone());
        let app = tauri::test::mock_builder()
            .manage(state)
            .invoke_handler(tauri::generate_handler![
                super::read_stored_pdf,
                super::read_stored_pdf_by_id,
                super::set_article_comment,
                super::set_article_trashed,
                super::super::entries::read_article_scope
            ])
            .build(crate::app_context())
            .unwrap();
        let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .build()
            .unwrap();
        let invoke = |cmd: &str, body: serde_json::Value| {
            tauri::test::get_ipc_response(
                &window,
                InvokeRequest {
                    cmd: cmd.into(),
                    callback: CallbackFn(0),
                    error: CallbackFn(1),
                    url: "tauri://localhost".parse().unwrap(),
                    body: body.into(),
                    headers: Default::default(),
                    invoke_key: tauri::test::INVOKE_KEY.into(),
                },
            )
        };
        let pdf = invoke("read_stored_pdf", serde_json::json!({ "url": url }))
            .unwrap()
            .deserialize::<serde_json::Value>()
            .unwrap();
        let id = pdf["pdfEntryId"].as_str().unwrap().to_owned();
        let read_pdf_by_id = |id: &str| {
            invoke("read_stored_pdf_by_id", serde_json::json!({ "id": id }))
                .unwrap()
                .deserialize::<serde_json::Value>()
                .unwrap()
        };
        assert_eq!(read_pdf_by_id(&id), pdf);
        assert!(read_pdf_by_id("../outside").is_null());
        let read = || {
            invoke("read_article_scope", serde_json::json!({ "id": id }))
                .unwrap()
                .deserialize::<serde_json::Value>()
                .unwrap()
        };
        assert!(read()["comment"].is_null());
        let comment = "Whole-PDF comment";
        invoke(
            "set_article_comment",
            serde_json::json!({ "id": id, "comment": comment }),
        )
        .unwrap();
        for color in [Some("blue"), Some("red"), None] {
            tauri::async_runtime::block_on(writer.set_entry_color(
                Tier::Interactive,
                id.clone(),
                color.map(str::to_owned),
            ))
            .unwrap();
            assert_eq!(read()["comment"], comment);
        }

        invoke(
            "set_article_trashed",
            serde_json::json!({ "id": id, "trashed": true }),
        )
        .unwrap();
        assert_eq!(read()["isTrashed"], true);
        let trashed_pdf = invoke("read_stored_pdf", serde_json::json!({ "url": url }))
            .unwrap()
            .deserialize::<serde_json::Value>()
            .unwrap();
        assert_eq!(trashed_pdf["pdfEntryId"], pdf["pdfEntryId"]);
        assert_eq!(trashed_pdf["pdfBase64"], pdf["pdfBase64"]);
        assert_eq!(read_pdf_by_id(&id), trashed_pdf);
        assert!(
            invoke(
                "set_article_comment",
                serde_json::json!({ "id": id, "comment": "Refused in Trash" }),
            )
            .is_err()
        );
        invoke(
            "set_article_trashed",
            serde_json::json!({ "id": id, "trashed": false }),
        )
        .unwrap();
        assert_eq!(read()["isTrashed"], false);
        assert_eq!(read()["comment"], comment);

        tauri::async_runtime::block_on(writer.shutdown());
        app.state::<super::AppState>()
            .library
            .write()
            .unwrap()
            .writer = None;
        assert_eq!(read()["comment"], comment);
        assert!(
            invoke(
                "set_article_comment",
                serde_json::json!({ "id": id, "comment": "Refused" })
            )
            .is_err()
        );
        assert_eq!(read()["comment"], comment);
        assert_eq!(pdfs::read(path, url).unwrap().unwrap().1, bytes);
    }
}

#[tauri::command]
pub(crate) async fn list_trashed_entries(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<xaga_core::types::Entry>, AppError> {
    xaga_core::persistence::entries::list_trashed_entries(&state.library_path())
        .await
        .map_err(AppError::from)
}

#[tauri::command]
pub(crate) async fn set_article_trashed(
    id: String,
    trashed: bool,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Article, AppError> {
    let writer = super::require_writer(&state)?;
    let library = state.library_path();
    writer.move_article(id.clone(), trashed).await?;
    state.reconcile_article_trash(id.clone()).await;
    let article = if trashed {
        match articles::read_trashed_article(&library, &id).await {
            Ok(article) => article,
            Err(xaga_core::persistence::entries::EntryError::NotFound) => {
                articles::read_article(&library, &id).await?
            }
            Err(error) => return Err(error.into()),
        }
    } else {
        articles::read_article(&library, &id).await?
    };
    Ok(article)
}

#[tauri::command]
pub(crate) async fn empty_trash(
    ids: Vec<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<String>, AppError> {
    let emptied = super::require_writer(&state)?.empty_trash(ids).await?;
    for feed in emptied.feeds {
        state.enqueue(Tier::Interactive, Message::Upsert(Payload::Feed(feed)));
    }
    for id in &emptied.articles {
        state.reconcile_article_trash(id.clone()).await;
    }
    Ok(emptied.articles)
}
