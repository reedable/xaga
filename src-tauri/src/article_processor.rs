use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use tauri::{AppHandle, Manager, Runtime, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::oneshot;
use xaga_core::atom::FeedHtml;

use crate::{
    article_diagnostics::ArticleLoadAttempt, article_loader::LoaderCapture, error::AppError,
};

const PAGE: &str = "article_processor.html";
const NO_ARTICLE_CONTENT: &str = "Could not extract article content";
const WINDOW_PREFIX: &str = "article_processor-";
static PROCESSOR_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProcessedArticle {
    title: String,
    markdown: String,
    favicon: Option<String>,
    #[cfg_attr(test, ts(type = "Record<string, string>"))]
    image_data: HashMap<String, String>,
}

#[cfg(test)]
impl ProcessedArticle {
    /// For the generated UI samples.
    pub(crate) fn sample() -> Self {
        Self {
            title: "Title".into(),
            markdown: "Text".into(),
            favicon: None,
            image_data: HashMap::from([("https://example.com/a.png".into(), "data:,".into())]),
        }
    }
}

#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProcessorCapture {
    use_declared_favicon: bool,
    url: String,
    html: String,
    #[cfg_attr(test, ts(inline))]
    favicon: Option<ProcessorFavicon>,
}

#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
struct ProcessorFavicon {
    url: String,
    data_uri: String,
}

#[cfg(test)]
impl ProcessorInput {
    /// A capture without and with a favicon, and a Feed, for the generated UI samples.
    pub(crate) fn samples() -> [Self; 3] {
        let favicon = ProcessorFavicon {
            url: "https://example.com/favicon.ico".into(),
            data_uri: "data:,".into(),
        };
        let [plain, with_favicon] = [None, Some(favicon)].map(|favicon| {
            Self::Article(ProcessorCapture {
                use_declared_favicon: favicon.is_none(),
                url: "https://example.com/".into(),
                html: "<html></html>".into(),
                favicon,
            })
        });
        let feed = Self::Feed(FeedHtml {
            text: vec!["Title".into()],
            html: vec!["<p>Summary</p>".into()],
        });
        [plain, with_favicon, feed]
    }
}

/// What a processor window reads: a captured page, or the HTML of a fetched Feed.
#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub(crate) enum ProcessorInput {
    Article(ProcessorCapture),
    Feed(FeedHtml),
}

enum ProcessorResult {
    Article {
        phases: Vec<String>,
        article: Option<ProcessedArticle>,
    },
    /// `None` when DOMPurify failed.
    Feed(Option<FeedHtml>),
}

#[derive(Default)]
pub(crate) struct PendingProcessors(Mutex<HashMap<String, PendingProcessor>>);

struct PendingProcessor {
    input: Option<ProcessorInput>,
    result: oneshot::Sender<ProcessorResult>,
}

struct ProcessorRequest<R: Runtime> {
    app: AppHandle<R>,
    label: String,
}

impl<R: Runtime> Drop for ProcessorRequest<R> {
    fn drop(&mut self) {
        self.app
            .state::<PendingProcessors>()
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.label);
        if let Some(window) = self.app.get_webview_window(&self.label) {
            let _ = window.destroy();
        }
    }
}

/// Extracts the article from a load's capture. A visible window can first show a
/// page without an article, such as a bot check, and then load the article. Until
/// `deadline`, a page without an article gives way to the window's next page.
pub(crate) async fn process_loader_capture(
    app: &AppHandle,
    attempt: &ArticleLoadAttempt,
    url: &str,
    mut capture: LoaderCapture,
    deadline: tokio::time::Instant,
    use_declared_favicon: bool,
) -> Result<(String, ProcessedArticle), AppError> {
    loop {
        // Held during extraction, so a page that loads meanwhile is not missed.
        let next = capture.next.take();
        let error = match process_capture(
            app,
            attempt,
            url,
            capture.html,
            capture.favicon,
            capture.favicon_data,
            use_declared_favicon,
        )
        .await
        {
            Ok(article) => return Ok((capture.mime_type, article)),
            Err(error) => error,
        };
        let has_no_article =
            matches!(&error, AppError::ArticleProcessing(reason) if reason == NO_ARTICLE_CONTENT);
        let Some(next) = next.filter(|_| has_no_article && tokio::time::Instant::now() < deadline)
        else {
            return Err(error);
        };
        capture = match next.receive(app, deadline, attempt).await {
            Some(capture) => capture,
            None if attempt.is_cancelled() => {
                return Err(AppError::Message("load cancelled".into()));
            }
            None => return Err(error),
        };
    }
}

pub(crate) async fn process_capture<R: Runtime>(
    app: &AppHandle<R>,
    attempt: &ArticleLoadAttempt,
    url: &str,
    html: String,
    favicon: Option<String>,
    favicon_data: Option<String>,
    use_declared_favicon: bool,
) -> Result<ProcessedArticle, AppError> {
    let capture = ProcessorCapture {
        use_declared_favicon,
        url: url.into(),
        html,
        favicon: favicon
            .zip(favicon_data)
            .map(|(url, data_uri)| ProcessorFavicon { url, data_uri }),
    };
    attempt.add_started_event("extract");
    let result = process(app, attempt, capture).await;
    match &result {
        Ok(_) => attempt.add_succeeded_event("extract"),
        Err(error) if !attempt.is_cancelled() => {
            attempt.add_failed_event(&attempt.get_last_step(), error.code(), &error.to_string());
        }
        Err(_) => {}
    }
    result
}

async fn process<R: Runtime>(
    app: &AppHandle<R>,
    attempt: &ArticleLoadAttempt,
    capture: ProcessorCapture,
) -> Result<ProcessedArticle, AppError> {
    if attempt.is_cancelled() {
        return Err(AppError::Message("load cancelled".into()));
    }
    let id = attempt.get_id();
    let result = tokio::select! {
        biased;
        _ = attempt.cancelled() => return Err(AppError::Message("load cancelled".into())),
        result = run_window(app, &id, ProcessorInput::Article(capture)) => result?,
    };
    let ProcessorResult::Article { phases, article } = result else {
        return Err(AppError::Unauthorized);
    };

    let mut phases = phases.iter().peekable();
    while let Some(phase) = phases.next() {
        attempt.add_started_event(phase);
        if phases.peek().is_some() || article.is_some() {
            attempt.add_succeeded_event(phase);
        }
    }
    article.ok_or_else(|| AppError::ArticleProcessing(NO_ARTICLE_CONTENT.into()))
}

/// Runs the HTML of one fetched Feed through DOMPurify.
pub(crate) async fn sanitize_feed<R: Runtime>(
    app: &AppHandle<R>,
    feed: FeedHtml,
) -> Result<FeedHtml, String> {
    match run_window(app, "feed", ProcessorInput::Feed(feed)).await {
        Ok(ProcessorResult::Feed(Some(feed))) => Ok(feed),
        Ok(_) => Err("DOMPurify could not sanitize the Feed".into()),
        Err(error) => Err(error.to_string()),
    }
}

/// Opens a processor window for `input` and returns its result. Dropping the future closes
/// the window.
async fn run_window<R: Runtime>(
    app: &AppHandle<R>,
    name: &str,
    input: ProcessorInput,
) -> Result<ProcessorResult, AppError> {
    let bundled_origin = if cfg!(any(windows, target_os = "android")) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    let origin = tauri::is_dev()
        .then_some(app.config().build.dev_url.as_ref())
        .flatten()
        .map_or(bundled_origin, tauri::Url::as_str);
    let page = tauri::Url::parse(origin)
        .and_then(|origin| origin.join(PAGE))
        .map_err(|error| AppError::ArticleProcessing(error.to_string()))?;
    let request_id = PROCESSOR_COUNTER.fetch_add(1, Ordering::Relaxed);
    let label = format!("{WINDOW_PREFIX}{name}-{request_id}");
    let (tx, rx) = oneshot::channel();
    app.state::<PendingProcessors>()
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(
            label.clone(),
            PendingProcessor {
                input: Some(input),
                result: tx,
            },
        );
    let request = ProcessorRequest {
        app: app.clone(),
        label,
    };
    WebviewWindowBuilder::new(app, &request.label, WebviewUrl::App(PAGE.into()))
        .visible(false)
        // Building a focused window brings Xaga to the front, even when it is hidden.
        .focused(false)
        .incognito(true)
        .on_navigation(move |url| *url == page)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .build()
        .map_err(|error| {
            AppError::ArticleProcessing(format!("Could not open article processor: {error}"))
        })?;

    tokio::time::timeout(Duration::from_secs(30), rx)
        .await
        .map_err(|_| AppError::ArticleProcessing("Article processing timed out".into()))?
        .map_err(|_| {
            AppError::ArticleProcessing("Article processor closed before returning a result".into())
        })
}

#[tauri::command]
pub(crate) async fn read_processor_capture<R: Runtime>(
    window: WebviewWindow<R>,
    pending: State<'_, PendingProcessors>,
) -> Result<ProcessorInput, AppError> {
    pending
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get_mut(window.label())
        .and_then(|request| request.input.take())
        .ok_or(AppError::Unauthorized)
}

#[tauri::command]
pub(crate) async fn receive_processed_article<R: Runtime>(
    window: WebviewWindow<R>,
    pending: State<'_, PendingProcessors>,
    phases: Vec<String>,
    article: Option<ProcessedArticle>,
) -> Result<(), AppError> {
    const PHASES: &[&str] = &["parse", "readability", "images", "sanitize", "markdown"];
    if !window.label().starts_with(WINDOW_PREFIX)
        || !phases
            .iter()
            .map(String::as_str)
            .eq(PHASES.iter().copied().take(phases.len()))
        || (article.is_some() && phases.len() != PHASES.len())
    {
        return Err(AppError::Unauthorized);
    }
    finish(
        &window,
        &pending,
        ProcessorResult::Article { phases, article },
    )
}

#[tauri::command]
pub(crate) async fn receive_sanitized_feed<R: Runtime>(
    window: WebviewWindow<R>,
    pending: State<'_, PendingProcessors>,
    feed: Option<FeedHtml>,
) -> Result<(), AppError> {
    finish(&window, &pending, ProcessorResult::Feed(feed))
}

/// Accepts one result from a window, after it has read its input.
fn finish<R: Runtime>(
    window: &WebviewWindow<R>,
    pending: &PendingProcessors,
    result: ProcessorResult,
) -> Result<(), AppError> {
    let mut requests = pending.0.lock().unwrap_or_else(|error| error.into_inner());
    if !requests
        .get(window.label())
        .is_some_and(|request| request.input.is_none())
    {
        return Err(AppError::Unauthorized);
    }
    let request = requests
        .remove(window.label())
        .ok_or(AppError::Unauthorized)?;
    let _ = request.result.send(result);
    Ok(())
}
