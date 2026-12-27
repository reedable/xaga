//! Session-only history of notifications accepted by the shared frontend sink.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Mutex;
use tauri::{Manager, State};

const MAX_GROUPS: usize = 500;
const MAX_BYTES: usize = 5 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct Notification {
    code: String,
    operation: Option<String>,
    target: Option<String>,
    message: String,
    #[cfg_attr(test, ts(inline))]
    severity: Severity,
    detail: String,
    diagnostic_id: Option<String>,
    #[cfg_attr(test, ts(inline))]
    feed_failure: Option<FeedFailure>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[cfg_attr(test, derive(ts_rs::TS))]
struct FeedFailure {
    id: String,
    title: String,
    code: String,
    message: String,
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
struct Group {
    id: String,
    #[serde(skip)]
    identity: [u8; 32],
    #[serde(skip)]
    payload_bytes: usize,
    #[serde(flatten)]
    notification: Notification,
    count: u64,
    first_at: u64,
    last_at: u64,
    truncated: bool,
}

#[derive(Default, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "ErrorConsoleSnapshot"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    #[cfg_attr(test, ts(inline))]
    groups: Vec<Group>,
    selected_id: Option<String>,
    revision: u64,
    #[serde(skip)]
    retained_bytes: usize,
}

#[cfg(test)]
impl Snapshot {
    /// An empty history and one with each kind of group, for the generated UI samples.
    pub(crate) fn samples() -> Vec<Self> {
        let group = |severity, feed_failure: Option<FeedFailure>| Group {
            id: "group".into(),
            identity: [0; 32],
            payload_bytes: 0,
            notification: Notification {
                code: "app:error".into(),
                operation: None,
                target: feed_failure.as_ref().map(|failure| failure.id.clone()),
                message: "Message".into(),
                severity,
                detail: String::new(),
                diagnostic_id: None,
                feed_failure,
            },
            count: 1,
            first_at: 1,
            last_at: 1,
            truncated: false,
        };
        let failure = FeedFailure {
            id: "feed".into(),
            title: "Feed".into(),
            code: "app:error".into(),
            message: "Message".into(),
        };
        vec![
            Self::default(),
            Self {
                groups: vec![
                    group(Severity::Error, None),
                    group(Severity::Warning, Some(failure)),
                ],
                selected_id: Some("group".into()),
                revision: 1,
                retained_bytes: 0,
            },
        ]
    }
}

#[derive(Default)]
pub(crate) struct ErrorConsole(Mutex<Snapshot>);

impl Snapshot {
    fn retain(&mut self, mut notification: Notification, now: u64) -> String {
        // Hash the complete identity before bounding display payloads. The key
        // remains bounded even when a caller submits an oversized target.
        let identity: [u8; 32] = Sha256::digest(
            serde_json::to_vec(&(
                &notification.code,
                &notification.operation,
                &notification.target,
                if notification.operation.is_none() || notification.target.is_none() {
                    Some(&notification.message)
                } else {
                    None
                },
            ))
            .unwrap(),
        )
        .into();
        // Bound each retained field; the aggregate limit below includes JSON escaping.
        let mut truncated = false;
        fn bound(value: &mut String, truncated: &mut bool) {
            let mut end = value.len().min(64 * 1024);
            while !value.is_char_boundary(end) {
                end -= 1;
            }
            if end < value.len() {
                value.truncate(end);
                *truncated = true;
            }
        }
        bound(&mut notification.code, &mut truncated);
        bound(&mut notification.message, &mut truncated);
        bound(&mut notification.detail, &mut truncated);
        for value in [
            &mut notification.operation,
            &mut notification.target,
            &mut notification.diagnostic_id,
        ]
        .into_iter()
        .flatten()
        {
            bound(value, &mut truncated);
        }
        if notification
            .feed_failure
            .as_ref()
            .is_some_and(|v| serde_json::to_vec(v).unwrap().len() > 64 * 1024)
        {
            notification.feed_failure = None;
            truncated = true;
        }
        let existing = self.groups.iter().position(|g| g.identity == identity);
        self.revision += 1;
        let mut group = if let Some(index) = existing {
            let previous = self.groups.remove(index);
            self.retained_bytes -= previous.payload_bytes;
            Group {
                notification,
                count: previous.count.saturating_add(1),
                last_at: now,
                truncated,
                ..previous
            }
        } else {
            Group {
                id: self.revision.to_string(),
                notification,
                identity,
                payload_bytes: 0,
                count: 1,
                first_at: now,
                last_at: now,
                truncated,
            }
        };
        group.payload_bytes = serde_json::to_vec(&group).unwrap().len();
        self.retained_bytes += group.payload_bytes;
        let id = group.id.clone();
        self.groups.push(group);
        while self.groups.len() > MAX_GROUPS
            || self.retained_bytes + self.groups.len().saturating_sub(1) + 2 > MAX_BYTES
        {
            self.retained_bytes -= self.groups.remove(0).payload_bytes;
        }
        if self
            .selected_id
            .as_ref()
            .is_some_and(|id| !self.groups.iter().any(|g| &g.id == id))
        {
            self.selected_id = None;
        }
        id
    }
}

#[tauri::command]
pub(crate) fn retain_error_notification(
    app: tauri::AppHandle,
    history: State<'_, ErrorConsole>,
    notification: Notification,
) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let id = history
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(notification, now);
    changed(&app);
    id
}

#[tauri::command]
pub(crate) fn read_error_console(history: State<'_, ErrorConsole>) -> Snapshot {
    history.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn changed(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("error-console") {
        crate::events::emit_error_console_changed(&window);
    }
}

#[tauri::command]
pub(crate) fn open_error_console(
    app: tauri::AppHandle,
    history: State<'_, ErrorConsole>,
    group_id: Option<String>,
) -> Result<(), String> {
    {
        let mut history = history.0.lock().unwrap_or_else(|e| e.into_inner());
        history.selected_id = group_id.filter(|id| history.groups.iter().any(|g| &g.id == id));
        history.revision += 1;
    }
    if let Some(window) = app.get_webview_window("error-console") {
        changed(&app);
        window.unminimize().map_err(|e| e.to_string())?;
        window.show().map_err(|e| e.to_string())?;
        return window.set_focus().map_err(|e| e.to_string());
    }
    let proxy = crate::ui_network::start(&app, "error-console").map_err(|e| e.to_string())?;
    let state = app.state::<crate::AppState>();
    let theme = state.theme.read().unwrap().clone();
    let xaga_colors = *state.xaga_colors.read().unwrap();
    let builder = tauri::WebviewWindowBuilder::new(
        &app,
        "error-console",
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("Error Console")
    .inner_size(800.0, 600.0)
    .visible(false)
    .initialization_script(crate::theme::theme_bootstrap_script(&theme, xaga_colors));
    let window = crate::ui_network::configure_window(builder, proxy.port)
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    crate::ui_network::retain_for_window(&window, proxy);
    window
        .set_background_color(Some(crate::theme::theme_background_color(&theme, &window)))
        .map_err(|e| e.to_string())?;
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(target: Option<&str>) -> Notification {
        Notification {
            code: "fixture:error".into(),
            operation: Some("save".into()),
            target: target.map(str::to_owned),
            message: "fixture message".into(),
            severity: Severity::Error,
            detail: String::new(),
            diagnostic_id: None,
            feed_failure: None,
        }
    }

    #[test]
    fn repeats_preserve_identity_first_time_and_latest_details() {
        let mut history = Snapshot::default();
        let id = history.retain(notification(Some("article-a")), 10);
        history.retain(notification(Some("article-b")), 11);
        let mut updated = notification(Some("article-a"));
        updated.message = "updated fixture message".into();
        updated.diagnostic_id = Some("latest-attempt".into());
        assert_eq!(history.retain(updated, 20), id);
        let group = history.groups.last().unwrap();
        assert_eq!((group.count, group.first_at, group.last_at), (2, 10, 20));
        assert_eq!(
            group.notification.diagnostic_id.as_deref(),
            Some("latest-attempt")
        );
        assert_eq!(history.groups.len(), 2);
        let mut different_operation = notification(Some("article-a"));
        different_operation.operation = Some("read".into());
        history.retain(different_operation, 21);
        assert_eq!(history.groups.len(), 3);
    }

    #[test]
    fn missing_metadata_requires_message_and_available_identity_to_match() {
        let mut history = Snapshot::default();
        let first = history.retain(notification(None), 1);
        assert_eq!(history.retain(notification(None), 2), first);
        let mut different = notification(None);
        different.message = "another message".into();
        assert_ne!(history.retain(different, 3), first);
        let mut no_operation = notification(None);
        no_operation.operation = None;
        assert_ne!(history.retain(no_operation, 4), first);
        assert_eq!(history.groups.len(), 3);
    }

    #[test]
    fn group_limit_evicts_least_recent_occurrence_and_expired_selection() {
        let mut history = Snapshot::default();
        let first = history.retain(notification(Some("first")), 1);
        let second = history.retain(notification(Some("second")), 2);
        history.selected_id = Some(second.clone());
        for n in 2..MAX_GROUPS {
            history.retain(notification(Some(&n.to_string())), n as u64);
        }
        history.retain(notification(Some("first")), 1000);
        history.retain(notification(Some("new")), 1001);
        assert_eq!(history.groups.len(), MAX_GROUPS);
        assert!(history.groups.iter().any(|g| g.id == first));
        assert!(!history.groups.iter().any(|g| g.id == second));
        assert!(history.selected_id.is_none());
    }

    #[test]
    fn byte_limit_includes_escaping_and_oversized_payload_is_bounded() {
        let mut history = Snapshot::default();
        for n in 0..100 {
            let mut large = notification(Some(&n.to_string()));
            large.detail = "\u{0000}".repeat(64 * 1024);
            history.retain(large, n);
        }
        assert!(history.groups.len() < 100);
        assert!(serde_json::to_vec(&history.groups).unwrap().len() <= MAX_BYTES);
        let mut oversized = notification(Some(&"界".repeat(MAX_BYTES)));
        oversized.message = "界".repeat(MAX_BYTES);
        oversized.detail = "x".repeat(MAX_BYTES * 2);
        let id = history.retain(oversized.clone(), 101);
        assert!(serde_json::to_vec(&history.groups).unwrap().len() <= MAX_BYTES);
        assert!(history.groups.last().unwrap().truncated);
        assert_eq!(history.retain(oversized, 102), id);
        assert_eq!(history.groups.last().unwrap().count, 2);
        assert!(serde_json::to_vec(&history.groups).unwrap().len() <= MAX_BYTES);
    }

    #[test]
    fn fresh_process_state_has_no_history() {
        let first = ErrorConsole::default();
        first.0.lock().unwrap().retain(notification(Some("a")), 1);
        assert!(ErrorConsole::default().0.lock().unwrap().groups.is_empty());
    }
}
