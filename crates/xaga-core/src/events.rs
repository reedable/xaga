//! Domain events raised to the UI.
//!
//! Each variant pairs an event with its typed payload, and the enum owns the
//! event name the UI receives (`name()`). The app layer (src-tauri) forwards
//! these through its single emit funnel; the UI listens by the same names
//! (`src/platform/events.ts`). [`event_names!`](crate::event_names) keeps the
//! list of names complete, and the UI's list is generated from it.
//!
//! App-layer events (settings, menu, loader, import/export) are deliberately
//! not here: their payload types and semantics belong to src-tauri (see
//! `AppEvent` there and docs/architecture/runtime/layer_ownership.md).

use crate::types::{Article, Entry, Feed, ListEntity};

#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AnnotationReplacement {
    pub old_id: String,
    #[cfg_attr(
        feature = "typescript",
        ts(as = "crate::types::ListEntityPayload<'static>")
    )]
    pub entity: ListEntity,
}

/// An item was added to or removed from Favorites.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct FavoriteStatusChange {
    pub target: crate::favorites::FavoriteTarget,
    pub favorited: bool,
}

pub enum DomainEvent {
    EmbeddingStartupChanged(crate::embeddings::EmbeddingStartupStatus),
    TagsChanged(crate::tags::TagSnapshot),
    EntryTagsChanged(crate::tags::EntryTagChange),
    AnnotationTagsChanged(crate::tags::AnnotationTagChange),
    TagCreated(crate::tags::Tag),
    /// An entry's unread state changed.
    UnreadChanged(Vec<Entry>),
    /// An entry's bookmark color, or whether the entry has a comment, changed.
    BookmarkChanged(Entry),
    FavoritesOrganized(crate::favorites::FavoriteEdit),
    /// A Smart Folder definition was created, edited, or removed.
    SmartFoldersChanged,
    FavoriteChanged(FavoriteStatusChange),
    /// An annotation was created or updated.
    AnnotationChanged(ListEntity),
    /// An annotation's identity changed while preserving its place in collections.
    AnnotationReplaced(AnnotationReplacement),
    /// An annotation was deleted.
    AnnotationDeleted {
        id: String,
    },
    /// An article save changed or refreshed its locally persisted favicon.
    FaviconChanged(Article),
    /// The embedding service drained a queue tier; embeddings-backed reads
    /// may return new results.
    EmbeddingChanged,
    /// The embedding service is shutting down (quit, or restart after an upgrade).
    EmbeddingShutdown,
    /// A feed finished refreshing.
    FeedRefreshed(Feed),
    /// A refresh-all pass finished.
    FeedsRefreshed,
    /// The library's runtime mode, announced at startup and when a focus check
    /// changes it. `true` = this instance has no library writer: write commands are
    /// refused (`E_READ_ONLY`) and the UI disables write affordances.
    LibraryModeChanged {
        is_library_read_only: bool,
    },
}

/// Defines an event enum's `name()` and `NAMES` from one table. `name()` is an
/// exhaustive match, so a variant cannot be added without its name joining `NAMES`.
#[doc(hidden)]
#[macro_export]
macro_rules! event_names {
    ($vis:vis, $($pattern:pat => $name:literal),+ $(,)?) => {
        /// Every event name. The UI's list is generated from this one.
        #[allow(dead_code)] // Only tests read the full list.
        $vis const NAMES: &'static [&'static str] = &[$($name),+];

        /// The event name as the UI receives it.
        $vis fn name(&self) -> &'static str {
            match self {
                $($pattern => $name),+
            }
        }
    };
}

impl DomainEvent {
    crate::event_names! {
        pub,
        DomainEvent::EmbeddingStartupChanged(_) => "embedding:startup-changed",
        DomainEvent::AnnotationTagsChanged(_) => "annotation-tags:changed",
        DomainEvent::EntryTagsChanged(_) => "entry-tags:changed",
        DomainEvent::TagsChanged(_) => "tags:changed",
        DomainEvent::TagCreated(_) => "tag:created",
        DomainEvent::UnreadChanged(_) => "unread:changed",
        DomainEvent::BookmarkChanged(_) => "bookmark:changed",
        DomainEvent::FavoritesOrganized(_) => "favorites:organized",
        DomainEvent::SmartFoldersChanged => "smart-folders:changed",
        DomainEvent::FavoriteChanged(_) => "favorite:changed",
        DomainEvent::AnnotationChanged(_) => "annotation:changed",
        DomainEvent::AnnotationReplaced(_) => "annotation:replaced",
        DomainEvent::AnnotationDeleted { .. } => "annotation:deleted",
        DomainEvent::FaviconChanged(_) => "favicon:changed",
        DomainEvent::EmbeddingChanged => "embedding:changed",
        DomainEvent::EmbeddingShutdown => "embedding:shutdown",
        DomainEvent::FeedRefreshed(_) => "feed:refreshed",
        DomainEvent::FeedsRefreshed => "feeds:refreshed",
        DomainEvent::LibraryModeChanged { .. } => "library:mode-changed",
    }
}
