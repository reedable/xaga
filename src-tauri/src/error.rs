//! Tauri command to webview error type
//!
//! Wraps `xaga_core::error::DomainError` and adds app-layer failures
//! (read-only refusal, unauthorized command, unsupported download, stale settings view).
//!
//! Serializes as `{ code, message, detail }`:
//! - `code` — stable identifier the UI switches on. Mirrored in
//!   `src/platform/errors.ts`.
//! - `message` — user-safe sentence. The only field the UI may show.
//! - `detail` — full technical text. Console/log only, never shown to a user.
//!
//! `Message` receives ad-hoc string errors through `From<String>`; user-actionable
//! failures use typed variants.

use serde::{Serialize, Serializer};
use xaga_core::embeddings::EmbeddingsError;
use xaga_core::error::DomainError;
use xaga_core::library_writer::WriterError;
use xaga_core::network_proxy::ProxyError;
use xaga_core::persistence::bookmarks::BookmarksError;
use xaga_core::persistence::entries::EntryError;
use xaga_core::persistence::feeds::FeedError;
use xaga_core::persistence::topics::TopicsError;
use xaga_core::query::entities::EntityError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum AppError {
    #[error(transparent)]
    Domain(#[from] DomainError),
    /// A library write was refused because this instance has no library writer.
    #[error("this library is open in read-only mode")]
    ReadOnly,
    #[error("document indexing is disabled")]
    IndexingDisabled,
    #[error("library read handle unavailable")]
    LibraryReadUnavailable,
    /// A command was invoked from a window not permitted to call it.
    #[error("command not available from this window")]
    Unauthorized,
    /// Downloaded bytes failed validation; the payload is log-only detail.
    #[error("Download format is unsupported: {0}")]
    UnsupportedDownload(String),
    #[error("Article processing failed: {0}")]
    ArticleProcessing(String),
    #[error("IndexedDB restriction could not be enforced")]
    IndexedDbPolicyUnavailable,
    /// A page redirected more times than the maximum redirects setting allows.
    #[error("the page redirected too many times")]
    TooManyRedirects,
    /// A settings write raced another xaga process; the in-memory mirrors were
    /// refreshed and the caller should retry.
    #[error("settings changed by another xaga process; view refreshed — retry")]
    SettingsStaleView,
    #[error("another xaga process holds the account lock")]
    SettingsBusy,
    #[error("import file exceeds the configured size limit")]
    ImportTooLarge,
    #[error("import size limit must be positive whole MiB and exactly representable in bytes")]
    InvalidImportLimit,
    #[error("invalid fetch setting value")]
    InvalidFetchSetting,
    #[error("website data remains after clearing")]
    WebsiteDataRemains,
    /// Transitional catch-all for ad-hoc string errors not yet promoted to a
    /// typed variant. The string is log-only detail.
    #[error("{0}")]
    Message(String),
}

impl AppError {
    /// The stable code the UI matches on — mirrored in `src/platform/errors.ts`.
    /// Core failures delegate to their `DomainError` code.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            AppError::Domain(e) => e.code(),
            AppError::ReadOnly => "library:read-only",
            AppError::IndexingDisabled => "library:indexing-disabled",
            AppError::LibraryReadUnavailable => "library:read-unavailable",
            AppError::Unauthorized => "command:unauthorized",
            AppError::UnsupportedDownload(_) => "article:unsupported-download",
            AppError::ArticleProcessing(_) => "article:processing",
            AppError::IndexedDbPolicyUnavailable => "article:indexed-db-policy",
            AppError::TooManyRedirects => "article:too-many-redirects",
            AppError::SettingsStaleView => "settings:stale-view",
            AppError::SettingsBusy => "settings:busy",
            AppError::ImportTooLarge => "import:too-large",
            AppError::InvalidImportLimit => "settings:invalid-import-limit",
            AppError::InvalidFetchSetting => "settings:invalid-fetch-setting",
            AppError::WebsiteDataRemains => "website-data:remains",
            AppError::Message(_) => "app:error",
        }
    }

    /// A generic, user-safe message. Full detail stays in `Display`.
    pub(crate) fn user_message(&self) -> &'static str {
        match self {
            AppError::Domain(e) => e.user_message(),
            AppError::ReadOnly => "This library is open in read-only mode.",
            AppError::IndexingDisabled => "Enable document indexing to use this feature.",
            AppError::LibraryReadUnavailable => {
                "Library counts and memberships are unavailable. Retry the upgrade or reopen Xaga."
            }
            AppError::Unauthorized => "This action isn't available here.",
            AppError::UnsupportedDownload(_) => "This download’s format isn’t supported.",
            AppError::ArticleProcessing(_) => {
                "Xaga couldn’t process this article. Try loading it again."
            }
            AppError::IndexedDbPolicyUnavailable => {
                "Xaga stopped this load because WebKit couldn’t keep IndexedDB off."
            }
            AppError::TooManyRedirects => {
                "This page redirected too many times. To follow more redirects, increase Maximum redirects in Settings → Security."
            }
            AppError::SettingsStaleView => {
                "Settings changed in another xaga window — please try again."
            }
            AppError::SettingsBusy => {
                "Another xaga instance is busy. Please try saving settings again later."
            }
            AppError::ImportTooLarge => {
                "This file exceeds the import size limit. Increase Maximum import file size in Settings → General, or import a smaller file."
            }
            AppError::InvalidImportLimit => "Enter a positive whole number of MiB.",
            AppError::InvalidFetchSetting => {
                "Enter a whole number within the setting’s supported range."
            }
            AppError::WebsiteDataRemains => {
                "Some website data couldn’t be cleared. Close any website windows and try again."
            }
            AppError::Message(_) => "Something went wrong.",
        }
    }
}

/// The long tail of stringified errors funnels into `Message`, keeping existing
/// `.map_err(|e| e.to_string())?` sites valid once a signature moves to `AppError`.
impl From<String> for AppError {
    fn from(s: String) -> Self {
        AppError::Message(s)
    }
}

impl From<&str> for AppError {
    fn from(s: &str) -> Self {
        AppError::Message(s.to_string())
    }
}

/// Each subsystem error converts straight to `AppError` (via `DomainError`), so
/// `?` in a command body propagates the typed code without a `.map_err`.
macro_rules! app_from_domain {
    ($($t:ty),* $(,)?) => {
        $(impl From<$t> for AppError {
            fn from(e: $t) -> Self {
                AppError::Domain(DomainError::from(e))
            }
        })*
    };
}
app_from_domain!(
    xaga_core::tags::TagsError,
    xaga_core::pins::PinsError,
    xaga_core::smart_folders::SmartFolderError,
    EntryError,
    FeedError,
    EmbeddingsError,
    TopicsError,
    BookmarksError,
    EntityError,
    WriterError,
    ProxyError,
);

/// The owned, `Clone` wire shape of an error: `{ code, message, detail }`.
///
/// `AppError` itself can't be `Clone` (it wraps non-`Clone` foreign errors like
/// `reqwest::Error`), so event payloads that need `Clone` — the import/export
/// [`crate::events::Outcome`] — carry this instead. It serializes identically to
/// a directly-returned `AppError`, so the webview sees one shape on both
/// channels. `message` is the only user-facing field; `detail` is log-only.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct SerializedError {
    #[serde(rename = "diagnosticId", skip_serializing_if = "Option::is_none")]
    pub(crate) diagnostic_id: Option<String>,
    pub(crate) code: &'static str,
    pub(crate) message: std::borrow::Cow<'static, str>,
    pub(crate) detail: String,
}

impl AppError {
    /// Import/export diagnostics have already been logged natively.
    pub(crate) fn import_export_error(&self) -> SerializedError {
        SerializedError {
            detail: String::new(),
            ..self.serialized()
        }
    }

    /// The owned wire shape, for event payloads that need `Clone`.
    pub(crate) fn serialized(&self) -> SerializedError {
        use xaga_core::pins::PinsError::DuplicateGroupPath;
        let message = match self {
            Self::Domain(
                DomainError::Pins(DuplicateGroupPath(path))
                | DomainError::Writer(WriterError::Pins(DuplicateGroupPath(path))),
            ) => {
                let path = path
                    .iter()
                    .map(|title| format!("{title:?}"))
                    .collect::<Vec<_>>()
                    .join(" / ");
                format!("A favorite folder already uses the path {path}.").into()
            }
            Self::Domain(DomainError::SmartFolders(
                xaga_core::smart_folders::SmartFolderError::MissingCriteria { topic_ids, tag_ids },
            )) => {
                let mut missing = Vec::new();
                missing.extend(topic_ids.iter().map(|id| format!("Topic {id}")));
                missing.extend(tag_ids.iter().map(|id| format!("Tag {id}")));
                format!(
                    "These Smart Folder criteria are unavailable: {}.",
                    missing.join(", ")
                )
                .into()
            }
            _ => self.user_message().into(),
        };
        SerializedError {
            diagnostic_id: None,
            code: self.code(),
            message,
            detail: self.to_string(),
        }
    }
}

/// Serialized to the webview as `{ code, message, detail }` — the same shape as
/// [`SerializedError`], so a returned error and an event-carried one are
/// indistinguishable on the JS side.
impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.serialized().serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// App-layer codes, in variant order. Mirrored in `src/platform/errors.ts`.
    const APP_CODES: &[&str] = &[
        "library:read-only",
        "library:indexing-disabled",
        "library:read-unavailable",
        "command:unauthorized",
        "article:unsupported-download",
        "article:processing",
        "article:indexed-db-policy",
        "article:too-many-redirects",
        "settings:stale-view",
        "settings:busy",
        "import:too-large",
        "settings:invalid-import-limit",
        "settings:invalid-fetch-setting",
        "website-data:remains",
        "app:error",
    ];

    /// The namespaces owned by `DomainError` (core). App codes must not collide
    /// with these — the two enums share one flat code namespace on the wire.
    const DOMAIN_NAMESPACES: &[&str] = &[
        "entry",
        "feed",
        "embeddings",
        "topic",
        "bookmark",
        "item",
        "writer",
        "proxy",
    ];

    #[test]
    fn app_codes_are_wellformed_unique_and_disjoint_from_domain() {
        for code in APP_CODES {
            assert!(code.contains(':'), "code {code:?} is not namespaced");
            let ns = code.split(':').next().unwrap();
            assert!(
                !DOMAIN_NAMESPACES.contains(&ns),
                "app code {code:?} collides with a domain namespace"
            );
        }
        let unique: std::collections::HashSet<&&str> = APP_CODES.iter().collect();
        assert_eq!(unique.len(), APP_CODES.len(), "duplicate app code");
    }

    #[test]
    fn shortcut_conflict_reports_the_path_to_the_ui() {
        let error = AppError::from(WriterError::Pins(
            xaga_core::pins::PinsError::DuplicateGroupPath(vec![
                "Work / Research".into(),
                "Notes".into(),
            ]),
        ));
        let payload = error.serialized();
        assert_eq!(payload.code, "pins:duplicate-group-path");
        assert!(payload.message.contains(r#""Work / Research" / "Notes""#));
        assert!(!payload.detail.contains("Work / Research"));
    }

    #[test]
    fn serializes_code_message_detail() {
        let e = AppError::UnsupportedDownload("magic bytes were %PDF-ish".to_string());
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["code"], "article:unsupported-download");
        assert!(!v["message"].as_str().unwrap().is_empty());
        // detail carries the technical text; message never does.
        assert!(v["detail"].as_str().unwrap().contains("magic bytes"));
        assert!(!v["message"].as_str().unwrap().contains("magic bytes"));
    }

    #[test]
    fn import_errors_do_not_serialize_private_details() {
        let error = AppError::Message("OPML fragment: private-file-content".into());
        assert!(error.serialized().detail.contains("private-file-content"));
        let wire = serde_json::to_value(error.import_export_error()).unwrap();
        assert_eq!(wire["detail"], "");
        assert!(!wire.to_string().contains("private-file-content"));
        assert!(!wire["message"].as_str().unwrap().is_empty());
    }

    #[test]
    fn import_limit_has_a_typed_safe_error() {
        let wire = AppError::ImportTooLarge.import_export_error();
        assert_eq!(wire.code, "import:too-large");
        assert!(!wire.message.is_empty());
        assert!(wire.detail.is_empty());
    }

    #[test]
    fn string_funnels_into_message() {
        let e: AppError = "embedding service not running".to_string().into();
        assert_eq!(e.code(), "app:error");
        assert!(e.to_string().contains("embedding service not running"));
    }
}
