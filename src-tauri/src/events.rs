//! App-layer events and the single emit funnel.
//!
//! Every event the rust layer raises to the UI is defined as an enum variant
//! that pairs the payload with the event name: domain events in
//! `xaga_core::events::DomainEvent`, app-layer events (settings, menu,
//! loader, import/export) in [`AppEvent`] here — split per
//! docs/architecture/runtime/layer_ownership.md.
//!
//! INVARIANT: `.emit(` appears only in this module. Raising an event
//! anywhere else goes through [`emit_domain`] / [`emit_app`], so an event
//! cannot exist without a typed definition and a registered name. The UI
//! side of the names is `src/platform/events.ts`; the test here fails when
//! that list and the Rust names differ.

use serde::Serialize;
use tauri::{Emitter, Runtime};
use xaga_core::events::DomainEvent;

use crate::native::bookmarks::BookmarkImportResult;
use crate::native::feeds::ImportResult;

/// Event payload for a native-triggered import/export. On failure `error`
/// carries the typed [`SerializedError`] (`{ code, message, detail }`) — the
/// same shape a rejected command returns, so the UI treats both channels alike.
#[derive(Serialize, Clone)]
pub(crate) struct Outcome<T: Serialize + Clone> {
    pub(crate) result: Option<T>,
    pub(crate) error: Option<crate::error::SerializedError>,
}

/// Payload of `loader:page-loaded`.
#[derive(Serialize, Clone)]
pub(crate) struct LoaderPageLoaded {
    pub(crate) url: String,
}

/// Payload of `loader:closed`.
#[derive(Serialize, Clone)]
pub(crate) struct LoaderClosed {
    /// The URL the loader window was opened with (the main window's request).
    #[serde(rename = "loaderUrl")]
    pub(crate) loader_url: String,
    /// The URL the page was actually on when the window closed (redirects,
    /// SPA canonicalization, or user navigation may have moved it).
    #[serde(rename = "pageUrl")]
    pub(crate) page_url: String,
    /// Whether `pageUrl` still denotes the same page as `loaderUrl` under
    /// `normalize_url`. A mismatch cannot provide a replacement article.
    #[serde(rename = "samePage")]
    pub(crate) same_page: bool,
    #[serde(rename = "captureId")]
    pub(crate) capture_id: Option<String>,
    pub(crate) processing: bool,
    pub(crate) article: Option<crate::article_processor::ProcessedArticle>,
    pub(crate) error: Option<crate::error::SerializedError>,
}

pub(crate) enum AppEvent {
    Error(crate::error::SerializedError),
    SettingsTheme(String),
    SettingsXagaColors(bool),
    SettingsRefreshOnStartup(bool),
    SettingsHtmlReaderFontFamily(String),
    SettingsHtmlReaderFontSize(f64),
    SettingsHtmlReaderLineHeight(f64),
    SettingsHtmlReaderView(String),
    SettingsInlinePdfReader(bool),
    SettingsAllowedDomains(Vec<String>),
    ReadingHistoryEnabled(bool),
    ReadingHistoryCleared,
    MenuOpenLibrary,
    MenuSetTheme(String),
    MenuShowSidebar(bool),
    MenuCollectionFilter(crate::collection_filter::CollectionFilter),
    MenuHtmlReaderView(String),
    MenuClearHistory,
    MenuFind,
    /// `"back"` or `"forward"`, delivered to the main window only.
    MenuHistoryNavigate(String),
    ErrorConsoleChanged,
    MenuShortcut(String),
    FeedsImported(Outcome<ImportResult>),
    FeedsExported(Outcome<()>),
    BookmarksImported(Outcome<BookmarkImportResult>),
    BookmarksExported(Outcome<()>),
    LoaderWillUnload(String),
    LoaderPageLoaded(LoaderPageLoaded),
    LoaderClosed(LoaderClosed),
}

impl AppEvent {
    xaga_core::event_names! {
        pub(crate),
        AppEvent::Error(_) => "app:error",
        AppEvent::ReadingHistoryEnabled(_) => "history:enabled",
        AppEvent::ReadingHistoryCleared => "history:cleared",
        AppEvent::SettingsTheme(_) => "settings:theme",
        AppEvent::SettingsXagaColors(_) => "settings:xaga-colors",
        AppEvent::SettingsRefreshOnStartup(_) => "settings:refresh-on-startup",
        AppEvent::SettingsHtmlReaderFontFamily(_) => "settings:html-reader-font-family",
        AppEvent::SettingsHtmlReaderFontSize(_) => "settings:html-reader-font-size",
        AppEvent::SettingsHtmlReaderLineHeight(_) => "settings:html-reader-line-height",
        AppEvent::SettingsHtmlReaderView(_) => "settings:html-reader-view",
        AppEvent::SettingsInlinePdfReader(_) => "settings:inline-pdf-reader",
        AppEvent::SettingsAllowedDomains(_) => "settings:allowed-domains",
        AppEvent::MenuOpenLibrary => "menu:open-library",
        AppEvent::MenuSetTheme(_) => "menu:set-theme",
        AppEvent::MenuShowSidebar(_) => "menu:show-sidebar",
        AppEvent::MenuCollectionFilter(_) => "menu:collection-filter",
        AppEvent::MenuHtmlReaderView(_) => "menu:html-reader-view",
        AppEvent::MenuClearHistory => "menu:clear-history",
        AppEvent::MenuFind => "menu:find",
        AppEvent::MenuHistoryNavigate(_) => "menu:history-navigate",
        AppEvent::ErrorConsoleChanged => "error-console:changed",
        AppEvent::MenuShortcut(_) => "menu:shortcut",
        AppEvent::FeedsImported(_) => "feeds:imported",
        AppEvent::FeedsExported(_) => "feeds:exported",
        AppEvent::BookmarksImported(_) => "bookmarks:imported",
        AppEvent::BookmarksExported(_) => "bookmarks:exported",
        AppEvent::LoaderWillUnload(_) => "loader:will-unload",
        AppEvent::LoaderPageLoaded(_) => "loader:page-loaded",
        AppEvent::LoaderClosed(_) => "loader:closed",
    }
}

/// Emits a domain event to `target` (an `AppHandle`, `Window`, or
/// `WebviewWindow`), preserving the caller-selected delivery scope.
pub(crate) fn emit_domain<R: Runtime>(target: &impl Emitter<R>, event: DomainEvent) {
    let name = event.name();
    let result = match &event {
        DomainEvent::EmbeddingStartupChanged(status) => target.emit(name, status),
        DomainEvent::EntryTagsChanged(change) => target.emit(name, change),
        DomainEvent::AnnotationTagsChanged(change) => target.emit(name, change),
        DomainEvent::TagsChanged(snapshot) => target.emit(name, snapshot),
        DomainEvent::TagCreated(tag) => target.emit(name, tag),
        DomainEvent::UnreadChanged(entries) => target.emit(name, entries),
        DomainEvent::BookmarkChanged(entry) => target.emit(name, entry),
        DomainEvent::EntryPinChanged(entry) => target.emit(name, entry),
        DomainEvent::PinsOrganized(edit) => target.emit(name, edit),
        DomainEvent::PinChanged {
            target: pin,
            pinned,
        } => target.emit(name, serde_json::json!({ "target": pin, "pinned": pinned })),
        DomainEvent::AnnotationChanged(entity) => target.emit(name, entity),
        DomainEvent::AnnotationReplaced(replacement) => target.emit(name, replacement),
        DomainEvent::AnnotationRemoved { id } => target.emit(name, id),
        DomainEvent::FaviconChanged(article) => target.emit(name, article),
        DomainEvent::FeedRefreshed(feed) => target.emit(name, feed),
        DomainEvent::LibraryModeChanged {
            is_library_read_only,
        } => target.emit(name, is_library_read_only),
        DomainEvent::EmbeddingChanged
        | DomainEvent::EmbeddingShutdown
        | DomainEvent::FeedsRefreshed
        | DomainEvent::SmartFoldersChanged => target.emit(name, ()),
    };
    if let Err(e) = result {
        log::warn!("emit {name} failed: {e}");
    }
}

/// Emits an app-layer event to `target`. Same delivery-scope contract as
/// [`emit_domain`].
pub(crate) fn emit_app<R: Runtime>(target: &impl Emitter<R>, event: AppEvent) {
    let name = event.name();
    let result = match &event {
        AppEvent::Error(v) => target.emit(name, v),
        AppEvent::MenuCollectionFilter(v) => target.emit(name, v),
        AppEvent::ReadingHistoryEnabled(v) => target.emit(name, v),
        AppEvent::ReadingHistoryCleared => target.emit(name, ()),
        AppEvent::SettingsTheme(v)
        | AppEvent::SettingsHtmlReaderFontFamily(v)
        | AppEvent::SettingsHtmlReaderView(v)
        | AppEvent::MenuSetTheme(v)
        | AppEvent::MenuHtmlReaderView(v)
        | AppEvent::MenuShortcut(v)
        | AppEvent::LoaderWillUnload(v) => target.emit(name, v),
        AppEvent::SettingsRefreshOnStartup(v)
        | AppEvent::SettingsXagaColors(v)
        | AppEvent::SettingsInlinePdfReader(v)
        | AppEvent::MenuShowSidebar(v) => target.emit(name, v),
        AppEvent::SettingsHtmlReaderFontSize(v) | AppEvent::SettingsHtmlReaderLineHeight(v) => {
            target.emit(name, v)
        }
        AppEvent::SettingsAllowedDomains(v) => target.emit(name, v),
        AppEvent::MenuOpenLibrary
        | AppEvent::MenuClearHistory
        | AppEvent::MenuFind
        | AppEvent::ErrorConsoleChanged => target.emit(name, ()),
        AppEvent::FeedsImported(v) => target.emit(name, v),
        AppEvent::FeedsExported(v) | AppEvent::BookmarksExported(v) => target.emit(name, v),
        AppEvent::BookmarksImported(v) => target.emit(name, v),
        AppEvent::LoaderPageLoaded(v) => target.emit(name, v),
        AppEvent::LoaderClosed(v) => {
            target.emit_to(tauri::EventTarget::webview_window("main"), name, v)
        }
        AppEvent::MenuHistoryNavigate(v) => {
            target.emit_to(tauri::EventTarget::webview_window("main"), name, v)
        }
    };
    if let Err(e) = result {
        log::warn!("emit {name} failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const UI_EVENTS: &str = include_str!("../../src/platform/events.ts");

    /// The names in the `export const <list> = [...] as const` array of `events.ts`.
    fn ui_names(list: &str) -> Vec<&'static str> {
        let (_, rest) = UI_EVENTS
            .split_once(&format!("export const {list} = ["))
            .unwrap_or_else(|| panic!("{list} is missing from events.ts"));
        let (body, _) = rest.split_once("] as const").expect("unterminated list");
        body.lines()
            .filter_map(|line| line.trim().strip_prefix('"')?.split('"').next())
            .collect()
    }

    fn assert_same_names(list: &str, rust: &[&'static str]) {
        let ui = ui_names(list);
        let ui_set: BTreeSet<_> = ui.iter().copied().collect();
        let rust_set: BTreeSet<_> = rust.iter().copied().collect();
        let rust_only: Vec<_> = rust_set.difference(&ui_set).collect();
        let ui_only: Vec<_> = ui_set.difference(&rust_set).collect();
        assert!(
            rust_only.is_empty() && ui_only.is_empty(),
            "{list} in src/platform/events.ts differs from Rust. \
             Only in Rust: {rust_only:?}. Only in events.ts: {ui_only:?}."
        );
        assert_eq!(ui.len(), ui_set.len(), "{list} repeats a name");
    }

    #[test]
    fn ui_lists_match_the_rust_names() {
        assert_same_names("DOMAIN_EVENT", DomainEvent::NAMES);
        assert_same_names("APP_EVENT", AppEvent::NAMES);
    }

    #[test]
    fn names_are_unique_across_both_enums() {
        let mut seen = BTreeSet::new();
        for name in DomainEvent::NAMES.iter().chain(AppEvent::NAMES) {
            assert!(seen.insert(name), "{name} is used by two events");
        }
    }
}

/// Deliver an unsolicited error only to the webview that owns the operation.
pub(crate) fn emit_error<R: Runtime>(
    app: &tauri::AppHandle<R>,
    label: &str,
    error: crate::error::SerializedError,
) {
    let event = AppEvent::Error(error);
    if let AppEvent::Error(payload) = &event {
        if let Err(error) = app.emit_to(
            tauri::EventTarget::webview_window(label),
            event.name(),
            payload,
        ) {
            log::warn!("error notification failed: {error}");
        }
    }
}

/// History changes are delivered only to the console webview.
pub(crate) fn emit_error_console_changed(window: &tauri::WebviewWindow) {
    let event = AppEvent::ErrorConsoleChanged;
    if let Err(error) = window.emit_to(
        tauri::EventTarget::webview_window(window.label()),
        event.name(),
        (),
    ) {
        log::warn!("error history notification failed: {error}");
    }
}
