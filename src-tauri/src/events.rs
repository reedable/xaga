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
//! side of the names is generated from this enum; see `typescript.rs`.

use serde::Serialize;
use tauri::{Emitter, Runtime};
use xaga_core::events::DomainEvent;

use crate::native::bookmarks::BookmarkImportResult;
use crate::native::feeds::ImportResult;

/// Event payload for a native-triggered import/export. On failure `error`
/// carries the typed [`SerializedError`] (`{ code, message, detail }`) — the
/// same shape a rejected command returns, so the UI treats both channels alike.
#[derive(Serialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct Outcome<T> {
    pub(crate) result: Option<T>,
    pub(crate) error: Option<crate::error::SerializedError>,
}

/// Payload of `loader:page-loaded`.
#[derive(Serialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct LoaderPageLoaded {
    pub(crate) url: String,
}

/// Payload of `loader:closed`.
#[derive(Serialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoaderClosed {
    /// The URL the loader window was opened with (the main window's request).
    pub(crate) loader_url: String,
    /// The URL the page was actually on when the window closed (redirects,
    /// SPA canonicalization, or user navigation may have moved it).
    pub(crate) page_url: String,
    /// Whether `pageUrl` still denotes the same page as `loaderUrl` under
    /// `normalize_url`. A mismatch cannot provide a replacement article.
    pub(crate) same_page: bool,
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
    ReadingHistoryEnabled(bool),
    ReadingHistoryCleared,
    IndexRebuildChanged(crate::commands::index_rebuild::RebuildState),
    IndexStatusChanged(crate::library_index::IndexStatus),
    /// Whether another library is being opened in place of the open one.
    LibrarySwitching(bool),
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
    MenuFavorite(String),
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
        AppEvent::IndexRebuildChanged(_) => "index:rebuild-changed",
        AppEvent::IndexStatusChanged(_) => "index:status-changed",
        AppEvent::LibrarySwitching(_) => "library:switching",
        AppEvent::MenuOpenLibrary => "menu:open-library",
        AppEvent::MenuSetTheme(_) => "menu:set-theme",
        AppEvent::MenuShowSidebar(_) => "menu:show-sidebar",
        AppEvent::MenuCollectionFilter(_) => "menu:collection-filter",
        AppEvent::MenuHtmlReaderView(_) => "menu:html-reader-view",
        AppEvent::MenuClearHistory => "menu:clear-history",
        AppEvent::MenuFind => "menu:find",
        AppEvent::MenuHistoryNavigate(_) => "menu:history-navigate",
        AppEvent::ErrorConsoleChanged => "error-console:changed",
        AppEvent::MenuFavorite(_) => "menu:favorite",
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
        DomainEvent::FavoritesOrganized(edit) => target.emit(name, edit),
        DomainEvent::FavoriteChanged(change) => target.emit(name, change),
        DomainEvent::AnnotationChanged(entity) => target.emit(name, entity),
        DomainEvent::AnnotationReplaced(replacement) => target.emit(name, replacement),
        DomainEvent::AnnotationDeleted { id } => target.emit(name, id),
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
        AppEvent::LibrarySwitching(active) => target.emit(name, active),
        AppEvent::Error(v) => target.emit(name, v),
        AppEvent::MenuCollectionFilter(v) => target.emit(name, v),
        AppEvent::ReadingHistoryEnabled(v) => target.emit(name, v),
        AppEvent::ReadingHistoryCleared => target.emit(name, ()),
        AppEvent::IndexRebuildChanged(v) => target.emit(name, v),
        AppEvent::IndexStatusChanged(v) => target.emit(name, v),
        AppEvent::SettingsTheme(v)
        | AppEvent::SettingsHtmlReaderFontFamily(v)
        | AppEvent::SettingsHtmlReaderView(v)
        | AppEvent::MenuSetTheme(v)
        | AppEvent::MenuHtmlReaderView(v)
        | AppEvent::MenuFavorite(v)
        | AppEvent::LoaderWillUnload(v) => target.emit(name, v),
        AppEvent::SettingsRefreshOnStartup(v)
        | AppEvent::SettingsXagaColors(v)
        | AppEvent::SettingsInlinePdfReader(v)
        | AppEvent::MenuShowSidebar(v) => target.emit(name, v),
        AppEvent::SettingsHtmlReaderFontSize(v) | AppEvent::SettingsHtmlReaderLineHeight(v) => {
            target.emit(name, v)
        }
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
