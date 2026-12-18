mod lifecycle;
mod mutations;
mod queries;
mod schema;
mod similarity;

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
use crate::types::{EmbeddedEntry, Entry, Kind, PartialAnnotation};

use schema::{
    BatchSummaryColumns, create_empty_documents_table, entries_from_batches, entries_to_batch,
    entry_to_batch, list_entities_from_batches, make_schema,
};

impl Kind {
    /// SQL predicate selecting rows of this kind via the `kind` column. A DB-layer
    /// concern, kept here rather than on the domain type in `types.rs`.
    pub(crate) fn predicate(&self) -> String {
        format!("kind = '{}'", self.as_str())
    }
}

/// Per-kind row counts for `embeddings status`: how many rows of each kind exist
/// and how many already have a computed vector. `total - embedded` is the count of
/// rows inserted but still awaiting embedding (null vector).
pub struct KindStatus {
    pub kind: String,
    pub total: usize,
    pub embedded: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct AllEntitiesCounts {
    pub entry_count: usize,
    pub unread_count: usize,
    pub saved_count: usize,
}

/// Selects Entry and annotation rows. A row matches every Tag group by carrying any
/// ID of the group, and matches each other criterion that is set.
#[derive(Debug, Default)]
pub(crate) struct EntityCriteria {
    pub(crate) tag_groups: Vec<Vec<String>>,
    pub(crate) is_unread: Option<bool>,
    pub(crate) colors: Vec<String>,
}

/// The unread articles and the Saved articles and annotations that carry a Tag.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagCounts {
    pub id: String,
    pub unread_count: usize,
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
    pub is_unread: bool,
    pub is_pinned: bool,
    pub is_trashed: bool,
    /// `None` until the embedding is computed (row may be inserted before embedding).
    pub vector: Option<Vec<f32>>,
}

#[derive(Clone)]
pub struct EmbeddingsDb {
    tag_resolver: crate::tags::CachedResolver,
    _connection: lancedb::Connection,
    table: lancedb::Table,
    schema: Arc<Schema>,
    /// Set on a writer handle owned by a running library writer; see
    /// [`EmbeddingsDb::guard_mutations`].
    ownership: Option<crate::library_writer::Ownership>,
}

#[cfg(test)]
mod tests;
