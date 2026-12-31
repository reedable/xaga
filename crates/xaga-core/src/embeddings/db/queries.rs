use super::filter::{self, Filter};
use super::rows;
use super::*;
use crate::domain::Knowable;
use crate::persistence::feeds::FeedCount;
use crate::query::topics::TopicCounts;

/// A row's metadata, as recovery compares it with the library files: checksum, reference,
/// whether it has a vector, kind, items, unread state, color and Tag IDs. `reference` is
/// the parent article of an annotation row and empty for other rows. `items` lists the
/// annotations recorded for an Entry row.
pub(crate) type EntryMeta = (
    String,
    String,
    bool,
    String,
    Vec<String>,
    bool,
    String,
    Vec<String>,
);

/// The columns [`EntryMeta`] is built from.
const META_COLUMNS: [&str; 8] = [
    "id",
    "checksum",
    "reference",
    "kind",
    "items",
    "is_unread",
    "color",
    "tags",
];

/// Tag IDs reach LanceDB only as canonical version 4 UUIDs.
fn validate_tag_ids(ids: &[String]) -> Result<(), EmbeddingsError> {
    for id in ids {
        let parsed = uuid::Uuid::parse_str(id)
            .map_err(|_| EmbeddingsError::Parse("invalid tag ID".into()))?;
        if parsed.get_version_num() != 4 || parsed.to_string() != *id {
            return Err(EmbeddingsError::Parse("invalid tag ID".into()));
        }
    }
    Ok(())
}

/// The strings of a list cell, or `None` when the cell is null.
fn list_at(array: &ListArray, row: usize) -> Option<Vec<String>> {
    if array.is_null(row) {
        return None;
    }
    let values = array.value(row);
    let values = values.as_any().downcast_ref::<StringArray>()?;
    Some(values.iter().flatten().map(str::to_owned).collect())
}

/// The column `name` of a query result.
fn column<'a, T: Array + 'static>(
    batch: &'a RecordBatch,
    name: &str,
) -> Result<&'a T, EmbeddingsError> {
    batch
        .column_by_name(name)
        .and_then(|column| column.as_any().downcast_ref())
        .ok_or_else(|| EmbeddingsError::Parse(format!("unexpected {name} column")))
}

/// The strings of a list cell without copying them, or `None` when the cell is null.
fn borrowed_list_at(array: &ListArray, row: usize) -> Result<Option<Vec<&str>>, EmbeddingsError> {
    if array.is_null(row) {
        return Ok(None);
    }
    let values: &StringArray = array
        .values()
        .as_any()
        .downcast_ref()
        .ok_or_else(|| EmbeddingsError::Parse("unexpected list column".into()))?;
    let start = array.value_offsets()[row] as usize;
    let cell = start..start + array.value_length(row) as usize;
    Ok(Some(
        cell.filter(|index| values.is_valid(*index))
            .map(|index| values.value(index))
            .collect(),
    ))
}

/// The columns that [`item_at`] reads. A table opened read-only can predate `feeds`.
const ITEM_COLUMNS: [&str; 7] = [
    "id",
    "kind",
    "source",
    "color",
    "is_unread",
    "tags",
    "topics",
];

fn item_at(batch: &RecordBatch, row: usize) -> Result<ItemRow<'_>, EmbeddingsError> {
    let string = |name| Ok::<_, EmbeddingsError>(column::<StringArray>(batch, name)?.value(row));
    let feeds = batch
        .column_by_name("feeds")
        .and_then(|feeds| feeds.as_any().downcast_ref());
    Ok(ItemRow {
        kind: string("kind")?.parse().unwrap_or(Kind::Entry),
        id: string("id")?,
        url: string("source")?,
        hostname: Default::default(),
        color: string("color")?,
        is_unread: column::<BooleanArray>(batch, "is_unread")?.value(row),
        tag_ids: borrowed_list_at(column(batch, "tags")?, row)?.unwrap_or_default(),
        feed_ids: match feeds {
            Some(feeds) => borrowed_list_at(feeds, row)?,
            None => None,
        },
        topic_ids: borrowed_list_at(column(batch, "topics")?, row)?.unwrap_or_default(),
    })
}

/// The `is_saved` value of each row, from the columns it derives from.
fn derived_saved(batch: &RecordBatch) -> Result<BooleanArray, EmbeddingsError> {
    let kinds: &StringArray = column(batch, "kind")?;
    let colors: &StringArray = column(batch, "color")?;
    let tags: &ListArray = column(batch, "tags")?;
    let items: &ListArray = column(batch, "items")?;
    let saved = (0..batch.num_rows()).map(|row| {
        crate::saved::row_is_saved(
            kinds.value(row).parse().unwrap_or(Kind::Entry),
            colors.value(row),
            // A table without `is_saved` is older than the record of comments.
            false,
            &list_at(tags, row).unwrap_or_default(),
            &list_at(items, row).unwrap_or_default(),
        )
    });
    Ok(BooleanArray::from(saved.collect::<Vec<_>>()))
}

fn embedding_entry_at(batch: &RecordBatch, i: usize) -> EmbeddingEntry {
    let get_str = |name: &str| -> String {
        batch
            .column_by_name(name)
            .and_then(|c| c.as_any().downcast_ref::<StringArray>())
            .map(|a| a.value(i).to_string())
            .unwrap_or_default()
    };
    let read_list = |name: &str| -> Vec<String> {
        batch
            .column_by_name(name)
            .and_then(|c| c.as_any().downcast_ref::<ListArray>())
            .map(|arr| {
                let entity = arr.value(i);
                entity
                    .as_any()
                    .downcast_ref::<StringArray>()
                    .map(|s| (0..s.len()).map(|j| s.value(j).to_string()).collect())
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    };
    let get_bool = |name: &str| -> bool {
        batch
            .column_by_name(name)
            .and_then(|c| c.as_any().downcast_ref::<BooleanArray>())
            .map(|a| !a.is_null(i) && a.value(i))
            .unwrap_or(false)
    };
    // `None` when the vector column is null for this row (not yet embedded).
    let vector = batch
        .column_by_name("vector")
        .and_then(|c| c.as_any().downcast_ref::<FixedSizeListArray>())
        .and_then(|arr| {
            if arr.is_null(i) {
                return None;
            }
            let values = arr.value(i);
            values
                .as_any()
                .downcast_ref::<Float32Array>()
                .map(|f| f.values().to_vec())
        });

    EmbeddingEntry {
        id: get_str("id"),
        kind: get_str("kind").parse().unwrap_or(Kind::Entry),
        source: get_str("source"),
        title: get_str("title"),
        created_at: get_str("created_at"),
        published_at: get_str("published_at"),
        updated_at: get_str("updated_at"),
        checksum: get_str("checksum"),
        reference: get_str("reference"),
        color: get_str("color"),
        summary: get_str("summary"),
        tags: read_list("tags"),
        topics: read_list("topics"),
        entities: read_list("items"),
        feeds: read_list("feeds"),
        // Details that cannot be read count as missing, so the `.atom` file is used.
        feed_details: serde_json::from_str(&get_str("feed_details")).ok(),
        imported_at: get_str("imported_at"),
        is_unread: get_bool("is_unread"),
        is_favorite: get_bool(FAVORITE_COLUMN),
        is_trashed: get_bool("is_trashed"),
        has_comment: get_bool("has_comment"),
        vector,
    }
}

impl EmbeddingsDb {
    /// `filter` restricted to rows not in Trash. With `trash_parent`, the
    /// annotations of that trashed article stay visible.
    pub(super) fn visible(&self, filter: Filter, trash_parent: Option<&str>) -> Filter {
        if self.schema.field_with_name("is_trashed").is_err() {
            return filter;
        }
        let live = filter::is_live();
        match trash_parent {
            Some(id) => {
                filter.and(live.or(filter::kind(Kind::Annotation).and(filter::reference(id))))
            }
            None => filter.and(live),
        }
    }

    /// Queued snapshots may carry identities retired since their producer resolved them.
    pub(crate) async fn retain_current_tag_ids(
        &self,
        ids: &mut Vec<String>,
    ) -> Result<Vec<String>, EmbeddingsError> {
        self.tag_resolver
            .retain_ids(ids)
            .await
            .map_err(|e| std::io::Error::other(e).into())
    }

    /// The set of entry ids currently marked unread — read via the `is_unread` Bitmap index
    /// (no full scan), selecting only `id`. Used for sidebar unread counts.
    pub async fn unread_ids(&self) -> Result<HashSet<String>, EmbeddingsError> {
        self.state_ids(filter::is_unread(true)).await
    }

    /// The set of entry ids that are Saved ([`Self::saved_predicate`]), selecting only `id`.
    /// Used for Feed Saved counts.
    pub async fn saved_ids(&self) -> Result<HashSet<String>, EmbeddingsError> {
        self.state_ids(self.saved(Some(Kind::Entry))).await
    }

    /// Saved rows of `kind`, or of every kind. A table opened read-only before it
    /// gained `is_saved` is filtered by the values `is_saved` derives from.
    pub(super) fn saved(&self, kind: Option<Kind>) -> Filter {
        if self.has_saved_column {
            filter::is_saved_column()
        } else {
            filter::saved_derived(kind)
        }
    }

    /// Entry favorite identities, also used to detect favorite-only drift during recovery.
    pub(crate) async fn favorite_ids(
        &self,
        kind: Kind,
    ) -> Result<HashSet<String>, EmbeddingsError> {
        self.ids_matching(filter::kind(kind).and(filter::is_favorite(true)))
            .await
    }

    /// Every Feed row by ID, without its vector or the columns that Feeds do not use.
    pub(crate) async fn feed_rows(
        &self,
    ) -> Result<HashMap<String, EmbeddingEntry>, EmbeddingsError> {
        let mut columns = vec![
            "id",
            "kind",
            "source",
            "title",
            "created_at",
            "updated_at",
            "summary",
        ];
        // A table opened read-only can predate the column.
        let schema = self.table.schema().await?;
        if schema.field_with_name("feed_details").is_ok() {
            columns.push("feed_details");
        }
        let mut batches = self
            .table
            .query()
            .only_if_expr(filter::kind(Kind::Feed).into_expr())
            .select(Select::columns(&columns))
            .execute()
            .await?;
        let mut rows = HashMap::new();
        while let Some(batch) = batches.try_next().await? {
            for i in 0..batch.num_rows() {
                let row = embedding_entry_at(&batch, i);
                rows.insert(row.id.clone(), row);
            }
        }
        Ok(rows)
    }

    /// Favorite article summaries, without reading vectors.
    #[cfg(test)]
    pub(crate) async fn filter_favorite_entries(&self) -> Result<Vec<Entry>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&self.summary_columns()))
            .only_if_expr(
                self.visible(
                    filter::kind(Kind::Entry).and(filter::is_favorite(true)),
                    None,
                )
                .into_expr(),
            )
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;
        Ok(entries_from_batches(&batches))
    }

    /// The set of entry ids currently bookmarked — read via the `color` Bitmap index.
    pub async fn get_bookmarked_ids(&self) -> Result<HashSet<String>, EmbeddingsError> {
        self.state_ids(filter::has_color()).await
    }

    /// Projects entry-row ids matching a state `predicate` into a set, selecting only the `id`
    /// column so the read never touches the vector.
    async fn state_ids(&self, state: Filter) -> Result<HashSet<String>, EmbeddingsError> {
        self.ids_matching(filter::kind(Kind::Entry).and(state))
            .await
    }

    /// The articles recorded as having a comment, in Trash or not.
    pub(crate) async fn commented_ids(&self) -> Result<HashSet<String>, EmbeddingsError> {
        self.scan_ids(filter::has_comment()).await
    }

    pub(crate) async fn trashed_ids(&self) -> Result<HashSet<String>, EmbeddingsError> {
        self.scan_ids(filter::is_trashed()).await
    }

    async fn ids_matching(&self, matching: Filter) -> Result<HashSet<String>, EmbeddingsError> {
        self.scan_ids(self.visible(matching, None)).await
    }

    /// The unread Entry IDs outside Trash that pass `keep`. It reads them in batches and
    /// holds only those it keeps, so its memory does not grow with the unread backlog.
    pub(crate) async fn unread_ids_where(
        &self,
        keep: impl Fn(&str) -> bool,
    ) -> Result<HashSet<String>, EmbeddingsError> {
        let unread = filter::kind(Kind::Entry).and(filter::is_unread(true));
        let mut batches = self
            .table
            .query()
            .only_if_expr(self.visible(unread, None).into_expr())
            .select(Select::columns(&["id"]))
            .execute()
            .await?;
        let mut kept = HashSet::new();
        while let Some(batch) = batches.try_next().await? {
            let ids: &StringArray = column(&batch, "id")?;
            kept.extend(
                ids.iter()
                    .flatten()
                    .filter(|id| keep(id))
                    .map(str::to_owned),
            );
        }
        Ok(kept)
    }

    pub(super) async fn scan_ids(
        &self,
        matching: Filter,
    ) -> Result<HashSet<String>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if_expr(matching.into_expr())
            .select(Select::columns(&["id"]))
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let mut ids = HashSet::new();
        for batch in &batches {
            if let Some(col) = batch
                .column_by_name("id")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>())
            {
                for i in 0..col.len() {
                    ids.insert(col.value(i).to_string());
                }
            }
        }
        Ok(ids)
    }

    /// Columns needed to build an `Entry` — everything except the vector, so these
    /// list reads never touch the large embedding column.
    pub(super) const SUMMARY_COLUMNS: [&'static str; 15] = [
        "id",
        "kind",
        "source",
        "title",
        "created_at",
        "published_at",
        "updated_at",
        "reference",
        "color",
        "summary",
        "is_unread",
        FAVORITE_COLUMN,
        "tags",
        "items",
        "has_comment",
    ];

    /// The [`Self::SUMMARY_COLUMNS`] this table has. One opened read-only can predate
    /// `has_comment`.
    fn summary_columns(&self) -> Vec<&'static str> {
        Self::SUMMARY_COLUMNS
            .into_iter()
            .filter(|name| *name != "has_comment" || self.schema.field_with_name(name).is_ok())
            .collect()
    }

    /// Fetches entry rows for the given ids (e.g. a feed's atom-supplied id set),
    /// served by the scalar `id` index. Order is not guaranteed; callers sort.
    pub async fn list_entries_by_ids(&self, ids: &[String]) -> Result<Vec<Entry>, EmbeddingsError> {
        if ids.is_empty() {
            return Ok(vec![]);
        }

        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&self.summary_columns()))
            .only_if_expr(self.visible(filter::id_in(ids), None).into_expr())
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        Ok(entries_from_batches(&batches))
    }

    /// The import date of each imported Entry, or of those among `ids`. Empty for a table
    /// opened read-only before it gained the column.
    pub(crate) async fn import_dates(
        &self,
        ids: Option<&[String]>,
    ) -> Result<HashMap<String, String>, EmbeddingsError> {
        if !self.has_import_dates().await? {
            return Ok(HashMap::new());
        }
        let mut matching = filter::kind(Kind::Entry).and(filter::is_imported());
        if let Some(ids) = ids {
            matching = matching.and(filter::id_in(ids));
        }
        let mut batches = self
            .table
            .query()
            .only_if_expr(matching.into_expr())
            .select(Select::columns(&["id", "imported_at"]))
            .execute()
            .await?;
        let mut dates = HashMap::new();
        while let Some(batch) = batches.try_next().await? {
            let ids: &StringArray = column(&batch, "id")?;
            let imported: &StringArray = column(&batch, "imported_at")?;
            dates.extend(
                (0..batch.num_rows())
                    .map(|row| (ids.value(row).to_owned(), imported.value(row).to_owned())),
            );
        }
        Ok(dates)
    }

    async fn has_import_dates(&self) -> Result<bool, EmbeddingsError> {
        let schema = self.table.schema().await?;
        Ok(schema.field_with_name("imported_at").is_ok())
    }

    /// The imported Entries outside Trash that pass `entity_filter`, with their import
    /// dates. Order is not guaranteed; callers sort.
    pub(crate) async fn list_imported_entries(
        &self,
        entity_filter: crate::types::EntityFilter,
    ) -> Result<Vec<Entry>, EmbeddingsError> {
        if !self.has_import_dates().await? {
            return Ok(Vec::new());
        }
        let matching = self
            .tag_filter(&[], entity_filter)?
            .and(filter::is_imported());
        let mut columns = self.summary_columns();
        columns.push("imported_at");
        let mut batches = self
            .table
            .query()
            .select(Select::columns(&columns))
            .only_if_expr(self.visible(matching, None).into_expr())
            .execute()
            .await?;
        let mut entries = Vec::new();
        while let Some(batch) = batches.try_next().await? {
            let imported: &StringArray = column(&batch, "imported_at")?;
            let Some(columns) = BatchSummaryColumns::from_batch(&batch) else {
                return Err(EmbeddingsError::Parse("unexpected summary columns".into()));
            };
            entries.extend((0..batch.num_rows()).map(|row| Entry {
                imported_at: Knowable::Known(Some(imported.value(row).to_owned())),
                ..columns.summary_at(row)
            }));
        }
        Ok(entries)
    }

    /// Mixed list membership is evaluated by indexed kind/color predicates in LanceDB.
    pub(crate) async fn filter_entities(
        &self,
        filter: crate::types::EntityFilter,
    ) -> Result<Vec<crate::types::ListEntity>, EmbeddingsError> {
        let matching = self.tag_filter_for(&[], filter, None)?;
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&self.summary_columns()))
            .only_if_expr(self.visible(matching, None).into_expr())
            .execute()
            .await?
            .try_collect()
            .await?;
        Ok(list_entities_from_batches(&batches))
    }

    pub(super) fn tag_filter(
        &self,
        ids: &[String],
        entity_filter: crate::types::EntityFilter,
    ) -> Result<Filter, EmbeddingsError> {
        self.tag_filter_for(ids, entity_filter, Some(Kind::Entry))
    }

    /// Rows of `kind`, or Entries and annotations, that carry every Tag in `ids` and
    /// pass `entity_filter`. Each ID must be a canonical version 4 UUID.
    pub(super) fn tag_filter_for(
        &self,
        ids: &[String],
        entity_filter: crate::types::EntityFilter,
        kind: Option<Kind>,
    ) -> Result<Filter, EmbeddingsError> {
        validate_tag_ids(ids)?;
        let mut matching = match kind {
            Some(kind) => filter::kind(kind),
            None => filter::kind_in(&[Kind::Entry, Kind::Annotation]),
        };
        if !ids.is_empty() {
            matching = matching.and(filter::has_all_tags(ids));
        }
        Ok(match entity_filter {
            crate::types::EntityFilter::Unread => matching
                .and(filter::kind(Kind::Entry))
                .and(filter::is_unread(true)),
            crate::types::EntityFilter::Bookmarked => matching
                .and(filter::kind(Kind::Entry))
                .and(filter::has_color()),
            crate::types::EntityFilter::Saved => matching.and(self.saved(kind)),
            crate::types::EntityFilter::All => matching,
        })
    }

    /// Direct article and annotation assignments matching every selected identity.
    #[cfg(test)]
    pub(crate) async fn list_tag_entities(
        &self,
        ids: &[String],
        filter: crate::types::EntityFilter,
    ) -> Result<Vec<crate::types::ListEntity>, EmbeddingsError> {
        self.list_tag_entity_groups(
            &ids.iter().map(|id| vec![id.clone()]).collect::<Vec<_>>(),
            filter,
        )
        .await
    }

    /// Intersect selections, accepting either identity of an active merge per group.
    pub(crate) async fn list_tag_entity_groups(
        &self,
        groups: &[Vec<String>],
        filter: crate::types::EntityFilter,
    ) -> Result<Vec<crate::types::ListEntity>, EmbeddingsError> {
        let matching = self.tag_group_filter_for(groups, TagMatch::All, filter, None)?;
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&self.summary_columns()))
            .only_if_expr(self.visible(matching, None).into_expr())
            .execute()
            .await?
            .try_collect()
            .await?;
        let mut entries = list_entities_from_batches(&batches);
        crate::query::filter::sort_entities(&mut entries);
        Ok(entries)
    }

    /// The Entries and annotations outside Trash that match `criteria`.
    pub(crate) async fn list_embedded_matching(
        &self,
        criteria: &EntityCriteria,
    ) -> Result<Vec<IndexedRow>, EmbeddingsError> {
        let matching = self.criteria_filter(criteria)?;
        let mut columns = self.summary_columns();
        columns.push("topics");
        if self.table.schema().await?.field_with_name("feeds").is_ok() {
            columns.push("feeds");
        }
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&columns))
            .only_if_expr(self.visible(matching, None).into_expr())
            .execute()
            .await?
            .try_collect()
            .await?;
        let mut items = Vec::new();
        for batch in &batches {
            let Some(columns) = BatchSummaryColumns::from_batch(batch) else {
                return Err(EmbeddingsError::Parse("unexpected summary columns".into()));
            };
            let list = |name: &str| {
                batch
                    .column_by_name(name)
                    .and_then(|column| column.as_any().downcast_ref::<ListArray>())
            };
            let (feeds, topics) = (list("feeds"), list("topics"));
            items.extend((0..batch.num_rows()).map(|row| {
                IndexedRow {
                    row: crate::types::EmbeddedEntry {
                        kind: columns.kind_at(row),
                        reference: columns.reference_at(row),
                        entry: columns.summary_at(row),
                        similarity: 0.0,
                    },
                    feed_ids: feeds.and_then(|feeds| list_at(feeds, row)),
                    topic_ids: topics
                        .and_then(|topics| list_at(topics, row))
                        .unwrap_or_default(),
                }
            }));
        }
        Ok(items)
    }

    /// Counts the Entries and annotations outside Trash in every Topic, in one pass over
    /// the rows that belong to one. Topics without a row are absent.
    pub(crate) async fn count_topics(
        &self,
    ) -> Result<HashMap<String, TopicCounts>, EmbeddingsError> {
        let columns = [&["kind", "topics", "is_unread"], self.saved_columns()].concat();
        let members =
            filter::kind_in(&[Kind::Entry, Kind::Annotation]).and(filter::in_some_topic());
        let mut batches = self
            .table
            .query()
            .select(Select::columns(&columns))
            .only_if_expr(self.visible(members, None).into_expr())
            .execute()
            .await?;
        let mut counts = HashMap::<String, TopicCounts>::new();
        while let Some(batch) = batches.try_next().await? {
            let kinds: &StringArray = column(&batch, "kind")?;
            let topics: &ListArray = column(&batch, "topics")?;
            let unread: &BooleanArray = column(&batch, "is_unread")?;
            let saved = self.saved_flags(&batch)?;
            for row in 0..batch.num_rows() {
                let is_unread = unread.value(row) && kinds.value(row) == Kind::Entry.as_str();
                for id in list_at(topics, row).unwrap_or_default() {
                    let count = counts.entry(id).or_default();
                    count.entry_count += 1;
                    count.unread_count += usize::from(is_unread);
                    count.saved_count += usize::from(saved.value(row));
                }
            }
        }
        Ok(counts)
    }

    /// Counts the unread and Saved Entries outside Trash in every Feed, from the Feed IDs
    /// each row records. Feeds without such an Entry are absent. `None` while any Entry
    /// outside Trash has no recorded Feed IDs, because the counts would then be too low.
    ///
    /// This reads every row and checks its values here. A filter would use the state
    /// indexes, which is slower when they match many rows.
    pub(crate) async fn count_feeds(
        &self,
    ) -> Result<Option<HashMap<String, FeedCount>>, EmbeddingsError> {
        if self.table.schema().await?.field_with_name("feeds").is_err() {
            return Ok(None);
        }
        let columns = [
            &["kind", "is_trashed", "feeds", "is_unread"],
            self.saved_columns(),
        ]
        .concat();
        let mut batches = self
            .table
            .query()
            .select(Select::columns(&columns))
            .execute()
            .await?;
        let mut counts = HashMap::<String, FeedCount>::new();
        while let Some(batch) = batches.try_next().await? {
            let kinds: &StringArray = column(&batch, "kind")?;
            let trashed: &BooleanArray = column(&batch, "is_trashed")?;
            let feeds: &ListArray = column(&batch, "feeds")?;
            let unread: &BooleanArray = column(&batch, "is_unread")?;
            let saved = self.saved_flags(&batch)?;
            for row in 0..batch.num_rows() {
                if trashed.value(row) || kinds.value(row) != Kind::Entry.as_str() {
                    continue;
                }
                if feeds.is_null(row) {
                    return Ok(None);
                }
                let (is_unread, is_saved) = (unread.value(row), saved.value(row));
                if !is_unread && !is_saved {
                    continue;
                }
                let ids = feeds.value(row);
                let ids: &StringArray = ids
                    .as_any()
                    .downcast_ref()
                    .ok_or_else(|| EmbeddingsError::Parse("unexpected feeds column".into()))?;
                for id in ids.iter().flatten() {
                    // Most rows name a Feed already counted, so only a new one is copied.
                    if !counts.contains_key(id) {
                        counts.insert(id.to_owned(), FeedCount::default());
                    }
                    if let Some(count) = counts.get_mut(id) {
                        count.unread += usize::from(is_unread);
                        count.saved += usize::from(is_saved);
                    }
                }
            }
        }
        Ok(Some(counts))
    }

    /// Counts the Entries and annotations outside Trash that each of `contains` accepts, in
    /// one pass. `None` as soon as one of them cannot decide.
    ///
    /// Like [`Self::count_feeds`], it reads every row and checks its values here.
    pub(crate) async fn count_items(
        &self,
        contains: &[impl Fn(&ItemRow) -> Option<bool>],
    ) -> Result<Option<Vec<AllEntitiesCounts>>, EmbeddingsError> {
        let mut columns = [&ITEM_COLUMNS[..], &["is_trashed"], self.saved_columns()].concat();
        if self.table.schema().await?.field_with_name("feeds").is_ok() {
            columns.push("feeds");
        }
        columns.sort_unstable();
        columns.dedup();
        let mut batches = self
            .table
            .query()
            .select(Select::columns(&columns))
            .execute()
            .await?;
        let none = AllEntitiesCounts {
            entry_count: 0,
            unread_count: 0,
            saved_count: 0,
        };
        let mut counts = vec![none; contains.len()];
        while let Some(batch) = batches.try_next().await? {
            let kinds: &StringArray = column(&batch, "kind")?;
            let trashed: &BooleanArray = column(&batch, "is_trashed")?;
            let saved = self.saved_flags(&batch)?;
            for row in 0..batch.num_rows() {
                let is_entry = kinds.value(row) == Kind::Entry.as_str();
                if trashed.value(row)
                    || !(is_entry || kinds.value(row) == Kind::Annotation.as_str())
                {
                    continue;
                }
                let item = item_at(&batch, row)?;
                for (contains, count) in contains.iter().zip(&mut counts) {
                    let Some(contained) = contains(&item) else {
                        return Ok(None);
                    };
                    if contained {
                        count.entry_count += usize::from(is_entry);
                        count.unread_count += usize::from(is_entry && item.is_unread);
                        count.saved_count += usize::from(saved.value(row));
                    }
                }
            }
        }
        Ok(Some(counts))
    }

    /// The Entries and annotations outside Trash that pass `entity_filter` and that
    /// `contains` accepts, in no particular order. `None` as soon as it cannot decide.
    pub(crate) async fn list_items(
        &self,
        entity_filter: crate::types::EntityFilter,
        contains: impl Fn(&ItemRow) -> Option<bool>,
    ) -> Result<Option<Vec<crate::types::ListEntity>>, EmbeddingsError> {
        let mut columns = self.summary_columns();
        columns.push("topics");
        if self.table.schema().await?.field_with_name("feeds").is_ok() {
            columns.push("feeds");
        }
        let matching = self.tag_filter_for(&[], entity_filter, None)?;
        let mut batches = self
            .table
            .query()
            .select(Select::columns(&columns))
            .only_if_expr(self.visible(matching, None).into_expr())
            .execute()
            .await?;
        let mut items = Vec::new();
        while let Some(batch) = batches.try_next().await? {
            for row in 0..batch.num_rows() {
                match contains(&item_at(&batch, row)?) {
                    None => return Ok(None),
                    Some(false) => {}
                    Some(true) => {
                        items.extend(list_entities_from_batches(&[batch.slice(row, 1)]));
                    }
                }
            }
        }
        Ok(Some(items))
    }

    /// The columns [`Self::saved_flags`] reads, besides `kind`. A table opened read-only
    /// before it gained `is_saved` has only the columns it derives from.
    fn saved_columns(&self) -> &'static [&'static str] {
        if self.has_saved_column {
            &["is_saved"]
        } else {
            &["color", "tags", "items"]
        }
    }

    /// Whether each row of a query that selected [`Self::saved_columns`] is Saved.
    fn saved_flags(&self, batch: &RecordBatch) -> Result<BooleanArray, EmbeddingsError> {
        if self.has_saved_column {
            column::<BooleanArray>(batch, "is_saved").cloned()
        } else {
            derived_saved(batch)
        }
    }

    /// Every Entry row's Feed IDs, sorted; `None` where they were never filled.
    pub(crate) async fn feed_memberships(
        &self,
    ) -> Result<HashMap<String, Option<Vec<String>>>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if_expr(filter::kind(Kind::Entry).into_expr())
            .select(Select::columns(&["id", "feeds"]))
            .execute()
            .await?
            .try_collect()
            .await?;
        let mut memberships = HashMap::new();
        for batch in &batches {
            let ids = batch
                .column_by_name("id")
                .and_then(|column| column.as_any().downcast_ref::<StringArray>());
            let feeds = batch
                .column_by_name("feeds")
                .and_then(|column| column.as_any().downcast_ref::<ListArray>());
            let Some(ids) = ids else { continue };
            for row in 0..batch.num_rows() {
                let mut feeds = feeds.and_then(|feeds| list_at(feeds, row));
                if let Some(feeds) = &mut feeds {
                    feeds.sort();
                }
                memberships.insert(ids.value(row).to_owned(), feeds);
            }
        }
        Ok(memberships)
    }

    /// Bounded ordered candidate IDs for resumable rename; assignments keep their IDs.
    pub(crate) async fn tag_entry_id_batch(
        &self,
        tag_id: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<String>, EmbeddingsError> {
        self.tag_entry_id_batch_any(&[tag_id.into()], after, limit)
            .await
    }

    pub(crate) async fn tag_entry_id_batch_any(
        &self,
        tag_ids: &[String],
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<String>, EmbeddingsError> {
        self.reload().await?;
        if tag_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut parents = Vec::new();
        // Candidate rows and retained parent IDs are both bounded.
        for (kind, order) in [
            (Kind::Entry, filter::OrderColumn::Id),
            (Kind::Annotation, filter::OrderColumn::Reference),
        ] {
            let column = order.name();
            let alternatives = tag_ids
                .iter()
                .map(|id| {
                    self.tag_filter_for(
                        std::slice::from_ref(id),
                        crate::types::EntityFilter::All,
                        Some(kind),
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut matching = filter::any(alternatives);
            if let Some(after) = after {
                matching = matching.and(filter::after(order, after));
            }
            let batches: Vec<RecordBatch> = self
                .table
                .query()
                .select(Select::columns(&[column]))
                .only_if_expr(matching.into_expr())
                .order_by(Some(vec![lancedb::query::ColumnOrdering {
                    column_name: column.into(),
                    ascending: true,
                    nulls_first: false,
                }]))
                .limit(limit)
                .execute()
                .await?
                .try_collect()
                .await?;
            for batch in batches {
                let values = batch
                    .column_by_name(column)
                    .unwrap()
                    .as_any()
                    .downcast_ref::<StringArray>()
                    .unwrap();
                for index in 0..batch.num_rows() {
                    parents.push(values.value(index).to_owned());
                }
            }
        }
        parents.sort();
        parents.dedup();
        parents.truncate(limit);
        Ok(parents)
    }

    pub(crate) async fn count_tag_assignments(&self, id: &str) -> Result<u64, EmbeddingsError> {
        let matching = self.tag_filter_for(&[id.into()], crate::types::EntityFilter::All, None)?;
        Ok(rows::count(&self.table, Some(self.visible(matching, None))).await? as u64)
    }

    fn tag_group_filter(
        &self,
        groups: &[Vec<String>],
        entity_filter: crate::types::EntityFilter,
    ) -> Result<Filter, EmbeddingsError> {
        self.tag_group_filter_for(groups, TagMatch::All, entity_filter, Some(Kind::Entry))
    }

    /// Rows that carry an ID of every group, or of at least one group, by `tag_match`.
    /// A group holds the IDs that one selected Tag answers to.
    pub(super) fn tag_group_filter_for(
        &self,
        groups: &[Vec<String>],
        tag_match: TagMatch,
        entity_filter: crate::types::EntityFilter,
        kind: Option<Kind>,
    ) -> Result<Filter, EmbeddingsError> {
        let matching = self.tag_filter_for(&[], entity_filter, kind)?;
        if groups.is_empty() {
            return Ok(matching);
        }
        for group in groups {
            if group.is_empty() {
                return Err(EmbeddingsError::Parse("empty tag identity group".into()));
            }
            validate_tag_ids(group)?;
        }
        Ok(match tag_match {
            TagMatch::All => matching.and(filter::all(
                groups.iter().map(|group| filter::has_any_tag(group)),
            )),
            TagMatch::Any => {
                let ids: Vec<String> = groups.iter().flatten().cloned().collect();
                matching.and(filter::has_any_tag(&ids))
            }
        })
    }

    pub(super) fn criteria_filter(
        &self,
        criteria: &EntityCriteria,
    ) -> Result<Filter, EmbeddingsError> {
        let mut matching = self.tag_group_filter_for(
            &criteria.tag_groups,
            criteria.tag_match,
            crate::types::EntityFilter::All,
            None,
        )?;
        if let Some(is_unread) = criteria.is_unread {
            matching = matching.and(filter::is_unread(is_unread));
        }
        if !criteria.colors.is_empty() {
            matching = matching.and(filter::color_in(&criteria.colors));
        }
        if !criteria.topic_ids.is_empty() {
            matching = matching.and(match criteria.topic_match {
                TagMatch::All => {
                    filter::all(criteria.topic_ids.iter().map(|id| filter::in_topic(id)))
                }
                TagMatch::Any => filter::in_any_topic(&criteria.topic_ids),
            });
        }
        if !criteria.text.is_empty() {
            matching = matching.and(filter::contains_text(
                &criteria.text,
                self.schema.field_with_name("title_text").is_ok(),
            ));
        }
        if let Some(within) = &criteria.within {
            matching = matching.and(self.criteria_filter(within)?);
        }
        Ok(matching)
    }

    /// The unread Entries and the Saved Entries and annotations that match `criteria`.
    pub(crate) async fn count_matching(
        &self,
        criteria: &EntityCriteria,
    ) -> Result<(usize, usize, usize), EmbeddingsError> {
        let matching = self.criteria_filter(criteria)?;
        let entries = matching.clone().and(filter::kind(Kind::Entry));
        let unread = entries.clone().and(filter::is_unread(true));
        let saved = matching.and(self.saved(None));
        Ok(tokio::try_join!(
            rows::count(&self.table, Some(self.visible(entries, None))),
            rows::count(&self.table, Some(self.visible(unread, None))),
            rows::count(&self.table, Some(self.visible(saved, None))),
        )?)
    }

    /// The Entries and annotations that match `criteria`, in no particular order.
    pub(crate) async fn list_matching(
        &self,
        criteria: &EntityCriteria,
    ) -> Result<Vec<crate::types::ListEntity>, EmbeddingsError> {
        let matching = self.criteria_filter(criteria)?;
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&self.summary_columns()))
            .only_if_expr(self.visible(matching, None).into_expr())
            .execute()
            .await?
            .try_collect()
            .await?;
        Ok(list_entities_from_batches(&batches))
    }

    pub(crate) async fn count_tag_group_unread(
        &self,
        groups: &[Vec<String>],
    ) -> Result<usize, EmbeddingsError> {
        let matching = self.tag_group_filter(groups, crate::types::EntityFilter::Unread)?;
        Ok(rows::count(&self.table, Some(self.visible(matching, None))).await?)
    }

    /// Counts every Tag in one scan of the tagged rows, so the cost does not grow with
    /// the number of Tags. `merged` maps each ID of a Tag being merged to the surviving
    /// ID; a row that carries both counts once. Tags without a row are absent.
    pub(crate) async fn count_tags(
        &self,
        merged: &HashMap<String, String>,
    ) -> Result<Vec<TagCounts>, EmbeddingsError> {
        // A tagged row is Saved, so the Saved filter keeps all of them.
        let matching = self
            .tag_filter_for(&[], crate::types::EntityFilter::Saved, None)?
            .and(filter::has_tags());
        let mut batches = self
            .table
            .query()
            .select(Select::columns(&["kind", "is_unread", "tags"]))
            .only_if_expr(self.visible(matching, None).into_expr())
            .execute()
            .await?;
        let mut counts: HashMap<String, TagCounts> = HashMap::new();
        while let Some(batch) = batches.try_next().await? {
            let kinds = batch
                .column_by_name("kind")
                .and_then(|column| column.as_any().downcast_ref::<StringArray>());
            let unread = batch
                .column_by_name("is_unread")
                .and_then(|column| column.as_any().downcast_ref::<BooleanArray>());
            let tags = batch
                .column_by_name("tags")
                .and_then(|column| column.as_any().downcast_ref::<ListArray>());
            let (Some(kinds), Some(unread), Some(tags)) = (kinds, unread, tags) else {
                return Err(EmbeddingsError::Parse("unexpected tag columns".into()));
            };
            for row in 0..batch.num_rows() {
                let values = tags.value(row);
                let Some(values) = values.as_any().downcast_ref::<StringArray>() else {
                    return Err(EmbeddingsError::Parse("unexpected tag values".into()));
                };
                let ids: HashSet<&str> = values
                    .iter()
                    .flatten()
                    .map(|id| merged.get(id).map_or(id, String::as_str))
                    .collect();
                let is_entry = kinds.value(row) == Kind::Entry.as_str();
                let is_unread = unread.value(row) && is_entry;
                for id in ids {
                    if !counts.contains_key(id) {
                        counts.insert(
                            id.to_owned(),
                            TagCounts {
                                id: id.to_owned(),
                                entry_count: 0,
                                unread_count: 0,
                                saved_count: 0,
                            },
                        );
                    }
                    let count = counts.get_mut(id).expect("inserted above");
                    count.entry_count += usize::from(is_entry);
                    count.unread_count += usize::from(is_unread);
                    count.saved_count += 1;
                }
            }
        }
        Ok(counts.into_values().collect())
    }

    /// Count the intersection once, independently of list/text filters.
    #[cfg(test)]
    pub(crate) async fn count_tag_unread(&self, ids: &[String]) -> Result<usize, EmbeddingsError> {
        self.count_tag_group_unread(&ids.iter().map(|id| vec![id.clone()]).collect::<Vec<_>>())
            .await
    }

    /// All entry rows (`kind = 'entry'`).
    pub async fn list_entries(&self) -> Result<Vec<Entry>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&self.summary_columns()))
            .only_if_expr(self.visible(filter::kind(Kind::Entry), None).into_expr())
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        Ok(entries_from_batches(&batches))
    }

    /// Entry rows that are bookmarked.
    pub async fn filter_bookmarked(&self) -> Result<Vec<Entry>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&self.summary_columns()))
            .only_if_expr(
                self.visible(filter::kind(Kind::Entry).and(filter::has_color()), None)
                    .into_expr(),
            )
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        Ok(entries_from_batches(&batches))
    }

    /// Rows of any kind that still wait for a vector.
    pub(crate) async fn count_pending_vectors(&self) -> Result<usize, EmbeddingsError> {
        let status = self.get_embedding_status().await?;
        Ok(status.iter().map(|kind| kind.total - kind.embedded).sum())
    }

    /// Articles and Feeds that still wait for a vector, as rebuild progress counts them.
    pub(crate) async fn count_pending_records(&self) -> Result<usize, EmbeddingsError> {
        let filter = filter::kind_in(&[Kind::Entry, Kind::Feed]).and(filter::lacks_vector());
        Ok(rows::count(&self.table, Some(filter)).await?)
    }

    /// Read-only per-kind summary: total rows and how many are embedded (non-null
    /// vector). Counts are pushed down to LanceDB (no row materialization). Kinds
    /// with zero rows are omitted.
    pub async fn get_embedding_status(&self) -> Result<Vec<KindStatus>, EmbeddingsError> {
        let mut out = Vec::new();

        for kind in [Kind::Entry, Kind::Annotation, Kind::Topic, Kind::Feed] {
            let total = rows::count(&self.table, Some(filter::kind(kind)))
                .await
                .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

            if total == 0 {
                continue;
            }

            let embedded = rows::count(
                &self.table,
                Some(filter::kind(kind).and(filter::has_vector())),
            )
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

            out.push(KindStatus {
                kind: kind.as_str().to_string(),
                total,
                embedded,
            });
        }

        Ok(out)
    }

    /// Returns the total number of embedded documents.
    pub async fn count(&self) -> Result<usize, EmbeddingsError> {
        let n = self
            .table
            .count_rows(None)
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        Ok(n)
    }

    /// Counts the articles in All Items (annotations and Trash excluded) and the unread
    /// and Saved rows shown by All Entities, without materializing rows or vectors.
    pub async fn all_entities_counts(&self) -> Result<AllEntitiesCounts, EmbeddingsError> {
        let saved = self.tag_filter_for(&[], crate::types::EntityFilter::Saved, None)?;
        let (entry_count, unread_count, saved_count) = tokio::try_join!(
            rows::count(
                &self.table,
                Some(self.visible(filter::kind(Kind::Entry), None)),
            ),
            rows::count(
                &self.table,
                Some(self.visible(filter::is_unread(true), None))
            ),
            rows::count(&self.table, Some(self.visible(saved, None))),
        )
        .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        Ok(AllEntitiesCounts {
            entry_count,
            unread_count,
            saved_count,
        })
    }

    /// Returns every row's [`EntryMeta`] by ID, for recovery to compare with the library files.
    /// Reads no vector values into the result: one query reads the metadata and another finds
    /// the rows without a vector. Both read one table version, so a write between them cannot
    /// make a row without a vector look embedded.
    pub(crate) async fn list_entries_meta(
        &self,
    ) -> Result<HashMap<String, EntryMeta>, EmbeddingsError> {
        let snapshot = rows::snapshot(&self.table).await?;
        let batches = Self::meta_batches(&snapshot).await?;
        let pending = Self::pending_ids(&snapshot).await?;
        Ok(Self::entries_meta(&batches, &pending))
    }

    /// The IDs of the rows whose embedding has not been computed.
    pub(super) async fn pending_ids(
        snapshot: &lance::Dataset,
    ) -> Result<HashSet<String>, EmbeddingsError> {
        let batches = rows::scan(snapshot, &["id"], Some(filter::lacks_vector())).await?;
        Ok(batches
            .iter()
            .filter_map(|batch| batch.column_by_name("id"))
            .filter_map(|column| column.as_any().downcast_ref::<StringArray>())
            .flat_map(|ids| ids.iter().flatten().map(str::to_owned))
            .collect())
    }

    /// Up to `limit` rows without a vector, in table order, after skipping `skip` of them.
    /// Stops reading at the last one, so it is fast while the rows at the front lack vectors.
    pub(crate) async fn pending_rows(
        &self,
        limit: usize,
        skip: usize,
    ) -> Result<Vec<PendingRow>, EmbeddingsError> {
        let snapshot = rows::snapshot(&self.table).await?;
        let columns = ["id", "kind", "reference"];
        let batches =
            rows::scan_page(&snapshot, &columns, filter::lacks_vector(), limit, skip).await?;
        let mut pending = Vec::new();
        for batch in &batches {
            let [ids, kinds, references] = columns.map(|name| column::<StringArray>(batch, name));
            let (ids, kinds, references) = (ids?, kinds?, references?);
            for row in 0..batch.num_rows() {
                pending.push(PendingRow {
                    id: ids.value(row).to_owned(),
                    kind: kinds.value(row).parse().unwrap_or(Kind::Entry),
                    reference: references.value(row).to_owned(),
                });
            }
        }
        Ok(pending)
    }

    pub(super) async fn meta_batches(
        snapshot: &lance::Dataset,
    ) -> Result<Vec<RecordBatch>, EmbeddingsError> {
        // A table created before a column existed reads it as empty.
        let columns: Vec<&str> = META_COLUMNS
            .into_iter()
            .filter(|name| snapshot.schema().field(name).is_some())
            .collect();
        Ok(rows::scan(snapshot, &columns, None).await?)
    }

    pub(super) fn entries_meta(
        batches: &[RecordBatch],
        pending: &HashSet<String>,
    ) -> HashMap<String, EntryMeta> {
        let mut map = HashMap::new();

        for batch in batches {
            let ids = batch
                .column_by_name("id")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());

            let checksums = batch
                .column_by_name("checksum")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());

            let references = batch
                .column_by_name("reference")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());

            let kinds = batch
                .column_by_name("kind")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());

            let colors = batch
                .column_by_name("color")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());
            let unread = batch
                .column_by_name("is_unread")
                .and_then(|c| c.as_any().downcast_ref::<BooleanArray>());
            let tags = batch
                .column_by_name("tags")
                .and_then(|c| c.as_any().downcast_ref::<ListArray>());
            let entities = batch
                .column_by_name("items")
                .and_then(|c| c.as_any().downcast_ref::<ListArray>());

            if let (Some(ids), Some(checksums)) = (ids, checksums) {
                for i in 0..batch.num_rows() {
                    let reference = references.map_or(String::new(), |a| a.value(i).to_string());
                    let has_vector = !pending.contains(ids.value(i));
                    let kind = kinds.map_or(String::new(), |a| a.value(i).to_string());
                    let entity_ids = entities
                        .filter(|a| !a.is_null(i))
                        .map(|a| {
                            let row = a.value(i);
                            row.as_any()
                                .downcast_ref::<StringArray>()
                                .map(|s| (0..s.len()).map(|j| s.value(j).to_string()).collect())
                                .unwrap_or_default()
                        })
                        .unwrap_or_default();

                    map.insert(
                        ids.value(i).to_string(),
                        (
                            checksums.value(i).to_string(),
                            reference,
                            has_vector,
                            kind,
                            entity_ids,
                            unread.is_some_and(|a| a.value(i)),
                            colors.map_or(String::new(), |a| a.value(i).to_owned()),
                            tags.filter(|a| !a.is_null(i))
                                .map(|a| {
                                    let values = a.value(i);
                                    values
                                        .as_any()
                                        .downcast_ref::<StringArray>()
                                        .map(|s| {
                                            (0..s.len()).map(|j| s.value(j).to_owned()).collect()
                                        })
                                        .unwrap_or_default()
                                })
                                .unwrap_or_default(),
                        ),
                    );
                }
            }
        }

        map
    }

    /// Returns a map of `id → checksum` for all annotation rows belonging to `article_id`.
    /// Returns `(checksum, color, tags)` per annotation id for the given article.
    pub(crate) async fn filter_annotation_meta_by_article(
        &self,
        article_id: &str,
    ) -> Result<HashMap<String, (String, String, Vec<String>)>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&["id", "checksum", "color", "tags"]))
            .only_if_expr(filter::reference(article_id).into_expr())
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let mut map = HashMap::new();

        for batch in &batches {
            let ids = batch
                .column_by_name("id")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());

            let checksums = batch
                .column_by_name("checksum")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());

            let colors = batch
                .column_by_name("color")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());

            if let (Some(ids), Some(checksums), Some(colors)) = (ids, checksums, colors) {
                for i in 0..batch.num_rows() {
                    map.insert(
                        ids.value(i).to_string(),
                        (
                            checksums.value(i).to_string(),
                            colors.value(i).to_string(),
                            {
                                let tags = batch
                                    .column_by_name("tags")
                                    .unwrap()
                                    .as_any()
                                    .downcast_ref::<ListArray>()
                                    .unwrap()
                                    .value(i);
                                let tags = tags.as_any().downcast_ref::<StringArray>().unwrap();
                                (0..tags.len()).map(|i| tags.value(i).to_owned()).collect()
                            },
                        ),
                    );
                }
            }
        }

        Ok(map)
    }

    /// Returns a fully populated `EmbeddingEntry` for `id` so the caller can
    /// mutate metadata (e.g. tags) and upsert without re-running the embedder.
    /// Returns `None` if the entry is not in the database.
    pub(crate) async fn find_entry_by_id(
        &self,
        id: &str,
    ) -> Result<Option<EmbeddingEntry>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if_expr(filter::id(id).into_expr())
            .limit(1)
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        Ok(batches
            .iter()
            .find(|batch| batch.num_rows() > 0)
            .map(|batch| embedding_entry_at(batch, 0)))
    }

    /// The rows for `ids`, keyed by id, as [`Self::find_entry_by_id`] returns them. Ids
    /// without a row are absent.
    pub(crate) async fn entries_by_id(
        &self,
        ids: &[String],
    ) -> Result<std::collections::HashMap<String, EmbeddingEntry>, EmbeddingsError> {
        let mut rows = std::collections::HashMap::new();
        if ids.is_empty() {
            return Ok(rows);
        }
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if_expr(filter::id_in(ids).into_expr())
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;
        for batch in &batches {
            for i in 0..batch.num_rows() {
                let row = embedding_entry_at(batch, i);
                rows.entry(row.id.clone()).or_insert(row);
            }
        }
        Ok(rows)
    }

    #[cfg(test)]
    pub(super) async fn find_batch_by_id(
        &self,
        id: &str,
        columns: &[&str],
    ) -> Result<Option<RecordBatch>, EmbeddingsError> {
        let mut batches = self
            .table
            .query()
            .select(Select::columns(columns))
            .only_if_expr(filter::id(id).into_expr())
            .limit(1)
            .execute()
            .await?
            .try_collect::<Vec<RecordBatch>>()
            .await
            .map_err(|error| EmbeddingsError::LanceDb(error.to_string()))?;

        Ok(batches.pop().filter(|batch| batch.num_rows() > 0))
    }

    /// Returns all embedded documents sorted by source URL. Each title is the text that the
    /// user sees, or the saved form in a table that lacks that text.
    pub async fn list(&self) -> Result<Vec<Entry>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let mut summaries = Vec::new();

        for batch in &batches {
            let Some(cols) = BatchSummaryColumns::from_batch(batch) else {
                continue;
            };

            let title_texts = batch
                .column_by_name("title_text")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());

            for i in 0..batch.num_rows() {
                let mut entry = cols.summary_at(i);
                if let Some(texts) = title_texts.filter(|texts| texts.is_valid(i)) {
                    entry.title = texts.value(i).to_string();
                }
                summaries.push(entry);
            }
        }

        Ok(summaries)
    }
}
