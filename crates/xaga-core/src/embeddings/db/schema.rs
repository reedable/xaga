use super::*;
use crate::domain::{Knowable, TagValues};
use crate::embeddings::row::{summary_text, title_text};

pub(super) const EMBEDDING_DIM: i32 = 384;

/// Whether the row is in Favorites. Tables created before Favorites had its name
/// use this column name, and it is kept so that they need no conversion.
pub(super) const FAVORITE_COLUMN: &str = "is_pinned";

pub(super) fn make_schema() -> Arc<Schema> {
    Arc::new(Schema::new(vec![
        Field::new("id", DataType::Utf8, false),
        Field::new("kind", DataType::Utf8, false),
        Field::new("source", DataType::Utf8, false),
        Field::new("title", DataType::Utf8, false),
        Field::new("created_at", DataType::Utf8, false),
        Field::new("published_at", DataType::Utf8, false),
        Field::new("updated_at", DataType::Utf8, false),
        Field::new("checksum", DataType::Utf8, false),
        Field::new("reference", DataType::Utf8, false),
        Field::new("color", DataType::Utf8, false),
        Field::new("summary", DataType::Utf8, false),
        Field::new(
            "tags",
            DataType::List(Arc::new(Field::new("item", DataType::Utf8, true))),
            false,
        ),
        Field::new(
            "topics",
            DataType::List(Arc::new(Field::new("item", DataType::Utf8, true))),
            false,
        ),
        // Nullable so it can be added to a pre-existing table via `add_columns(AllNulls)`
        // (metadata-only); existing rows read back empty.
        Field::new(
            "items",
            DataType::List(Arc::new(Field::new("item", DataType::Utf8, true))),
            true,
        ),
        Field::new("is_unread", DataType::Boolean, false),
        Field::new(FAVORITE_COLUMN, DataType::Boolean, false),
        Field::new(
            "vector",
            DataType::FixedSizeList(
                Arc::new(Field::new("item", DataType::Float32, true)),
                EMBEDDING_DIM,
            ),
            true,
        ),
        Field::new("is_trashed", DataType::Boolean, true),
        // Derived from kind, color, has_comment, tags and items (`crate::saved::row_is_saved`)
        // so Saved is a bitmap-indexed predicate that reads no list column.
        Field::new("is_saved", DataType::Boolean, true),
        // The Feeds whose `.atom` lists the Entry. Nullable so it can be added to an
        // existing table without rewriting it; recovery fills it from the `.atom` files.
        Field::new(
            "feeds",
            DataType::List(Arc::new(Field::new("item", DataType::Utf8, true))),
            true,
        ),
        // [`FeedDetails`] as JSON, null on other rows. Nullable for the same reason as `feeds`.
        Field::new("feed_details", DataType::Utf8, true),
        // When a bookmark import last listed the Entry, empty or null when none did.
        // Nullable for the same reason as `feeds`; recovery fills it from the Entry files.
        Field::new("imported_at", DataType::Utf8, true),
        // Whether an Entry has a comment; null reads as none. Nullable for the same reason.
        Field::new("has_comment", DataType::Boolean, true),
        // `title`, and a Feed's `summary`, as the user sees them, which text filters match.
        // Derived from the saved form when a row is written. Nullable for the same reason;
        // the upgrade to 0.36 fills them.
        Field::new("title_text", DataType::Utf8, true),
        Field::new("summary_text", DataType::Utf8, true),
    ]))
}

pub(super) fn entry_to_batch(
    entry: EmbeddingEntry,
    schema: &Arc<Schema>,
) -> Result<RecordBatch, EmbeddingsError> {
    entries_to_batch(vec![entry], schema)
}

/// Builds a record batch from many entries: one column per field, one row per entry.
/// A null vector is stored as `EMBEDDING_DIM` placeholder slots marked invalid via the
/// validity bitmap.
pub(super) fn entries_to_batch(
    entries: Vec<EmbeddingEntry>,
    schema: &Arc<Schema>,
) -> Result<RecordBatch, EmbeddingsError> {
    let n = entries.len();
    let dim = EMBEDDING_DIM as usize;

    let mut ids = Vec::with_capacity(n);
    let mut kinds = Vec::with_capacity(n);
    let mut sources = Vec::with_capacity(n);
    let mut titles = Vec::with_capacity(n);
    let mut created_ats = Vec::with_capacity(n);
    let mut published_ats = Vec::with_capacity(n);
    let mut updated_ats = Vec::with_capacity(n);
    let mut checksums = Vec::with_capacity(n);
    let mut references = Vec::with_capacity(n);
    let mut colors = Vec::with_capacity(n);
    let mut summaries = Vec::with_capacity(n);
    let mut unread = Vec::with_capacity(n);
    let mut favorited = Vec::with_capacity(n);
    let mut trashed = Vec::with_capacity(n);
    let mut saved = Vec::with_capacity(n);
    let mut feed_details = Vec::with_capacity(n);
    let mut imported_ats = Vec::with_capacity(n);
    let mut commented = Vec::with_capacity(n);
    let mut title_texts = Vec::with_capacity(n);
    let mut summary_texts = Vec::with_capacity(n);

    let mut tags_builder = ListBuilder::new(StringBuilder::new());
    let mut topics_builder = ListBuilder::new(StringBuilder::new());
    let mut entities_builder = ListBuilder::new(StringBuilder::new());
    let mut feeds_builder = ListBuilder::new(StringBuilder::new());

    let mut vec_values: Vec<f32> = Vec::with_capacity(n * dim);
    let mut vec_validity: Vec<bool> = Vec::with_capacity(n);

    for entry in entries {
        saved.push(crate::saved::row_is_saved(
            entry.kind,
            &entry.color,
            entry.has_comment,
            &entry.tags,
            &entry.entities,
        ));
        commented.push(entry.has_comment);
        title_texts.push(title_text(entry.kind, &entry.title));
        summary_texts.push(summary_text(entry.kind, &entry.summary));
        feed_details.push(
            entry
                .feed_details
                .map(|details| serde_json::to_string(&details))
                .transpose()
                .map_err(|error| EmbeddingsError::Parse(error.to_string()))?,
        );
        imported_ats.push(entry.imported_at);
        ids.push(entry.id);
        kinds.push(entry.kind.as_str().to_string());
        sources.push(entry.source);
        titles.push(entry.title);
        created_ats.push(entry.created_at);
        published_ats.push(entry.published_at);
        updated_ats.push(entry.updated_at);
        checksums.push(entry.checksum);
        references.push(entry.reference);
        colors.push(entry.color);
        summaries.push(entry.summary);
        unread.push(entry.is_unread);
        favorited.push(entry.is_favorite);
        trashed.push(entry.is_trashed);

        for tag in &entry.tags {
            tags_builder.values().append_value(tag);
        }
        tags_builder.append(true);

        for topic in &entry.topics {
            topics_builder.values().append_value(topic);
        }
        topics_builder.append(true);

        for entity in &entry.entities {
            entities_builder.values().append_value(entity);
        }
        entities_builder.append(true);

        for feed in &entry.feeds {
            feeds_builder.values().append_value(feed);
        }
        feeds_builder.append(true);

        match entry.vector {
            Some(v) => {
                vec_values.extend_from_slice(&v);
                vec_validity.push(true);
            }
            None => {
                vec_values.extend(std::iter::repeat(0.0f32).take(dim));
                vec_validity.push(false);
            }
        }
    }

    let vector_field = Arc::new(Field::new("item", DataType::Float32, true));
    let vector_array = FixedSizeListArray::try_new(
        vector_field,
        EMBEDDING_DIM,
        Arc::new(Float32Array::from(vec_values)),
        Some(NullBuffer::from(vec_validity)),
    )?;

    Ok(RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(StringArray::from(ids)),
            Arc::new(StringArray::from(kinds)),
            Arc::new(StringArray::from(sources)),
            Arc::new(StringArray::from(titles)),
            Arc::new(StringArray::from(created_ats)),
            Arc::new(StringArray::from(published_ats)),
            Arc::new(StringArray::from(updated_ats)),
            Arc::new(StringArray::from(checksums)),
            Arc::new(StringArray::from(references)),
            Arc::new(StringArray::from(colors)),
            Arc::new(StringArray::from(summaries)),
            Arc::new(tags_builder.finish()),
            Arc::new(topics_builder.finish()),
            Arc::new(entities_builder.finish()),
            Arc::new(BooleanArray::from(unread)),
            Arc::new(BooleanArray::from(favorited)),
            Arc::new(vector_array),
            Arc::new(BooleanArray::from(trashed)),
            Arc::new(BooleanArray::from(saved)),
            Arc::new(feeds_builder.finish()),
            Arc::new(StringArray::from(feed_details)),
            Arc::new(StringArray::from(imported_ats)),
            Arc::new(BooleanArray::from(commented)),
            Arc::new(StringArray::from(title_texts)),
            Arc::new(StringArray::from(summary_texts)),
        ],
    )?)
}

pub(super) async fn create_empty_documents_table(
    connection: &lancedb::Connection,
    schema: &Arc<Schema>,
) -> Result<(), EmbeddingsError> {
    let empty_batch = entries_to_batch(Vec::new(), schema)?;
    let reader: Box<dyn RecordBatchReader + Send> = Box::new(RecordBatchIterator::new(
        vec![Ok(empty_batch)],
        schema.clone(),
    ));
    connection
        .create_table("documents", reader)
        .execute()
        .await?;
    Ok(())
}

/// Holds typed column references extracted from a `RecordBatch` for building
/// `Entry` values.  Created once per batch to avoid repeated downcasts.
pub(super) struct BatchSummaryColumns<'a> {
    pub(super) ids: &'a StringArray,
    pub(super) sources: &'a StringArray,
    pub(super) titles: &'a StringArray,
    pub(super) created_ats: &'a StringArray,
    published_ats: Option<&'a StringArray>,
    updated_ats: Option<&'a StringArray>,
    references: Option<&'a StringArray>,
    colors: Option<&'a StringArray>,
    summaries: Option<&'a StringArray>,
    unread: &'a BooleanArray,
    favorited: Option<&'a BooleanArray>,
    kinds: Option<&'a StringArray>,
    tags: Option<&'a ListArray>,
    items: Option<&'a ListArray>,
    commented: Option<&'a BooleanArray>,
}

impl<'a> BatchSummaryColumns<'a> {
    pub(super) fn from_batch(batch: &'a RecordBatch) -> Option<Self> {
        let list = |name| {
            batch
                .column_by_name(name)
                .and_then(|c| c.as_any().downcast_ref::<ListArray>())
        };
        Some(Self {
            tags: list("tags"),
            items: list("items"),
            commented: batch
                .column_by_name("has_comment")
                .and_then(|c| c.as_any().downcast_ref::<BooleanArray>()),
            ids: batch
                .column_by_name("id")?
                .as_any()
                .downcast_ref::<StringArray>()?,
            sources: batch
                .column_by_name("source")?
                .as_any()
                .downcast_ref::<StringArray>()?,
            titles: batch
                .column_by_name("title")?
                .as_any()
                .downcast_ref::<StringArray>()?,
            created_ats: batch
                .column_by_name("created_at")?
                .as_any()
                .downcast_ref::<StringArray>()?,
            published_ats: batch
                .column_by_name("published_at")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>()),
            updated_ats: batch
                .column_by_name("updated_at")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>()),
            references: batch
                .column_by_name("reference")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>()),
            colors: batch
                .column_by_name("color")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>()),
            summaries: batch
                .column_by_name("summary")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>()),
            favorited: batch
                .column_by_name(FAVORITE_COLUMN)
                .and_then(|c| c.as_any().downcast_ref::<BooleanArray>()),
            unread: batch
                .column_by_name("is_unread")?
                .as_any()
                .downcast_ref::<BooleanArray>()?,
            kinds: batch
                .column_by_name("kind")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>()),
        })
    }

    /// The row's domain kind. Defaults to `Entry` if the column is absent (it is
    /// part of `SUMMARY_COLUMNS` and the full row, so this should not occur).
    pub(super) fn kind_at(&self, i: usize) -> Kind {
        self.kinds
            .and_then(|a| a.value(i).parse().ok())
            .unwrap_or(Kind::Entry)
    }

    pub(super) fn summary_at(&self, i: usize) -> Entry {
        fn opt_str(col: Option<&StringArray>, i: usize) -> Option<String> {
            col.and_then(|a| {
                let v = a.value(i);
                if v.is_empty() {
                    None
                } else {
                    Some(v.to_string())
                }
            })
        }
        let is_unread = self.unread.value(i);
        // An annotation row copies its article's publisher times, but an annotation
        // is dated by its own creation.
        let publisher_dated = self.kind_at(i) != Kind::Annotation;
        Entry {
            resource_reference: Default::default(),
            imported_at: Default::default(),
            tag_ids: self
                .tags
                .filter(|tags| tags.is_valid(i))
                .map_or(TagValues::Unknown, |tags| {
                    let values = tags.value(i);
                    let values = values
                        .as_any()
                        .downcast_ref::<StringArray>()
                        .expect("tag IDs are strings");
                    TagValues::Known(values.iter().flatten().map(str::to_owned).collect())
                }),
            is_trashed: false,
            has_comment: Knowable::from_source(
                self.commented
                    .filter(|values| values.is_valid(i))
                    .map(|values| values.value(i)),
            ),
            has_annotations: Knowable::from_source(
                self.items
                    .filter(|items| items.is_valid(i))
                    .map(|items| items.value_length(i) > 0),
            ),
            tags: TagValues::Unknown,
            id: self.ids.value(i).to_string(),
            url: self.sources.value(i).to_string(),
            title: self.titles.value(i).to_string(),
            created_at: self.created_ats.value(i).to_string(),
            published_at: opt_str(self.published_ats, i).filter(|_| publisher_dated),
            updated_at: opt_str(self.updated_ats, i).filter(|_| publisher_dated),
            summary: opt_str(self.summaries, i),
            is_unread,
            is_favorite: self.favorited.is_some_and(|values| values.value(i)),
            color: opt_str(self.colors, i),
        }
    }

    pub(super) fn reference_at(&self, i: usize) -> String {
        self.references
            .map_or(String::new(), |a| a.value(i).to_string())
    }

    pub(super) fn color_at(&self, i: usize) -> String {
        self.colors
            .map_or(String::new(), |a| a.value(i).to_string())
    }
}

/// Builds `Entry` values from query result batches (used by the list-read API).
pub(super) fn entries_from_batches(batches: &[RecordBatch]) -> Vec<Entry> {
    let mut out = Vec::new();
    for batch in batches {
        if let Some(cols) = BatchSummaryColumns::from_batch(batch) {
            for i in 0..batch.num_rows() {
                out.push(cols.summary_at(i));
            }
        }
    }
    out
}

pub(super) fn list_entities_from_batches(batches: &[RecordBatch]) -> Vec<crate::types::ListEntity> {
    use crate::types::ListEntity;
    let mut entities = Vec::new();
    for batch in batches {
        if let Some(cols) = BatchSummaryColumns::from_batch(batch) {
            for i in 0..batch.num_rows() {
                let kind = cols.kind_at(i);
                let reference = (kind == Kind::Annotation).then(|| cols.reference_at(i));
                let entry = cols.summary_at(i);
                entities.push(ListEntity {
                    is_saved: crate::saved::embedded_is_saved(
                        kind,
                        &entry,
                        reference.as_deref().unwrap_or_default(),
                    ),
                    reference,
                    ..entry.into()
                });
            }
        }
    }
    entities
}
