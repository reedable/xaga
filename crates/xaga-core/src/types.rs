//! Derived types: query shapes + UI filter/sort + on-disk storage shapes. The domain model
//! lives in `crate::domain`; this module re-exports it and adds the shapes built around it.

use chrono::{DateTime, Utc};
use serde::{Serialize, Serializer};

use crate::domain::{EntryPayload, effective_at};

pub use crate::domain::{
    Annotation, Article, ArticleView, COLOR_NAMES, Colorable, Countable, Document, Entity, Entry,
    Favoritable, Feed, Kind, ManagedEntity, Note, Reference, Topic, WebResource,
};

// ── EntityFilter ────────────────────────────────────────────────────────────────

/// Mirrors the shared variants of the TypeScript `Filter` type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EntityFilter {
    /// All entities. Default.
    #[default]
    All,
    /// Entries marked unread.
    Unread,
    /// Only color-marked Entries.
    Bookmarked,
    /// Tagged, bookmarked, or annotated Entries and annotation entities.
    Saved,
}

impl std::str::FromStr for EntityFilter {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "all" => Ok(Self::All),
            "unread" => Ok(Self::Unread),
            "bookmarked" => Ok(Self::Bookmarked),
            "saved" => Ok(Self::Saved),
            other => Err(format!("unknown entity filter: {other}")),
        }
    }
}

// ── EntitySort ──────────────────────────────────────────────────────────────────

/// Ordering for a topic's entity list. Mirrors the TypeScript sort options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EntitySort {
    /// Similarity ranking, descending. Default.
    #[default]
    Similarity,
    /// Most-recent timestamp, descending.
    Timestamp,
}

impl std::str::FromStr for EntitySort {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "similarity" => Ok(Self::Similarity),
            "timestamp" => Ok(Self::Timestamp),
            other => Err(format!("unknown entity sort: {other}")),
        }
    }
}

// ── ListEntity (flat record for `list_all_entities`) ────────────────────────────────

/// A flat record in the entities list returned by `list_all_entities`: an entry (any state) or an
/// annotation row. The TS adapter splits it into the domain `Entry | PartialAnnotation` union
/// (annotations set reference/color).
#[derive(Debug)]
pub struct ListEntity {
    pub tag_ids: crate::domain::TagValues,
    pub is_saved: bool,
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub url: String,
    pub is_unread: bool,
    pub is_favorite: bool,
    pub reference: Option<String>,
    pub color: Option<String>,
    /// The publisher's times. `None` for an annotation, which is dated by its creation.
    pub published_at: Option<String>,
    pub updated_at: Option<String>,
}

impl ListEntity {
    /// Project an annotation into a list or annotation change event.
    pub fn from_annotation(annotation: &Annotation, url: &str) -> Self {
        Self {
            is_saved: crate::saved::ANNOTATION_IS_SAVED,
            tag_ids: annotation.tag_ids.clone(),
            id: annotation.id.clone(),
            title: annotation.title.clone(),
            created_at: annotation.created_at.clone(),
            url: url.to_owned(),
            is_unread: false,
            is_favorite: false,
            reference: Some(annotation.reference.clone()),
            color: Some(annotation.color.clone()),
            published_at: None,
            updated_at: None,
        }
    }
}

impl From<Entry> for ListEntity {
    fn from(entry: Entry) -> Self {
        Self {
            is_saved: entry.is_saved(),
            tag_ids: entry.tag_ids,
            id: entry.id,
            title: entry.title,
            created_at: entry.created_at,
            url: entry.url,
            is_unread: entry.is_unread,
            is_favorite: entry.is_favorite,
            reference: None,
            color: entry.color,
            published_at: entry.published_at,
            updated_at: entry.updated_at,
        }
    }
}

/// What the UI receives for a [`ListEntity`]. It carries the date chosen by `effective_at`,
/// not the times it chose from.
#[derive(Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(rename = "ListEntity"))]
#[serde(rename_all = "camelCase")]
pub struct ListEntityPayload<'a> {
    is_saved: bool,
    tag_ids: &'a [String],
    id: &'a str,
    title: &'a str,
    created_at: &'a str,
    url: &'a str,
    is_unread: bool,
    is_favorite: bool,
    /// The parent article ID. Only an annotation has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    reference: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    color: Option<&'a str>,
    #[cfg_attr(feature = "typescript", ts(as = "Option<String>"))]
    effective_at: Option<DateTime<Utc>>,
}

impl<'a> From<&'a ListEntity> for ListEntityPayload<'a> {
    fn from(entity: &'a ListEntity) -> Self {
        Self {
            is_saved: entity.is_saved,
            tag_ids: entity.tag_ids.as_deref().unwrap_or_default(),
            id: &entity.id,
            title: &entity.title,
            created_at: &entity.created_at,
            url: &entity.url,
            is_unread: entity.is_unread,
            is_favorite: entity.is_favorite,
            reference: entity.reference.as_deref(),
            color: entity.color.as_deref(),
            effective_at: effective_at(entity),
        }
    }
}

impl Serialize for ListEntity {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ListEntityPayload::from(self).serialize(serializer)
    }
}

// ── SiteSummary (derived from Entry URLs) ────────────────────────────────────

/// Summary of a derived Collection, without a managed entity record or member list.
/// The frontend maps `hostname` to `Site.id`; the native payload retains hostname naming.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SiteSummary {
    pub hostname: String,
    /// @minimum 0
    /// @format int
    pub entry_count: usize,
    /// @minimum 0
    /// @format int
    pub unread_count: usize,
    /// @minimum 0
    /// @format int
    pub saved_count: usize,
}

impl Entity for ListEntity {
    fn id(&self) -> &str {
        &self.id
    }
    fn title(&self) -> &str {
        &self.title
    }
}
impl ManagedEntity for ListEntity {
    fn created_at(&self) -> &str {
        &self.created_at
    }
    fn updated_at(&self) -> Option<&str> {
        self.updated_at.as_deref()
    }
    fn published_at(&self) -> Option<&str> {
        self.published_at.as_deref()
    }
    fn is_entry(&self) -> bool {
        self.reference.is_none()
    }
}

// ── RankedEntity ──────────────────────────────────────────────────────────────────

/// A minimal similarity result: an entity ID and its cosine similarity score.
#[derive(Debug, Serialize)]
pub struct RankedEntity {
    pub id: String,
    pub similarity: f32,
}

// ── Embedded* (similarity query results) ─────────────────────────────────────────

/// An `Entry` returned from an embedding similarity query, carrying its score. For annotation
/// rows, `reference` holds the parent article ID; the highlight color rides on the flattened
/// `Entry.color`.
#[derive(Debug)]
pub struct EmbeddedEntry {
    pub entry: Entry,
    /// Domain discriminator minted from the row's `kind` column; the frontend brands it `__kind`.
    pub kind: Kind,
    pub similarity: f32,
    pub reference: String,
}

/// What the UI receives for an [`EmbeddedEntry`].
#[derive(Serialize)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename = "EmbeddedEntry")
)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedEntryPayload<'a> {
    #[serde(flatten)]
    entry: EntryPayload<'a>,
    kind: Kind,
    similarity: f32,
}

impl<'a> From<&'a EmbeddedEntry> for EmbeddedEntryPayload<'a> {
    fn from(embedded: &'a EmbeddedEntry) -> Self {
        let parent = (!embedded.reference.is_empty()).then_some(embedded.reference.as_str());
        let is_saved =
            crate::saved::embedded_is_saved(embedded.kind, &embedded.entry, &embedded.reference);
        Self {
            entry: EntryPayload::new(&embedded.entry, parent, is_saved),
            kind: embedded.kind,
            similarity: embedded.similarity,
        }
    }
}

impl Serialize for EmbeddedEntry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        EmbeddedEntryPayload::from(self).serialize(serializer)
    }
}

impl Entity for EmbeddedEntry {
    fn id(&self) -> &str {
        self.entry.id()
    }
    fn title(&self) -> &str {
        self.entry.title()
    }
}
impl ManagedEntity for EmbeddedEntry {
    fn created_at(&self) -> &str {
        self.entry.created_at()
    }
    fn updated_at(&self) -> Option<&str> {
        self.entry.updated_at()
    }
    fn summary(&self) -> Option<&str> {
        self.entry.summary()
    }
    fn published_at(&self) -> Option<&str> {
        self.entry.published_at()
    }
    fn is_entry(&self) -> bool {
        true
    }
}

impl std::ops::Deref for EmbeddedEntry {
    type Target = Entry;
    fn deref(&self) -> &Entry {
        &self.entry
    }
}

impl std::ops::DerefMut for EmbeddedEntry {
    fn deref_mut(&mut self) -> &mut Entry {
        &mut self.entry
    }
}

/// A `Topic` returned from an embedding similarity query, carrying its score + `kind`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedTopic {
    #[serde(flatten)]
    pub topic: Topic,
    pub kind: Kind,
    pub similarity: f32,
}

/// A `Feed` returned from an embedding similarity query, carrying its score + `kind`.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedFeed {
    #[serde(flatten)]
    pub feed: Feed,
    pub kind: Kind,
    pub similarity: f32,
}

/// Untagged union of all embedded search result shapes.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum EmbeddedEntity {
    Topic(EmbeddedTopic),
    Feed(EmbeddedFeed),
    Entry(EmbeddedEntry),
}
