//! Bounded, local article diagnostics. Remote pages may report only enumerated
//! milestones for their own pending loader; they cannot submit log text.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const MAX_ATTEMPTS: usize = 32;
const MAX_EVENTS: usize = 128;
const NAVIGATION_REQUESTED: &str = "navigation requested; not a verified redirect hop";
static ATTEMPT_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub(crate) enum ArticleDiagnosticOutcome {
    Started,
    Succeeded,
    Failed,
    Warning,
    Skipped,
    Cancelled,
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
struct ArticleDiagnosticEvent {
    elapsed_ms: u128,
    source: String,
    step: String,
    outcome: ArticleDiagnosticOutcome,
    code: String,
    detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    download: Option<DownloadDiagnostic>,
}

impl ArticleDiagnosticEvent {
    fn is_image_event(&self) -> bool {
        self.step == "image_capture" || self.code.starts_with("image:")
    }

    /// Shows how far the page got: started, finished, or settled.
    fn is_page_milestone(&self) -> bool {
        match self.source.as_str() {
            "loader" => matches!(self.step.as_str(), "script" | "page_load" | "dom_settle"),
            "native" => self.step == "navigation" && !self.detail.starts_with(NAVIGATION_REQUESTED),
            _ => false,
        }
    }
}

/// Native observations only. URL paths/queries and filenames can be sensitive.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct DownloadDiagnostic {
    pub loader_label: String,
    pub source_url: String,
    pub current_url: Option<String>,
    pub download_url: String,
    pub destination: Option<String>,
    pub success: Option<bool>,
}

impl DownloadDiagnostic {
    /// Collect callback evidence without requiring a committed document URL.
    pub(crate) fn from_download<R: tauri::Runtime>(
        webview: &tauri::Webview<R>,
        source_url: &str,
        download_url: &tauri::Url,
        destination: Option<String>,
        success: Option<bool>,
    ) -> Self {
        Self {
            loader_label: webview.label().to_owned(),
            source_url: source_url.to_owned(),
            // A download can precede the first document commit. Wry 0.57's
            // url() unwraps WebKit's absent URL; `.ok()` cannot catch that panic.
            current_url: None,
            download_url: download_url.to_string(),
            destination,
            success,
        }
    }
}

fn bounded_download_text(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(4096)
        .collect()
}

fn diagnostic_url(value: &str) -> String {
    match tauri::Url::parse(value) {
        Ok(mut url) if matches!(url.scheme(), "http" | "https") => {
            let _ = url.set_username("");
            let _ = url.set_password(None);
            url.set_fragment(None);
            bounded_download_text(url.as_str())
        }
        _ => "[non-HTTP URL omitted]".into(),
    }
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArticleDiagnostic {
    id: String,
    started_at_ms: u128,
    mode: String,
    outcome: Option<ArticleDiagnosticOutcome>,
    #[cfg_attr(test, ts(as = "Vec<ArticleDiagnosticEvent>", inline))]
    events: VecDeque<ArticleDiagnosticEvent>,
    dropped_events: usize,
}

#[cfg(test)]
impl ArticleDiagnostic {
    /// Records with and without events, for the generated UI samples.
    pub(crate) fn samples() -> Vec<Self> {
        let event = |download| ArticleDiagnosticEvent {
            elapsed_ms: 1,
            source: "native".into(),
            step: "fetch".into(),
            outcome: ArticleDiagnosticOutcome::Started,
            code: "code".into(),
            detail: String::new(),
            download,
        };
        let download = DownloadDiagnostic {
            loader_label: "loader-1".into(),
            source_url: "https://example.com/".into(),
            current_url: None,
            download_url: "https://example.com/a.pdf".into(),
            destination: None,
            success: Some(true),
        };
        let record = |outcome, events: Vec<_>| Self {
            id: "diagnostic".into(),
            started_at_ms: 1,
            mode: "load".into(),
            outcome,
            events: events.into(),
            dropped_events: 0,
        };
        vec![
            record(None, vec![]),
            record(
                Some(ArticleDiagnosticOutcome::Failed),
                vec![event(None), event(Some(download))],
            ),
        ]
    }
}

struct ArticleLoadState {
    cancelled: bool,
    cancel_signal: Arc<tokio::sync::Notify>,
    started: Instant,
    diagnostic: ArticleDiagnostic,
    /// Navigation requests combined in the last event; 0 when it is another event.
    navigation_request_count: usize,
}
#[derive(Clone)]
pub(crate) struct ArticleLoadAttempt(Arc<Mutex<ArticleLoadState>>);
#[derive(Default)]
pub(crate) struct ArticleDiagnostics(Mutex<VecDeque<ArticleLoadAttempt>>);

/// Remove complete URL tokens rather than trying to enumerate secret query
/// parameter names. Diagnostic callers never pass content or request headers.
pub(crate) fn sanitize_detail(value: &str) -> String {
    value
        .split_whitespace()
        .take(100)
        .map(|word| {
            if word.contains("://") || word.starts_with("data:") {
                "[url omitted]".to_owned()
            } else {
                word.chars().filter(|c| !c.is_control()).take(160).collect()
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
        .chars()
        .take(1024)
        .collect()
}

impl ArticleDiagnostics {
    pub(crate) fn create_attempt(&self, mode: &str) -> ArticleLoadAttempt {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let attempt = ArticleLoadAttempt(Arc::new(Mutex::new(ArticleLoadState {
            cancelled: false,
            cancel_signal: Arc::new(tokio::sync::Notify::new()),
            started: Instant::now(),
            diagnostic: ArticleDiagnostic {
                id: format!(
                    "{now:x}-{:x}",
                    ATTEMPT_COUNTER.fetch_add(1, Ordering::Relaxed)
                ),
                started_at_ms: now,
                mode: sanitize_detail(mode),
                outcome: None,
                events: VecDeque::new(),
                dropped_events: 0,
            },
            navigation_request_count: 0,
        })));
        let mut attempts = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if attempts.len() == MAX_ATTEMPTS {
            attempts.pop_front();
        }
        attempts.push_back(attempt.clone());
        attempt
    }
    pub(crate) fn get_attempt(&self, id: &str) -> Option<ArticleLoadAttempt> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|t| t.get_id() == id)
            .cloned()
    }
}
impl ArticleLoadAttempt {
    pub(crate) fn cancel(&self) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.cancelled = true;
        state.cancel_signal.notify_waiters();
    }
    pub(crate) async fn cancelled(&self) {
        let signal = self
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .cancel_signal
            .clone();
        let notified = signal.notified();
        if !self.is_cancelled() {
            notified.await;
        }
    }
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).cancelled
    }
    pub(crate) fn get_id(&self) -> String {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .diagnostic
            .id
            .clone()
    }
    pub(crate) fn get_diagnostic(&self) -> ArticleDiagnostic {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .diagnostic
            .clone()
    }
    pub(crate) fn add_event(
        &self,
        source: &str,
        step: &str,
        outcome: ArticleDiagnosticOutcome,
        code: &str,
        detail: &str,
    ) {
        self.record_event(source, step, outcome, code, detail, None);
    }

    /// Combine consecutive requests in one event. Every frame's navigation arrives
    /// here, so a page with many frames would otherwise fill the record.
    pub(crate) fn record_navigation_request(&self) {
        {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if state.navigation_request_count > 0 {
                state.navigation_request_count += 1;
                let detail = format!(
                    "{NAVIGATION_REQUESTED}; count={}; last at {} ms",
                    state.navigation_request_count,
                    state.started.elapsed().as_millis()
                );
                if let Some(event) = state.diagnostic.events.back_mut() {
                    event.detail = detail;
                }
                return;
            }
        }
        self.add_event(
            "native",
            "navigation",
            ArticleDiagnosticOutcome::Started,
            "",
            NAVIGATION_REQUESTED,
        );
    }

    pub(crate) fn record_download(
        &self,
        requested: bool,
        accepted: bool,
        mut download: DownloadDiagnostic,
    ) {
        download.loader_label = bounded_download_text(&download.loader_label);
        download.source_url = diagnostic_url(&download.source_url);
        download.current_url = download.current_url.map(|url| diagnostic_url(&url));
        download.download_url = diagnostic_url(&download.download_url);
        download.destination = download
            .destination
            .map(|path| bounded_download_text(&path));
        self.record_event(
            "native",
            if requested { "download_requested" } else { "download_finished" },
            if requested && accepted {
                ArticleDiagnosticOutcome::Started
            } else if !requested && download.success == Some(true) {
                ArticleDiagnosticOutcome::Succeeded
            } else {
                ArticleDiagnosticOutcome::Warning
            },
            if requested { if accepted { "article:download-accepted" } else { "article:download-rejected" } } else { "article:download-finished" },
            if requested { if accepted { "Download accepted into private staging; byte validation required before persistence" } else { "Download rejected; no registered consumer accepted this resource" } }
            else { "Completion reported by runtime; validation and persistence are separate steps" },
            Some(download),
        );
    }

    fn record_event(
        &self,
        source: &str,
        step: &str,
        outcome: ArticleDiagnosticOutcome,
        code: &str,
        detail: &str,
        download: Option<DownloadDiagnostic>,
    ) {
        let mut attempt = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(source, "frontend" | "native")
            && step == "attempt"
            && !matches!(outcome, ArticleDiagnosticOutcome::Started)
        {
            attempt.diagnostic.outcome = Some(outcome.clone());
        }
        // Preserve the beginning and newest events; bound both memory and log
        // output from noisy pages. Terminal events are still retained.
        if attempt.diagnostic.events.len() >= MAX_EVENTS {
            // Preserve page milestones and image events when other events fill the
            // buffer. A visible window can keep adding milestones, so those go before
            // image events. Loader reports already have a separate 64-event cap.
            let find_oldest = |is_evictable: fn(&ArticleDiagnosticEvent) -> bool| {
                attempt
                    .diagnostic
                    .events
                    .iter()
                    .skip(1)
                    .position(is_evictable)
                    .map(|index| index + 1)
            };
            let index = find_oldest(|event| !event.is_image_event() && !event.is_page_milestone())
                .or_else(|| find_oldest(|event| !event.is_image_event()))
                .unwrap_or(1);
            attempt.diagnostic.events.remove(index);
            attempt.diagnostic.dropped_events += 1;
        }
        let event = ArticleDiagnosticEvent {
            elapsed_ms: attempt.started.elapsed().as_millis(),
            source: sanitize_detail(source),
            step: sanitize_detail(step),
            outcome,
            code: sanitize_detail(code),
            detail: sanitize_detail(detail),
            download,
        };
        if attempt.diagnostic.dropped_events == 0
            || matches!(
                event.outcome,
                ArticleDiagnosticOutcome::Failed | ArticleDiagnosticOutcome::Cancelled
            )
        {
            // Download evidence names the article and stays in memory for Copy Diagnostics.
            let logged = ArticleDiagnosticEvent {
                download: None,
                ..event.clone()
            };
            log::info!(target: "xaga_lib::article_diagnostics", "article_diagnostic {}", serde_json::json!({"attemptId": attempt.diagnostic.id, "mode": attempt.diagnostic.mode, "event": logged}));
        }
        attempt.navigation_request_count = usize::from(event.detail == NAVIGATION_REQUESTED);
        attempt.diagnostic.events.push_back(event);
    }
    pub(crate) fn add_started_event(&self, step: &str) {
        self.add_event("native", step, ArticleDiagnosticOutcome::Started, "", "");
    }
    pub(crate) fn add_succeeded_event(&self, step: &str) {
        self.add_event("native", step, ArticleDiagnosticOutcome::Succeeded, "", "");
    }
    pub(crate) fn add_failed_event(&self, step: &str, code: &str, detail: &str) {
        self.add_event(
            "native",
            step,
            ArticleDiagnosticOutcome::Failed,
            code,
            detail,
        );
    }
    pub(crate) fn is_failure_recorded(&self) -> bool {
        self.get_diagnostic()
            .events
            .iter()
            .any(|event| matches!(event.outcome, ArticleDiagnosticOutcome::Failed))
    }
    pub(crate) fn get_last_step(&self) -> String {
        self.get_diagnostic()
            .events
            .iter()
            .rev()
            .find(|e| e.source == "native" || e.source == "loader")
            .map(|e| e.step.clone())
            .unwrap_or_else(|| "navigation".into())
    }
}

/// Accept fixed vocabulary and codes, never arbitrary frontend exception text.
pub(crate) fn validate_event(step: &str, code: &str) -> Result<(), ()> {
    if ![
        "attempt",
        "lookup",
        "read",
        "fetch",
        "parse",
        "readability",
        "images",
        "sanitize",
        "markdown",
        "create",
        "save",
        "readback",
        "pdf_decode",
        "render",
        "extract",
    ]
    .contains(&step)
        || code.len() > 80
        || !code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:".contains(&b))
    {
        return Err(());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_evidence_is_bounded_and_preserves_request_identity() {
        let diagnostics = ArticleDiagnostics::default();
        let attempt = diagnostics.create_attempt("load");
        for _ in 0..140 {
            attempt.record_download(
                true,
                false,
                DownloadDiagnostic {
                    loader_label: "loader-7".into(),
                    source_url: "https://example.org/article".into(),
                    current_url: Some("data:text/html,private-content".into()),
                    download_url: "https://user:password@example.org/file?token=investigate#secret"
                        .into(),
                    destination: Some(format!("/Downloads/{}\n", "x".repeat(5000))),
                    success: None,
                },
            );
        }
        let record = attempt.get_diagnostic();
        assert_eq!(record.events.len(), MAX_EVENTS);
        assert_eq!(record.dropped_events, 12);
        let event = record.events.back().unwrap();
        assert_eq!(event.code, "article:download-rejected");
        let evidence = event.download.as_ref().unwrap();
        assert_eq!(
            evidence.download_url,
            "https://example.org/file?token=investigate"
        );
        assert_eq!(
            evidence.current_url.as_deref(),
            Some("[non-HTTP URL omitted]")
        );
        assert_eq!(evidence.destination.as_ref().unwrap().len(), 4096);
        assert!(evidence.success.is_none());
        assert!(
            diagnostics
                .create_attempt("other")
                .get_diagnostic()
                .events
                .is_empty()
        );
    }
    #[test]
    fn bounds_and_isolates_attempts() {
        let diagnostics = ArticleDiagnostics::default();
        let a = diagnostics.create_attempt("load");
        let b = diagnostics.create_attempt("load");
        for _ in 0..200 {
            a.add_started_event("capture");
        }
        a.add_failed_event("capture", "timeout", "no acknowledgement");
        assert_eq!(a.get_diagnostic().events.len(), MAX_EVENTS);
        assert_eq!(a.get_diagnostic().dropped_events, 73);
        assert!(b.get_diagnostic().events.is_empty());
        assert_eq!(a.get_diagnostic().events.back().unwrap().code, "timeout");
        for _ in 0..MAX_ATTEMPTS {
            diagnostics.create_attempt("load");
        }
        assert!(diagnostics.get_attempt(&a.get_id()).is_none());
    }
    #[test]
    fn navigation_noise_preserves_image_decisions_and_results() {
        let diagnostics = ArticleDiagnostics::default();
        let attempt = diagnostics.create_attempt("load");
        attempt.add_started_event("fetch");
        attempt.add_event(
            "native",
            "image_capture",
            ArticleDiagnosticOutcome::Started,
            "image:enabled",
            "",
        );
        attempt.add_event(
            "loader",
            "image_capture",
            ArticleDiagnosticOutcome::Started,
            "image:attempted",
            "",
        );
        attempt.add_event(
            "loader",
            "images",
            ArticleDiagnosticOutcome::Succeeded,
            "image:captured",
            "",
        );
        for _ in 0..500 {
            attempt.add_started_event("navigation");
        }
        let record = attempt.get_diagnostic();
        assert_eq!(record.events.len(), MAX_EVENTS);
        for code in ["image:enabled", "image:attempted", "image:captured"] {
            assert!(record.events.iter().any(|event| event.code == code));
        }
    }
    #[test]
    fn consecutive_navigation_requests_share_an_event() {
        let diagnostics = ArticleDiagnostics::default();
        let attempt = diagnostics.create_attempt("load");
        for _ in 0..500 {
            attempt.record_navigation_request();
        }
        attempt.add_event(
            "loader",
            "page_load",
            ArticleDiagnosticOutcome::Succeeded,
            "",
            "",
        );
        attempt.record_navigation_request();
        attempt.record_navigation_request();
        let record = attempt.get_diagnostic();
        let steps: Vec<_> = record.events.iter().map(|e| e.step.as_str()).collect();
        assert_eq!(steps, ["navigation", "page_load", "navigation"]);
        assert!(record.events[0].detail.contains("count=500;"));
        assert!(record.events[2].detail.contains("count=2;"));
        assert_eq!(record.dropped_events, 0);
    }
    #[test]
    fn overflow_preserves_page_milestones() {
        let diagnostics = ArticleDiagnostics::default();
        let attempt = diagnostics.create_attempt("load");
        attempt.add_started_event("fetch");
        for (source, step, detail) in [
            ("native", "navigation", "Started"),
            ("loader", "script", ""),
            ("loader", "page_load", ""),
            ("native", "navigation", "Finished"),
            ("loader", "dom_settle", ""),
        ] {
            attempt.add_event(
                source,
                step,
                ArticleDiagnosticOutcome::Succeeded,
                "",
                detail,
            );
        }
        // Alternating events cannot be combined, so they overflow the record.
        for _ in 0..200 {
            attempt.record_navigation_request();
            attempt.add_event(
                "proxy",
                "network",
                ArticleDiagnosticOutcome::Warning,
                "proxy:dns",
                "",
            );
        }
        let record = attempt.get_diagnostic();
        assert_eq!(record.events.len(), MAX_EVENTS);
        assert!(record.dropped_events > 0);
        let kept: Vec<_> = record
            .events
            .iter()
            .filter(|event| event.is_page_milestone())
            .map(|event| (event.step.as_str(), event.detail.as_str()))
            .collect();
        assert_eq!(
            kept,
            [
                ("navigation", "Started"),
                ("script", ""),
                ("page_load", ""),
                ("navigation", "Finished"),
                ("dom_settle", ""),
            ]
        );
    }
    #[test]
    fn removes_urls_controls_and_bounds_detail() {
        let result = sanitize_detail(
            "request (https://user:password@host/path?token=secret#fragment) failed\nnow",
        );
        assert_eq!(result, "request [url omitted] failed now");
        assert!(sanitize_detail(&"x".repeat(5000)).len() <= 1024);
    }
}
