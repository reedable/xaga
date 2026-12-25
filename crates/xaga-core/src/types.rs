//! Derived types: query shapes + UI filter/sort + on-disk storage shapes. The domain model
//! lives in `crate::domain`; this module re-exports it and adds the shapes built around it.

use serde::{Serialize, Serializer, ser::SerializeStruct};

use crate::domain::effective_at;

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

/// The payload carries the date chosen by `effective_at`, not the times it chose from.
impl Serialize for ListEntity {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let optional = usize::from(self.reference.is_some()) + usize::from(self.color.is_some());
        let mut entity = serializer.serialize_struct("ListEntity", 9 + optional)?;
        entity.serialize_field("is_saved", &self.is_saved)?;
        entity.serialize_field("tag_ids", self.tag_ids.as_deref().unwrap_or_default())?;
        entity.serialize_field("id", &self.id)?;
        entity.serialize_field("title", &self.title)?;
        entity.serialize_field("created_at", &self.created_at)?;
        entity.serialize_field("url", &self.url)?;
        entity.serialize_field("is_unread", &self.is_unread)?;
        entity.serialize_field("is_favorite", &self.is_favorite)?;
        if let Some(reference) = &self.reference {
            entity.serialize_field("reference", reference)?;
        }
        if let Some(color) = &self.color {
            entity.serialize_field("color", color)?;
        }
        entity.serialize_field("effective_at", &effective_at(self))?;
        entity.end()
    }
}

// ── SiteSummary (derived from Entry URLs) ────────────────────────────────────

/// Summary of a derived Collection, without a managed entity record or member list.
/// The frontend maps `hostname` to `Site.id`; the native payload retains hostname naming.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SiteSummary {
    pub hostname: String,
    pub entry_count: usize,
    pub unread_count: usize,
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

// ── PartialAnnotation ───────────────────────────────────────────────────────────

/// An annotation record as stored in the embeddings DB — only what LanceDB holds:
/// no `text[]`, `occurrence[]`, or `note` (those live in the article's `.md`).
#[derive(Debug, Serialize)]
pub struct PartialAnnotation {
    pub is_saved: bool,
    pub id: String,
    /// The ID of the article this annotation belongs to.
    pub reference: String,
    /// The highlighted text segments joined into a single string.
    pub title: String,
    pub color: String,
    pub created_at: String,
    /// The canonical URL of the parent article.
    pub url: String,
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

impl Serialize for EmbeddedEntry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Snapshot<'a>(&'a EmbeddedEntry);
        impl Serialize for Snapshot<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let parent = (!self.0.reference.is_empty()).then_some(self.0.reference.as_str());
                let saved =
                    crate::saved::embedded_is_saved(self.0.kind, &self.0.entry, &self.0.reference);
                self.0
                    .entry
                    .serialize_with_reference(serializer, parent, saved)
            }
        }

        #[derive(Serialize)]
        struct Fields<'a> {
            #[serde(flatten)]
            entry: Snapshot<'a>,
            kind: Kind,
            similarity: f32,
        }

        Fields {
            entry: Snapshot(self),
            kind: self.kind,
            similarity: self.similarity,
        }
        .serialize(serializer)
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
pub struct EmbeddedTopic {
    #[serde(flatten)]
    pub topic: Topic,
    pub kind: Kind,
    pub similarity: f32,
}

/// A `Feed` returned from an embedding similarity query, carrying its score + `kind`.
#[derive(Debug, Serialize)]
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
