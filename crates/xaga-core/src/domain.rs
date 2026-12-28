//! Domain model (Rust), echoing `src/domain.ts`.
//!
//! Pure: no persistence (`.md`/`.atom`), no cache (LanceDB row), no query/UI concern appears
//! here. The persistence layer transforms storage ↔ these types; the caching layer transforms
//! these ↔ `EmbeddingEntry`. Identity is structural shape AND the `__kind` brand together.

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize, Serializer};

/// Palette identifiers shared by article markings and annotation swatches.
pub const COLOR_NAMES: [&str; 6] = ["red", "orange", "yellow", "green", "blue", "violet"];

mod capabilities;
#[cfg(feature = "typescript")]
pub use capabilities::typescript as capabilities_typescript;
pub use capabilities::{
    Colorable, Commentable, Countable, Document, Entity, Favoritable, ManagedEntity, WebResource,
};

/// The date of an entity as of `now`: the update time, else the publication
/// time, else the creation time, taking the first that parses, is not the Unix
/// epoch, and, for an Entry, is not after `now`
/// (`docs/architecture/runtime/entry_timestamps.md`).
///
/// This is the authoritative implementation. Lists, ordering, and Smart Folder
/// criteria use it. `getEntityDate` in `src/utils/formatDate.ts` repeats the
/// precedence for the WebView; change both together.
pub(crate) fn effective_at_as(
    entity: &(impl ManagedEntity + ?Sized),
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let no_future = entity.is_entry();
    [
        entity.updated_at(),
        entity.published_at(),
        Some(entity.created_at()),
    ]
    .into_iter()
    .flatten()
    .find_map(|value| {
        parse_date(value)
            .filter(|date| date.timestamp_millis() != 0)
            .filter(|date| !no_future || *date <= now)
    })
}

fn parse_date(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|date| date.to_utc())
        .or_else(|| {
            DateTime::parse_from_rfc2822(value)
                .ok()
                .map(|date| date.to_utc())
        })
        .or_else(|| {
            NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
                .ok()
                .and_then(|date| Local.from_local_datetime(&date).earliest())
                .map(|date| date.to_utc())
        })
        .or_else(|| {
            NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .ok()
                .and_then(|date| date.and_hms_opt(0, 0, 0))
                .map(|date| date.and_utc())
        })
}

// Collection covers Feed, Topic, and the derived Site grouping. ManagedCollection<T>
// describes Feed and Topic: independent entities with a managed lifecycle and typed members.
// No shared Rust trait is needed: their `members: Vec<Reference>` fields and `Countable` impls
// carry the managed shape; `types::SiteSummary` carries derived Site counts and hostname.

// ── Kind (persisted entity discriminator; mirrors entity brands in TS) ──────────
// Site's UI brand is assigned at the platform boundary, not stored as an entity Kind.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Entry,
    Annotation,
    Topic,
    Feed,
    Note,
}

impl Kind {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Kind::Entry => "entry",
            Kind::Annotation => "annotation",
            Kind::Topic => "topic",
            Kind::Feed => "feed",
            Kind::Note => "note",
        }
    }
}

impl std::str::FromStr for Kind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "entry" => Ok(Kind::Entry),
            "annotation" => Ok(Kind::Annotation),
            "topic" => Ok(Kind::Topic),
            "feed" => Ok(Kind::Feed),
            "note" => Ok(Kind::Note),
            other => Err(format!("unknown kind: {other}")),
        }
    }
}

// ── Reference (a branded pointer to a collection member) ────────────────────────

/// A typed, branded pointer to an entity — the enum variant IS the brand (mirrors TS
/// `Reference<T>`). A value object, not an entity. Members of a `ManagedCollection`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(tag = "__kind", rename_all = "lowercase")]
pub enum Reference {
    Entry {
        id: String,
    },
    Annotation {
        id: String,
        /// Containing article, when known, so the annotation can be located.
        #[serde(default, rename = "articleId", skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "typescript", ts(optional))]
        article_id: Option<String>,
    },
    Note {
        id: String,
    },
}

impl Reference {
    pub fn id(&self) -> &str {
        match self {
            Reference::Entry { id } | Reference::Annotation { id, .. } | Reference::Note { id } => {
                id
            }
        }
    }
}

impl From<&Reference> for Kind {
    fn from(r: &Reference) -> Self {
        match r {
            Reference::Entry { .. } => Kind::Entry,
            Reference::Annotation { .. } => Kind::Annotation,
            Reference::Note { .. } => Kind::Note,
        }
    }
}

/// Text that may be absent. An empty string from a file or a form means that there is none.
pub(crate) fn non_empty(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.is_empty())
}

// ── Entry ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Entry {
    pub is_trashed: bool,
    pub resource_reference: ResourceReference,
    /// Whether the article has a comment of its own, as opposed to one on an annotation.
    pub(crate) has_comment: Knowable<bool>,
    pub(crate) has_annotations: Knowable<bool>,
    /// Readable file labels; an empty list explicitly carries no assignments.
    pub tags: TagValues,
    pub tag_ids: TagValues,
    pub id: String,
    pub url: String,
    pub title: String,
    pub created_at: String,
    pub published_at: Option<String>,
    pub updated_at: Option<String>,
    pub summary: Option<String>,
    pub is_unread: bool,
    pub is_favorite: bool,
    /// The bookmark color (from `Colorable`); `None` when uncolored.
    pub color: Option<String>,
    /// When the latest bookmark import listed the article. The index's summary columns do
    /// not report it.
    pub imported_at: Knowable<Option<String>>,
}

/// A value that its source may not report. `None` always means that there is none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Knowable<T> {
    Known(T),
    #[default]
    Unknown,
}

impl<T> Knowable<T> {
    /// The value from a source that has none when it cannot report one.
    pub(crate) fn from_source(value: Option<T>) -> Self {
        value.map_or(Self::Unknown, Self::Known)
    }

    /// The value, for callers that treat an unreported one as missing.
    pub fn known(self) -> Option<T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Unknown => None,
        }
    }

    pub(crate) fn as_ref(&self) -> Knowable<&T> {
        match self {
            Self::Known(value) => Knowable::Known(value),
            Self::Unknown => Knowable::Unknown,
        }
    }

    fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown)
    }
}

/// Tag names or IDs carried in an entity snapshot.
pub type TagValues = Knowable<Vec<String>>;

impl TagValues {
    pub(crate) fn as_deref(&self) -> Option<&[String]> {
        self.as_ref().known().map(Vec::as_slice)
    }
}

/// Original binary resource recorded by the Entry file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ResourceReference {
    #[default]
    Unknown,
    None,
    Stored(String),
}

impl ResourceReference {
    pub fn as_deref(&self) -> Option<&str> {
        match self {
            Self::Stored(reference) => Some(reference),
            Self::Unknown | Self::None => None,
        }
    }
}

#[cfg(feature = "typescript")]
impl Entry {
    /// An Entry with only its required values, for the generated UI samples.
    pub fn sample(id: &str) -> Self {
        Self {
            is_trashed: false,
            resource_reference: ResourceReference::Unknown,
            has_comment: Knowable::Unknown,
            has_annotations: Knowable::Unknown,
            tags: TagValues::Unknown,
            tag_ids: TagValues::Unknown,
            id: id.into(),
            url: "https://example.com/".into(),
            title: "Entry".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            published_at: None,
            updated_at: None,
            summary: None,
            is_unread: true,
            is_favorite: false,
            color: None,
            imported_at: Knowable::Unknown,
        }
    }
}

impl Entry {
    pub(crate) fn is_saved(&self) -> bool {
        crate::saved::entry_is_saved(self)
    }

    /// The title as the user sees it.
    pub fn title_text(&self) -> String {
        crate::html_text::html_to_text(&self.title)
    }
}

/// What the UI receives for an [`Entry`]. It borrows the Entry, so sending a list copies no text.
#[derive(Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(rename = "Entry"))]
#[serde(rename_all = "camelCase")]
pub struct EntryPayload<'a> {
    is_saved: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    tags: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    tag_ids: Option<&'a [String]>,
    /// The original binary resource: absent when unknown, null when there is none. For an
    /// annotation row, the parent article ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "typescript",
        ts(optional = nullable, as = "Option<String>")
    )]
    reference: Option<Option<&'a str>>,
    id: &'a str,
    url: &'a str,
    title: &'a str,
    created_at: &'a str,
    published_at: Option<&'a str>,
    updated_at: Option<&'a str>,
    summary: Option<&'a str>,
    is_unread: bool,
    is_trashed: bool,
    is_favorite: bool,
    color: Option<&'a str>,
    /// The date chosen by `effective_at`.
    #[cfg_attr(feature = "typescript", ts(as = "Option<String>"))]
    effective_at: Option<DateTime<Utc>>,
}

impl<'a> EntryPayload<'a> {
    pub(crate) fn new(
        entry: &'a Entry,
        annotation_parent: Option<&'a str>,
        is_saved: bool,
    ) -> Self {
        let reference = match (annotation_parent, &entry.resource_reference) {
            (Some(parent), _) => Some(Some(parent)),
            (None, ResourceReference::Unknown) => None,
            (None, reference) => Some(reference.as_deref()),
        };
        Self {
            is_saved,
            tags: entry.tags.as_deref(),
            tag_ids: entry.tag_ids.as_deref(),
            reference,
            id: &entry.id,
            url: &entry.url,
            title: &entry.title,
            created_at: &entry.created_at,
            published_at: entry.published_at.as_deref(),
            updated_at: entry.updated_at.as_deref(),
            summary: entry.summary.as_deref(),
            is_unread: entry.is_unread,
            is_trashed: entry.is_trashed,
            is_favorite: entry.is_favorite,
            color: entry.color.as_deref(),
            effective_at: entry.effective_at(),
        }
    }
}

impl<'a> From<&'a Entry> for EntryPayload<'a> {
    fn from(entry: &'a Entry) -> Self {
        Self::new(entry, None, entry.is_saved())
    }
}

impl Serialize for Entry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        EntryPayload::from(self).serialize(serializer)
    }
}

impl Entity for Entry {
    fn id(&self) -> &str {
        &self.id
    }
    fn title(&self) -> &str {
        &self.title
    }
}
impl ManagedEntity for Entry {
    fn created_at(&self) -> &str {
        &self.created_at
    }
    fn updated_at(&self) -> Option<&str> {
        self.updated_at.as_deref()
    }
    fn summary(&self) -> Option<&str> {
        self.summary.as_deref()
    }
    fn published_at(&self) -> Option<&str> {
        self.published_at.as_deref()
    }
    fn is_entry(&self) -> bool {
        true
    }
}
impl WebResource for Entry {
    fn url(&self) -> &str {
        &self.url
    }
}
impl Favoritable for Entry {
    fn is_favorite(&self) -> bool {
        self.is_favorite
    }
}
impl Colorable for Entry {
    fn color(&self) -> Option<&str> {
        self.color.as_deref()
    }
}

// ── Feed ──────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ArticleView {
    Summary,
    Reader,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pub id: String,
    pub article_view: Option<ArticleView>,
    pub url: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: Option<String>,
    pub summary: Option<String>,
    pub is_favorite: bool,
    pub entry_count: usize,
    pub unread_count: usize,
    pub saved_count: usize,
    /// The index could not be read, so the unread and Saved counts are unknown.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "typescript", ts(optional, as = "Option<bool>"))]
    pub count_pending: bool,
    /// The feed's entries, as references (`ManagedCollection<Entry>` membership).
    pub members: Vec<Reference>,
    /// The article IDs the saved `.atom` lists, when a Feed write read them, so the
    /// index can record each article's Feeds. Never sent to the frontend.
    #[serde(skip)]
    pub member_ids: Knowable<Vec<String>>,
    /// The saved `.atom` these values came from, so the index can tell whether its copy
    /// is current. Never sent to the frontend.
    #[serde(skip)]
    pub file: Knowable<crate::fs::FileStamp>,
}

impl Feed {
    /// The name as the user sees it.
    pub fn title_text(&self) -> String {
        crate::html_text::html_to_text(&self.title)
    }
}

impl Entity for Feed {
    fn id(&self) -> &str {
        &self.id
    }
    fn title(&self) -> &str {
        &self.title
    }
}
impl ManagedEntity for Feed {
    fn created_at(&self) -> &str {
        &self.created_at
    }
    fn updated_at(&self) -> Option<&str> {
        self.updated_at.as_deref()
    }
    fn summary(&self) -> Option<&str> {
        self.summary.as_deref()
    }
}
impl WebResource for Feed {
    fn url(&self) -> &str {
        &self.url
    }
}
impl Countable for Feed {
    fn entry_count(&self) -> usize {
        self.entry_count
    }
    fn unread_count(&self) -> usize {
        self.unread_count
    }
    fn saved_count(&self) -> usize {
        self.saved_count
    }
    fn count_pending(&self) -> bool {
        self.count_pending
    }
}
impl Favoritable for Feed {
    fn is_favorite(&self) -> bool {
        self.is_favorite
    }
}

// ── Topic ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: Option<String>,
    pub summary: Option<String>,
    pub threshold: Option<f32>,
    pub is_favorite: bool,
    pub entry_count: usize,
    pub unread_count: usize,
    pub saved_count: usize,
    /// The index could not be read, so every count is unknown.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "typescript", ts(optional, as = "Option<bool>"))]
    pub count_pending: bool,
    /// Curated members (`ManagedCollection<Entry | Annotation | Note>` membership).
    pub members: Vec<Reference>,
}

impl Topic {
    /// The title as the user sees it.
    pub fn title_text(&self) -> String {
        crate::html_text::html_to_text(&self.title)
    }

    /// The summary as the user typed it, with its line breaks.
    pub fn summary_text(&self) -> String {
        let lines = self.summary.iter().flat_map(|summary| summary.lines());
        lines
            .map(crate::html_text::html_to_text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Entity for Topic {
    fn id(&self) -> &str {
        &self.id
    }
    fn title(&self) -> &str {
        &self.title
    }
}
impl ManagedEntity for Topic {
    fn created_at(&self) -> &str {
        &self.created_at
    }
    fn updated_at(&self) -> Option<&str> {
        self.updated_at.as_deref()
    }
    fn summary(&self) -> Option<&str> {
        self.summary.as_deref()
    }
}
impl Countable for Topic {
    fn entry_count(&self) -> usize {
        self.entry_count
    }
    fn unread_count(&self) -> usize {
        self.unread_count
    }
    fn saved_count(&self) -> usize {
        self.saved_count
    }
    fn count_pending(&self) -> bool {
        self.count_pending
    }
}
impl Favoritable for Topic {
    fn is_favorite(&self) -> bool {
        self.is_favorite
    }
}

// ── Article (a loaded, content-bearing Entry; kind stays "entry") ───────────────

#[derive(Debug, Clone)]
pub struct Article {
    /// Whole-article comment, independent of color.
    pub comment: Option<String>,
    pub meta: Entry,
    pub content: String,
    pub annotations: Vec<Annotation>,
    pub favicon: Option<String>,
}

/// What the UI receives for an [`Article`].
#[derive(Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(rename = "Article"))]
#[serde(rename_all = "camelCase")]
pub struct ArticlePayload<'a> {
    comment: Option<&'a str>,
    #[serde(flatten)]
    meta: EntryPayload<'a>,
    content: &'a str,
    annotations: Vec<AnnotationPayload<'a>>,
    favicon: Option<&'a str>,
}

/// What the UI receives for an [`Annotation`] in an [`Article`].
#[derive(Serialize)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename = "SavedAnnotation")
)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationPayload<'a> {
    #[serde(flatten)]
    annotation: &'a Annotation,
    is_saved: bool,
}

impl<'a> From<&'a Article> for ArticlePayload<'a> {
    fn from(article: &'a Article) -> Self {
        Self {
            comment: article.comment.as_deref(),
            meta: (&article.meta).into(),
            content: &article.content,
            annotations: article
                .annotations
                .iter()
                .map(|annotation| AnnotationPayload {
                    annotation,
                    is_saved: crate::saved::ANNOTATION_IS_SAVED,
                })
                .collect(),
            favicon: article.favicon.as_deref(),
        }
    }
}

impl Serialize for Article {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ArticlePayload::from(self).serialize(serializer)
    }
}

impl Entity for Article {
    fn id(&self) -> &str {
        self.meta.id()
    }
    fn title(&self) -> &str {
        self.meta.title()
    }
}
impl ManagedEntity for Article {
    fn created_at(&self) -> &str {
        self.meta.created_at()
    }
    fn updated_at(&self) -> Option<&str> {
        self.meta.updated_at()
    }
    fn summary(&self) -> Option<&str> {
        self.meta.summary()
    }
    fn published_at(&self) -> Option<&str> {
        self.meta.published_at()
    }
    fn is_entry(&self) -> bool {
        true
    }
}
impl WebResource for Article {
    fn url(&self) -> &str {
        self.meta.url()
    }
}
impl Colorable for Article {
    fn color(&self) -> Option<&str> {
        self.meta.color()
    }
}
impl Commentable for Article {
    fn comment(&self) -> Option<&str> {
        self.comment.as_deref()
    }
}
impl Document for Article {
    fn content(&self) -> &str {
        &self.content
    }
}

// ── Note (a standalone document with no web presence; counterpart to Article) ──────────

#[derive(Debug, Clone, Serialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: Option<String>,
    pub comment: Option<String>,
    pub content: String,
    pub color: Option<String>,
}

impl Entity for Note {
    fn id(&self) -> &str {
        &self.id
    }
    fn title(&self) -> &str {
        &self.title
    }
}
impl ManagedEntity for Note {
    fn created_at(&self) -> &str {
        &self.created_at
    }
    fn updated_at(&self) -> Option<&str> {
        self.updated_at.as_deref()
    }
}
impl Commentable for Note {
    fn comment(&self) -> Option<&str> {
        self.comment.as_deref()
    }
}
impl Document for Note {
    fn content(&self) -> &str {
        &self.content
    }
}
impl Colorable for Note {
    fn color(&self) -> Option<&str> {
        self.color.as_deref()
    }
}

// ── Annotation (a colored span of an article, with an optional comment) ──────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    #[serde(default, skip_serializing_if = "TagValues::is_unknown")]
    #[cfg_attr(feature = "typescript", ts(optional, as = "Option<Vec<String>>"))]
    pub tag_ids: TagValues,
    /// Readable source labels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "typescript", ts(optional, as = "Option<Vec<String>>"))]
    pub tags: Vec<String>,
    pub id: String,
    /// `title` (from `Entity`) is the highlighted text; carried so it lists in mixed collections.
    pub title: String,
    /// The parent article id.
    pub reference: String,
    /// One text segment per block-level element covered by the selection.
    pub text: Vec<String>,
    /// 0-based occurrence index for each corresponding entry in `text`.
    pub occurrence: Vec<u32>,
    pub color: String,
    /// The user's comment on the highlight.
    pub comment: Option<String>,
    pub created_at: String,
}

impl Entity for Annotation {
    fn id(&self) -> &str {
        &self.id
    }
    fn title(&self) -> &str {
        &self.title
    }
}
impl ManagedEntity for Annotation {
    fn created_at(&self) -> &str {
        &self.created_at
    }
}
impl Commentable for Annotation {
    fn comment(&self) -> Option<&str> {
        self.comment.as_deref()
    }
}
impl Colorable for Annotation {
    fn color(&self) -> Option<&str> {
        Some(&self.color)
    }
}

#[cfg(test)]
mod effective_date_tests {
    use super::*;

    const NOW: &str = "2026-12-21T12:00:00Z";

    fn at(value: &str) -> DateTime<Utc> {
        value.parse().unwrap()
    }

    fn entry(updated: Option<&str>, published: Option<&str>, created: &str) -> Entry {
        Entry {
            resource_reference: Default::default(),
            imported_at: Knowable::Unknown,
            tag_ids: Default::default(),
            is_trashed: false,
            has_comment: Knowable::Unknown,
            has_annotations: Knowable::Unknown,
            id: "entry".into(),
            url: "https://example.org".into(),
            title: "Title".into(),
            created_at: created.into(),
            published_at: published.map(str::to_owned),
            updated_at: updated.map(str::to_owned),
            summary: None,
            is_unread: true,
            is_favorite: false,
            color: None,
            tags: TagValues::Unknown,
        }
    }

    fn date(entry: &Entry, now: &str) -> Option<DateTime<Utc>> {
        effective_at_as(entry, at(now))
    }

    #[test]
    fn an_eligible_update_takes_precedence_over_publication() {
        let entry = entry(
            Some("2026-12-20T18:00:00Z"),
            Some("2026-12-19T00:00:00Z"),
            "2026-12-20T12:00:00Z",
        );
        assert_eq!(date(&entry, NOW), Some(at("2026-12-20T18:00:00Z")));
    }

    #[test]
    fn a_future_update_falls_back_to_an_eligible_publication() {
        let entry = entry(
            Some("2026-12-23T00:00:00Z"),
            Some("2026-12-19T00:00:00Z"),
            "2026-12-20T12:00:00Z",
        );
        assert_eq!(date(&entry, NOW), Some(at("2026-12-19T00:00:00Z")));
    }

    #[test]
    fn future_publisher_dates_fall_back_to_first_seen() {
        let entry = entry(
            Some("2026-12-23T00:00:00Z"),
            Some("2026-12-22T00:00:00Z"),
            "2026-12-20T12:00:00Z",
        );
        assert_eq!(date(&entry, NOW), Some(at("2026-12-20T12:00:00Z")));
    }

    #[test]
    fn a_timestamp_equal_to_the_evaluation_time_is_eligible() {
        let entry = entry(
            Some(NOW),
            Some("2026-12-19T00:00:00Z"),
            "2026-12-20T12:00:00Z",
        );
        assert_eq!(date(&entry, NOW), Some(at(NOW)));
    }

    #[test]
    fn no_date_is_chosen_when_every_candidate_is_unavailable_or_future() {
        let entry = entry(
            Some("1970-01-01T00:00:00Z"),
            Some("invalid"),
            "2026-12-22T00:00:00Z",
        );
        assert_eq!(date(&entry, NOW), None);
    }

    #[test]
    fn a_future_timestamp_is_selected_once_the_evaluation_time_reaches_it() {
        let entry = entry(
            Some("2026-12-23T00:00:00Z"),
            Some("2026-12-19T00:00:00Z"),
            "2026-12-20T12:00:00Z",
        );
        assert_eq!(
            date(&entry, "2026-12-22T23:59:59Z"),
            Some(at("2026-12-19T00:00:00Z"))
        );
        assert_eq!(
            date(&entry, "2026-12-23T00:00:00Z"),
            Some(at("2026-12-23T00:00:00Z"))
        );
        assert_eq!(
            date(&entry, "2026-12-24T00:00:00Z"),
            Some(at("2026-12-23T00:00:00Z"))
        );
    }

    #[test]
    fn other_entity_types_keep_future_dates() {
        let annotation = crate::types::ListEntity {
            tag_ids: Default::default(),
            is_saved: true,
            id: "annotation".into(),
            title: "Highlight".into(),
            created_at: "2026-12-23T00:00:00Z".into(),
            url: "https://example.org".into(),
            is_unread: false,
            is_favorite: false,
            reference: Some("parent".into()),
            color: Some("red".into()),
            published_at: None,
            updated_at: None,
        };
        assert_eq!(
            effective_at_as(&annotation, at(NOW)),
            Some(at("2026-12-23T00:00:00Z"))
        );
    }
}
