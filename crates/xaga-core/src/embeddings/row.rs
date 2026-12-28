//! The domain-object → `EmbeddingEntry` mapping — the indexing layer's inbound boundary.
//!
//! Lives here (not in persistence) so persistence has no dependency on `embeddings::db`. The
//! indexing consumer builds LanceDB rows from queued `Entry`, `Article`, `Topic`, and `Feed`
//! values. An `Entry` carries metadata alone; an `Article` also carries its body and annotations.
//!
//! Reading state, color markings, and derived favorite state have dedicated columns.

use sha2::Digest;

use crate::domain::Knowable;
use crate::html_text::html_to_text;
use crate::types::{Article, Entry, Favoritable, Feed, Kind, Topic};

use super::db::{EmbeddingEntry, FeedDetails};

/// The text of a row's saved title, as the user sees it. An annotation's or a Topic's title is
/// the user's own text and stays as it is.
pub(crate) fn title_text(kind: Kind, title: &str) -> String {
    match kind {
        Kind::Entry | Kind::Feed => html_to_text(title),
        Kind::Annotation | Kind::Topic | Kind::Note => title.to_owned(),
    }
}

/// The text of a Feed row's saved description, as the user sees it. No other row has one.
pub(crate) fn summary_text(kind: Kind, summary: &str) -> Option<String> {
    (kind == Kind::Feed).then(|| html_to_text(summary))
}

/// SHA-256 checksum of the embeddable content (title + embed text). Annotations are embedded as
/// separate rows and are not included here. Shared by the row build and the embed-gate so both
/// agree on when a re-embed is needed.
pub(crate) fn checksum(title: &str, embed_text: &str) -> String {
    let mut h = sha2::Sha256::new();
    h.update(title.as_bytes());
    h.update(b"\n\n");
    h.update(embed_text.as_bytes());
    hex::encode(h.finalize())
}

/// The text embedded for an entry: its summary when present, otherwise the article body.
pub(crate) fn article_embed_text(article: &Article) -> &str {
    entry_embed_text(&article.meta, &article.content)
}

pub(crate) fn entry_embed_text<'a>(entry: &'a Entry, body: &'a str) -> &'a str {
    entry.summary.as_deref().unwrap_or(body)
}

/// The text embedded for a topic: its summary (the `summary` key); empty when absent.
pub(crate) fn topic_embed_text(topic: &Topic) -> &str {
    topic.summary.as_deref().unwrap_or("")
}

/// The details a Feed's row records. `None` when the Feed was not read from its saved file.
pub(crate) fn feed_details(feed: &Feed) -> Option<FeedDetails> {
    Some(FeedDetails {
        article_view: feed.article_view,
        entry_count: feed.entry_count,
        publisher_dated: feed.updated_at.is_some(),
        file: feed.file.known()?,
    })
}

/// The text embedded for a feed: the text of its summary (the `atom:subtitle`, mapped to the domain
/// `summary` by persistence); empty when absent. Embedding real feed content is what makes
/// feeds surface as semantic search hits — the UI combines them with its local name/URL filter
/// (hybrid feed search, `SearchResultList.tsx`).
pub(crate) fn feed_embed_text(feed: &Feed) -> String {
    html_to_text(feed.summary.as_deref().unwrap_or(""))
}

/// An absent publisher date needs an index-write timestamp on reconciliation.
pub(crate) fn feed_dates_match(feed: &Feed, created_at: &str, updated_at: &str) -> bool {
    feed.created_at == created_at && feed.updated_at.as_deref() == Some(updated_at)
}

struct RowFields {
    source: String,
    published_at: String,
    updated_at: String,
    color: String,
    imported_at: String,
    tags: Vec<String>,
    is_unread: bool,
    is_trashed: bool,
    has_comment: bool,
}

impl EmbeddingEntry {
    fn from_entity(
        entity: &impl Favoritable,
        kind: Kind,
        embed_text: &str,
        vector: Option<Vec<f32>>,
        fields: RowFields,
    ) -> Self {
        Self {
            id: entity.id().to_owned(),
            kind,
            source: fields.source,
            title: entity.title().to_owned(),
            created_at: entity.created_at().to_owned(),
            published_at: fields.published_at,
            updated_at: fields.updated_at,
            checksum: checksum(&title_text(kind, entity.title()), embed_text),
            reference: String::new(),
            color: fields.color,
            summary: entity.summary().unwrap_or_default().to_owned(),
            tags: fields.tags,
            // Reconciliation fills Topic and annotation relationships separately.
            topics: Vec::new(),
            entities: Vec::new(),
            // Feed membership is set from the `.atom` files, never from the entity.
            feeds: Vec::new(),
            feed_details: None,
            imported_at: fields.imported_at,
            is_unread: fields.is_unread,
            is_favorite: entity.is_favorite(),
            is_trashed: fields.is_trashed,
            has_comment: fields.has_comment,
            vector,
        }
    }

    /// Builds an entry row from an Article and resolved tag IDs.
    pub(crate) fn from_article(
        article: &Article,
        vector: Option<Vec<f32>>,
        tags: Vec<String>,
    ) -> Self {
        Self::from_entry(&article.meta, &article.content, vector, tags)
    }

    pub(crate) fn from_entry(
        meta: &Entry,
        body: &str,
        vector: Option<Vec<f32>>,
        tags: Vec<String>,
    ) -> Self {
        Self::from_entity(
            meta,
            Kind::Entry,
            entry_embed_text(meta, body),
            vector,
            RowFields {
                source: meta.url.clone(),
                published_at: meta.published_at.clone().unwrap_or_default(),
                updated_at: meta.updated_at.clone().unwrap_or_default(),
                color: meta.color.clone().unwrap_or_default(),
                imported_at: meta
                    .imported_at
                    .clone()
                    .known()
                    .flatten()
                    .unwrap_or_default(),
                tags,
                is_unread: meta.is_unread,
                is_trashed: meta.is_trashed,
                has_comment: meta.has_comment.known().unwrap_or_default(),
            },
        )
    }

    /// Builds a feed row, using the current index-write time when the source has no publisher date.
    pub(crate) fn from_feed(feed: &Feed, vector: Option<Vec<f32>>) -> Self {
        let row = Self::from_entity(
            feed,
            Kind::Feed,
            &feed_embed_text(feed),
            vector,
            RowFields {
                source: feed.url.clone(),
                published_at: String::new(),
                updated_at: feed
                    .updated_at
                    .clone()
                    .unwrap_or_else(|| chrono::Utc::now().to_rfc3339()),
                color: String::new(),
                imported_at: String::new(),
                tags: Vec::new(),
                is_unread: false,
                is_trashed: false,
                has_comment: false,
            },
        );
        Self {
            feed_details: feed_details(feed),
            ..row
        }
    }

    /// The Feed this row records, without its counts or whether it is a favorite. `None`
    /// when the row lacks the details.
    pub(crate) fn into_feed(self) -> Option<Feed> {
        let details = self.feed_details?;
        Some(Feed {
            id: self.id,
            article_view: details.article_view,
            url: self.source,
            title: self.title,
            created_at: self.created_at,
            updated_at: details.publisher_dated.then_some(self.updated_at),
            summary: Some(self.summary).filter(|summary| !summary.is_empty()),
            is_favorite: false,
            entry_count: details.entry_count,
            unread_count: 0,
            saved_count: 0,
            count_pending: false,
            members: vec![],
            member_ids: Default::default(),
            file: Knowable::Known(details.file),
        })
    }

    pub(crate) fn from_topic(topic: &Topic, vector: Option<Vec<f32>>) -> Self {
        Self::from_entity(
            topic,
            Kind::Topic,
            topic_embed_text(topic),
            vector,
            RowFields {
                source: String::new(),
                published_at: String::new(),
                updated_at: topic.updated_at.clone().unwrap_or_default(),
                color: String::new(),
                imported_at: String::new(),
                tags: Vec::new(),
                is_unread: false,
                is_trashed: false,
                has_comment: false,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Entry, Reference};
    use chrono::{DateTime, Utc};

    fn assert_common_fields(
        row: &EmbeddingEntry,
        entity: &impl Favoritable,
        kind: Kind,
        embed_text: &str,
        vector: Option<&[f32]>,
    ) {
        assert_eq!(row.id, entity.id());
        assert_eq!(row.kind, kind);
        assert_eq!(row.title, entity.title());
        assert_eq!(row.created_at, entity.created_at());
        assert_eq!(row.summary, entity.summary().unwrap_or_default());
        assert_eq!(row.checksum, checksum(entity.title(), embed_text));
        assert_eq!(row.is_favorite, entity.is_favorite());
        assert_eq!(row.vector.as_deref(), vector);
        assert!(row.reference.is_empty());
        assert!(row.topics.is_empty());
        assert!(row.entities.is_empty());
    }

    #[test]
    fn article_row_preserves_metadata_and_uses_the_body_without_a_summary() {
        let mut article = Article {
            comment: None,
            meta: Entry {
                resource_reference: Default::default(),
                imported_at: Default::default(),
                tag_ids: Default::default(),
                is_trashed: false,
                has_comment: Default::default(),
                has_annotations: Default::default(),
                id: "entry".into(),
                url: "https://example.com/article".into(),
                title: "Article".into(),
                created_at: "created".into(),
                published_at: Some("published".into()),
                updated_at: None,
                summary: None,
                tags: crate::domain::TagValues::Known(vec!["Readable tag".into()]),
                is_unread: true,
                is_favorite: true,
                color: Some("blue".into()),
            },
            content: "Article body".into(),
            annotations: vec![],
            favicon: None,
        };
        let row = EmbeddingEntry::from_article(&article, None, vec!["tag-id".into()]);
        assert_common_fields(&row, &article.meta, Kind::Entry, &article.content, None);
        assert_eq!(row.source, article.meta.url);
        assert_eq!(row.published_at, "published");
        assert!(row.updated_at.is_empty());
        assert_eq!(row.color, "blue");
        assert_eq!(row.tags, ["tag-id"]);
        assert!(row.is_unread);

        article.meta.summary = Some("Article summary".into());
        let row = EmbeddingEntry::from_article(&article, Some(vec![0.5]), vec![]);
        assert_common_fields(
            &row,
            &article.meta,
            Kind::Entry,
            "Article summary",
            Some(&[0.5]),
        );
    }

    #[test]
    fn topic_row_leaves_relationships_for_reconciliation() {
        let topic = Topic {
            id: "topic".into(),
            title: "Topic".into(),
            created_at: "created".into(),
            updated_at: Some("updated".into()),
            summary: Some("Topic summary".into()),
            threshold: None,
            is_favorite: true,
            entry_count: 1,
            unread_count: 1,
            saved_count: 0,
            count_pending: false,
            members: vec![Reference::Entry { id: "entry".into() }],
        };
        let row = EmbeddingEntry::from_topic(&topic, Some(vec![0.25]));
        assert_common_fields(&row, &topic, Kind::Topic, "Topic summary", Some(&[0.25]));
        assert!(row.source.is_empty());
        assert!(row.published_at.is_empty());
        assert_eq!(row.updated_at, "updated");
        assert!(row.color.is_empty());
        assert!(row.tags.is_empty());
        assert!(!row.is_unread);
    }

    #[test]
    fn feed_row_preserves_update_date_or_uses_index_write_time() {
        let mut feed = Feed {
            article_view: None,
            id: "feed".into(),
            url: "https://example.com/feed".into(),
            title: "Feed".into(),
            created_at: "created".into(),
            updated_at: None,
            summary: Some("Feed summary".into()),
            is_favorite: false,
            entry_count: 1,
            unread_count: 1,
            saved_count: 0,
            count_pending: false,
            members: vec![Reference::Entry { id: "entry".into() }],
            member_ids: Default::default(),
            file: Default::default(),
        };
        let before = Utc::now();
        let row = EmbeddingEntry::from_feed(&feed, Some(vec![0.75]));
        let after = Utc::now();
        let updated = DateTime::parse_from_rfc3339(&row.updated_at)
            .unwrap()
            .with_timezone(&Utc);
        assert!((before..=after).contains(&updated));
        assert_common_fields(&row, &feed, Kind::Feed, "Feed summary", Some(&[0.75]));
        assert_eq!(row.source, feed.url);
        assert!(row.published_at.is_empty());
        assert!(row.color.is_empty());
        assert!(row.tags.is_empty());
        assert!(!row.is_unread);

        feed.updated_at = Some("publisher update".into());
        let row = EmbeddingEntry::from_feed(&feed, None);
        assert_eq!(row.updated_at, "publisher update");
    }
}
