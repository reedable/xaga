pub(crate) mod filter;
mod lifecycle;
mod mutations;
mod queries;
pub(crate) mod rows;
mod schema;
mod similarity;
mod topic_scores;

pub(crate) use topic_scores::topic_threshold;

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use arrow_array::builder::{ListBuilder, StringBuilder};
use arrow_array::{
    Array, BooleanArray, FixedSizeListArray, Float32Array, ListArray, RecordBatch,
    RecordBatchIterator, RecordBatchReader, StringArray,
};
use arrow_buffer::NullBuffer;
use arrow_schema::{DataType, Field, Schema};
use futures::TryStreamExt;
use lancedb::DistanceType;
use lancedb::query::{ExecutableQuery, QueryBase, Select};

use super::EmbeddingsError;
use crate::fs::FileLock;
use crate::site::SiteHostname;
use crate::types::{EmbeddedEntry, Entry, Kind};

use schema::{
    BatchSummaryColumns, FAVORITE_COLUMN, create_empty_documents_table, entries_from_batches,
    entries_to_batch, entry_to_batch, list_entities_from_batches, make_schema,
};

/// Per-kind row counts for `embeddings status`: how many rows of each kind exist
/// and how many already have a computed vector. `total - embedded` is the count of
/// rows inserted but still awaiting embedding (null vector).
pub struct KindStatus {
    pub kind: String,
    pub total: usize,
    pub embedded: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AllEntitiesCounts {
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

/// Whether a row must match every selected Tag or Topic, or at least one.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TagMatch {
    #[default]
    All,
    Any,
}

/// Selects Entry and annotation rows. A row matches a Tag group by carrying any ID
/// of the group, and must match every group or at least one by `tag_match`. It also
/// matches each other criterion that is set.
#[derive(Debug, Clone, Default)]
pub(crate) struct EntityCriteria {
    pub(crate) tag_groups: Vec<Vec<String>>,
    pub(crate) tag_match: TagMatch,
    pub(crate) is_unread: Option<bool>,
    pub(crate) colors: Vec<String>,
    /// Topic IDs: a row must belong to every one, or to at least one, by `topic_match`.
    pub(crate) topic_ids: Vec<String>,
    pub(crate) topic_match: TagMatch,
    /// Lowercase words to find in the title, URL, or summary; empty finds every row.
    pub(crate) text: String,
    /// The criteria this query extends: a row must match them too.
    pub(crate) within: Option<Box<EntityCriteria>>,
}

impl EntityCriteria {
    /// Whether `item` matches the Tag, Topic, color, and read criteria, as the query built
    /// from them decides. `text` and `within`, which no Smart Folder has, are not checked.
    pub(crate) fn matches(&self, item: &ItemRow) -> bool {
        let has = |ids: &[&str], id: &String| ids.contains(&id.as_str());
        let in_group = |group: &Vec<String>| group.iter().any(|id| has(&item.tag_ids, id));
        let in_topic = |id: &String| has(&item.topic_ids, id);
        let tagged = match self.tag_match {
            TagMatch::All => self.tag_groups.iter().all(in_group),
            TagMatch::Any => self.tag_groups.is_empty() || self.tag_groups.iter().any(in_group),
        };
        let in_topics = match self.topic_match {
            TagMatch::All => self.topic_ids.iter().all(in_topic),
            TagMatch::Any => self.topic_ids.is_empty() || self.topic_ids.iter().any(in_topic),
        };
        tagged
            && in_topics
            && self.is_unread.is_none_or(|unread| unread == item.is_unread)
            && (self.colors.is_empty() || self.colors.iter().any(|color| color == item.color))
    }
}

/// What decides which Collections list an Entry or annotation.
pub(crate) struct ItemRow<'a> {
    pub(crate) kind: Kind,
    pub(crate) id: &'a str,
    pub(crate) url: &'a str,
    /// The Site of `url`, kept because parsing it for each folder is slow.
    pub(crate) hostname: OnceCell<Option<SiteHostname>>,
    pub(crate) color: &'a str,
    pub(crate) is_unread: bool,
    pub(crate) tag_ids: Vec<&'a str>,
    /// `None` until recovery has filled Feed membership for the row.
    pub(crate) feed_ids: Option<Vec<&'a str>>,
    pub(crate) topic_ids: Vec<&'a str>,
}

/// An Entry or annotation row with the Feeds and Topics its row records.
pub(crate) struct IndexedRow {
    pub(crate) row: EmbeddedEntry,
    /// `None` until recovery has filled Feed membership for the row.
    pub(crate) feed_ids: Option<Vec<String>>,
    pub(crate) topic_ids: Vec<String>,
}

/// A row that still waits for a vector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingRow {
    pub(crate) id: String,
    pub(crate) kind: Kind,
    /// The parent article of an annotation. Empty for other rows.
    pub(crate) reference: String,
}

/// The articles, the unread articles, and the Saved articles and annotations that carry a Tag.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TagCounts {
    pub id: String,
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

pub struct EmbeddingEntry {
    pub id: String,
    /// Row kind discriminator. Stored as the `kind` Utf8 column via `Kind::as_str`.
    pub kind: Kind,
    pub source: String,
    pub title: String,
    pub created_at: String,
    pub published_at: String,
    pub updated_at: String,
    pub checksum: String,
    /// For annotation rows: the parent article ID. Empty for regular entries.
    pub reference: String,
    /// Article marking or annotation highlight color. Empty for unmarked Entries.
    pub color: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub topics: Vec<String>,
    /// Entry rows track annotation IDs so recovery can detect drift after an
    /// interrupted write. Legacy Topic rows can still carry prior memberships
    /// from older caches. A missing or null column reads as empty.
    pub entities: Vec<String>,
    /// For Entry rows: the Feeds whose `.atom` lists the Entry, as Feed IDs. Feed
    /// membership is owned by the `.atom` files; see [`EmbeddingsDb::update_feed_members`].
    pub feeds: Vec<String>,
    /// For Feed rows: what the Feed list needs beside the other columns. `None` until a
    /// Feed write or recovery fills it.
    pub feed_details: Option<FeedDetails>,
    /// For Entry rows: when the latest bookmark import listed the article. Empty when
    /// none did.
    pub imported_at: String,
    pub is_unread: bool,
    pub is_favorite: bool,
    pub is_trashed: bool,
    /// For Entry rows: whether the article has a comment. Its text is not indexed.
    pub has_comment: bool,
    /// `None` until the embedding is computed (row may be inserted before embedding).
    pub vector: Option<Vec<f32>>,
}

/// The details of a Feed that only its row has, saved as JSON in one column.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FeedDetails {
    pub(crate) article_view: Option<crate::types::ArticleView>,
    pub(crate) entry_count: usize,
    /// Whether the row's `updated_at` is the publisher's date, not when it was indexed.
    pub(crate) publisher_dated: bool,
    /// The `.atom` file the row was built from.
    pub(crate) file: crate::fs::FileStamp,
}

#[derive(Clone)]
pub struct EmbeddingsDb {
    tag_resolver: crate::tags::CachedResolver,
    _connection: lancedb::Connection,
    table: lancedb::Table,
    schema: Arc<Schema>,
    /// Whether the table has `is_saved`; see [`EmbeddingsDb::saved`].
    has_saved_column: bool,
    /// Set on a writer handle owned by a running library writer; see
    /// [`EmbeddingsDb::set_mutation_ownership`].
    ownership: Option<crate::library_writer::Ownership>,
    /// The loaded Topics that rows written through this handle are scored against;
    /// `None` until loaded. Shared by the handle's clones.
    topic_scorer: Arc<std::sync::RwLock<Option<topic_scores::TopicScorer>>>,
    /// Where the values that every row is scored against are recorded; see [`topic_scores`].
    topic_records_path: Arc<std::path::PathBuf>,
    /// Set once the Topic records are cleared because a row was written before the
    /// Topics loaded. Shared by the handle's clones.
    topic_records_cleared: Arc<tokio::sync::OnceCell<()>>,
    /// The oldest version that the next compaction keeps: the one that the previous
    /// compaction left, or the one that was opened. Shared by the handle's clones.
    keep_from: Arc<std::sync::atomic::AtomicU64>,
}

#[cfg(test)]
mod bulk_insert_scaling;
#[cfg(test)]
mod count_scaling;
#[cfg(test)]
mod history_unread_scaling;
#[cfg(test)]
mod read_handle_scaling;
#[cfg(test)]
mod recovery_meta_scaling;
#[cfg(test)]
mod tests;
