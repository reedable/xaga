//! Domain events raised to the UI.
//!
//! Each variant pairs an event with its typed payload, and the enum owns the
//! event name the UI receives (`name()`). The app layer (src-tauri) forwards
//! these through its single emit funnel; the UI listens by the same names
//! (`src/platform/events.ts`, hand-maintained). Keeping the two in step is
//! manual: the `name()` tests below pin this list, and the TS side pins its
//! own, so a name added on one side without the other fails a test rather
//! than silently dropping events.
//!
//! App-layer events (settings, menu, loader, import/export) are deliberately
//! not here: their payload types and semantics belong to src-tauri (see
//! `AppEvent` there and docs/architecture/runtime/layer_ownership.md).

use crate::types::{Article, Entry, Feed, ListEntity};

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationReplacement {
    pub old_id: String,
    pub entity: ListEntity,
}

pub enum DomainEvent {
    EmbeddingStartupChanged(crate::embeddings::EmbeddingStartupStatus),
    TagsChanged(crate::tags::TagSnapshot),
    EntryTagsChanged(crate::tags::EntryTagChange),
    AnnotationTagsChanged(crate::tags::AnnotationTagChange),
    TagCreated(crate::tags::Tag),
    /// An entry's unread state changed.
    UnreadChanged(Vec<Entry>),
    /// An entry's bookmark state (or color) changed.
    BookmarkChanged(Entry),
    /// An article pin changed in its authoritative file.
    EntryPinChanged(Entry),
    PinsOrganized(crate::pins::PinEdit),
    /// A Smart Folder definition was created, edited, or removed.
    SmartFoldersChanged,
    PinChanged {
        target: crate::pins::PinTarget,
        pinned: bool,
    },
    /// An annotation was created or updated.
    AnnotationChanged(ListEntity),
    /// An annotation's identity changed while preserving its place in collections.
    AnnotationReplaced(AnnotationReplacement),
    /// An annotation was removed.
    AnnotationRemoved {
        id: String,
    },
    /// An article save changed or refreshed its locally persisted favicon.
    FaviconChanged(Article),
    /// The embedding service drained a queue tier; embeddings-backed reads
    /// may return new results.
    EmbeddingChanged,
    /// The embedding service is shutting down (library switch, quit).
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

impl DomainEvent {
    /// The event name as the UI receives it — mirrored in
    /// `src/platform/events.ts` (`DOMAIN_EVENT`).
    pub fn name(&self) -> &'static str {
        match self {
            DomainEvent::EmbeddingStartupChanged(_) => "embedding:startup-changed",
            DomainEvent::AnnotationTagsChanged(_) => "annotation-tags:changed",
            DomainEvent::EntryTagsChanged(_) => "entry-tags:changed",
            DomainEvent::TagsChanged(_) => "tags:changed",
            DomainEvent::TagCreated(_) => "tag:created",
            DomainEvent::UnreadChanged(_) => "unread:changed",
            DomainEvent::BookmarkChanged(_) => "bookmark:changed",
            DomainEvent::EntryPinChanged(_) => "entry-pin:changed",
            DomainEvent::PinsOrganized(_) => "pins:organized",
            DomainEvent::SmartFoldersChanged => "smart-folders:changed",
            DomainEvent::PinChanged { .. } => "pin:changed",
            DomainEvent::AnnotationChanged(_) => "annotation:changed",
            DomainEvent::AnnotationReplaced(_) => "annotation:replaced",
            DomainEvent::AnnotationRemoved { .. } => "annotation:removed",
            DomainEvent::FaviconChanged(_) => "favicon:changed",
            DomainEvent::EmbeddingChanged => "embedding:changed",
            DomainEvent::EmbeddingShutdown => "embedding:shutdown",
            DomainEvent::FeedRefreshed(_) => "feed:refreshed",
            DomainEvent::FeedsRefreshed => "feeds:refreshed",
            DomainEvent::LibraryModeChanged { .. } => "library:mode-changed",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            resource_reference: Default::default(),
            tag_ids: Default::default(),
            is_trashed: false,
            has_annotations: None,
            tags: crate::domain::TagValues::Unknown,
            id: String::new(),
            url: String::new(),
            title: String::new(),
            created_at: String::new(),
            published_at: None,
            updated_at: None,
            summary: None,
            is_unread: false,
            is_pinned: false,
            color: None,
        }
    }

    fn all_variants() -> Vec<DomainEvent> {
        vec![
            DomainEvent::TagsChanged(crate::tags::Tags::default().snapshot()),
            DomainEvent::EntryTagsChanged(crate::tags::EntryTagChange {
                entry_id: String::new(),
                tag_id: String::new(),
                assigned: true,
            }),
            DomainEvent::AnnotationTagsChanged(crate::tags::AnnotationTagChange {
                entry_id: String::new(),
                annotation_id: String::new(),
                tag_id: String::new(),
                assigned: true,
            }),
            DomainEvent::TagCreated(crate::tags::Tag {
                id: String::new(),
                name: String::new(),
            }),
            DomainEvent::UnreadChanged(vec![entry()]),
            DomainEvent::BookmarkChanged(entry()),
            DomainEvent::EntryPinChanged(entry()),
            DomainEvent::PinsOrganized(crate::pins::PinEdit::RemoveGroup { id: "group".into() }),
            DomainEvent::SmartFoldersChanged,
            DomainEvent::PinChanged {
                target: crate::pins::PinTarget::Entry { id: "entry".into() },
                pinned: true,
            },
            DomainEvent::AnnotationChanged(ListEntity {
                is_saved: crate::saved::ANNOTATION_IS_SAVED,
                tag_ids: Default::default(),
                id: String::new(),
                title: String::new(),
                created_at: String::new(),
                url: String::new(),
                is_unread: false,
                is_pinned: false,
                reference: None,
                color: None,
                published_at: None,
                updated_at: None,
            }),
            DomainEvent::AnnotationReplaced(AnnotationReplacement {
                old_id: String::new(),
                entity: ListEntity {
                    is_saved: crate::saved::ANNOTATION_IS_SAVED,
                    tag_ids: Default::default(),
                    id: String::new(),
                    title: String::new(),
                    created_at: String::new(),
                    url: String::new(),
                    is_unread: false,
                    is_pinned: false,
                    reference: None,
                    color: None,
                    published_at: None,
                    updated_at: None,
                },
            }),
            DomainEvent::AnnotationRemoved { id: String::new() },
            DomainEvent::FaviconChanged(crate::types::Article {
                note: None,
                meta: entry(),
                content: String::new(),
                annotations: Vec::new(),
                favicon: None,
            }),
            DomainEvent::EmbeddingStartupChanged(
                crate::embeddings::EmbeddingStartupStatus::default(),
            ),
            DomainEvent::EmbeddingChanged,
            DomainEvent::EmbeddingShutdown,
            DomainEvent::FeedRefreshed(Feed {
                article_view: None,
                id: String::new(),
                url: String::new(),
                title: String::new(),
                created_at: String::new(),
                updated_at: None,
                summary: None,
                is_pinned: false,
                entry_count: 0,
                unread_count: 0,
                saved_count: 0,
                members: Vec::new(),
                member_ids: None,
            }),
            DomainEvent::FeedsRefreshed,
            DomainEvent::LibraryModeChanged {
                is_library_read_only: false,
            },
        ]
    }

    /// Names match the expected list exactly (a rename is a deliberate edit
    /// here AND in src/platform/events.ts) and are unique.
    #[test]
    fn names_are_the_expected_set_and_unique() {
        let names: Vec<&str> = all_variants().iter().map(|e| e.name()).collect();
        assert_eq!(
            names,
            [
                "tags:changed",
                "entry-tags:changed",
                "annotation-tags:changed",
                "tag:created",
                "unread:changed",
                "bookmark:changed",
                "entry-pin:changed",
                "pins:organized",
                "smart-folders:changed",
                "pin:changed",
                "annotation:changed",
                "annotation:replaced",
                "annotation:removed",
                "favicon:changed",
                "embedding:startup-changed",
                "embedding:changed",
                "embedding:shutdown",
                "feed:refreshed",
                "feeds:refreshed",
                "library:mode-changed",
            ]
        );
        let unique: std::collections::HashSet<&str> = names.iter().copied().collect();
        assert_eq!(unique.len(), names.len());
    }
}
