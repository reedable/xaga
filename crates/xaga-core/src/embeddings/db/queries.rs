use super::*;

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
        is_unread: get_bool("is_unread"),
        is_pinned: get_bool("is_pinned"),
        is_trashed: get_bool("is_trashed"),
        vector,
    }
}

impl EmbeddingsDb {
    pub(super) fn visible_rows(&self, predicate: &str, trash_parent: Option<&str>) -> String {
        if self.schema.field_with_name("is_trashed").is_err() {
            return predicate.to_owned();
        }
        let live = "(is_trashed = false OR is_trashed IS NULL)";
        match trash_parent {
            Some(id) => format!(
                "({predicate}) AND ({live} OR (kind = 'annotation' AND reference = '{}'))",
                id.replace('\'', "''"),
            ),
            None => format!("({predicate}) AND {live}"),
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
        self.state_ids("is_unread = true").await
    }

    /// The set of entry ids that are Saved ([`Self::saved_predicate`]), selecting only `id`.
    /// Used for Feed Saved counts.
    pub async fn saved_ids(&self) -> Result<HashSet<String>, EmbeddingsError> {
        self.state_ids(&self.saved_predicate(Some(Kind::Entry)))
            .await
    }

    /// Saved rows of `kind`, or of every kind. A table created before `is_saved` is only
    /// opened read-only, and it uses the expression that `is_saved` derives.
    pub(super) fn saved_predicate(&self, kind: Option<Kind>) -> String {
        if self.schema.field_with_name("is_saved").is_ok() {
            "is_saved = true".into()
        } else {
            crate::saved::index_predicate(kind)
        }
    }

    /// Entry pin identities, also used to detect pin-only drift during recovery.
    pub(crate) async fn pinned_ids(&self, kind: Kind) -> Result<HashSet<String>, EmbeddingsError> {
        self.ids_matching(&format!("kind = '{}' AND is_pinned = true", kind.as_str()))
            .await
    }

    pub(crate) async fn feed_dates(
        &self,
    ) -> Result<HashMap<String, (String, String)>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if(Kind::Feed.predicate())
            .select(Select::columns(&["id", "created_at", "updated_at"]))
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let mut dates = HashMap::new();
        for batch in &batches {
            let column = |name| {
                batch
                    .column_by_name(name)
                    .and_then(|array| array.as_any().downcast_ref::<StringArray>())
                    .ok_or_else(|| {
                        EmbeddingsError::LanceDb(format!("invalid feed date column: {name}"))
                    })
            };
            let (ids, created, updated) =
                (column("id")?, column("created_at")?, column("updated_at")?);
            for index in 0..batch.num_rows() {
                dates.insert(
                    ids.value(index).to_owned(),
                    (
                        created.value(index).to_owned(),
                        updated.value(index).to_owned(),
                    ),
                );
            }
        }
        Ok(dates)
    }

    /// Pinned article summaries, without reading vectors.
    #[cfg(test)]
    pub(crate) async fn filter_pinned_entries(&self) -> Result<Vec<Entry>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&Self::SUMMARY_COLUMNS))
            .only_if(self.visible_rows("kind = 'entry' AND is_pinned = true", None))
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;
        Ok(entries_from_batches(&batches))
    }

    /// The set of entry ids currently bookmarked — read via the `color` Bitmap index.
    pub async fn get_bookmarked_ids(&self) -> Result<HashSet<String>, EmbeddingsError> {
        self.state_ids("color != ''").await
    }

    /// Projects entry-row ids matching a state `predicate` into a set, selecting only the `id`
    /// column so the read never touches the vector.
    async fn state_ids(&self, predicate: &str) -> Result<HashSet<String>, EmbeddingsError> {
        self.ids_matching(&format!("kind = 'entry' AND {predicate}"))
            .await
    }

    pub(crate) async fn trashed_ids(&self) -> Result<HashSet<String>, EmbeddingsError> {
        self.scan_ids("is_trashed = true").await
    }

    async fn ids_matching(&self, predicate: &str) -> Result<HashSet<String>, EmbeddingsError> {
        self.scan_ids(&self.visible_rows(predicate, None)).await
    }

    async fn scan_ids(&self, predicate: &str) -> Result<HashSet<String>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if(predicate)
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
    pub(super) const SUMMARY_COLUMNS: [&'static str; 14] = [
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
        "is_pinned",
        "tags",
        "items",
    ];

    /// Fetches entry rows for the given ids (e.g. a feed's atom-supplied id set),
    /// served by the scalar `id` index. Order is not guaranteed; callers sort.
    pub async fn list_entries_by_ids(&self, ids: &[String]) -> Result<Vec<Entry>, EmbeddingsError> {
        if ids.is_empty() {
            return Ok(vec![]);
        }

        let in_list: Vec<String> = ids
            .iter()
            .map(|id| format!("'{}'", id.replace('\'', "''")))
            .collect();

        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&Self::SUMMARY_COLUMNS))
            .only_if(self.visible_rows(&format!("id IN ({})", in_list.join(", ")), None))
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        Ok(entries_from_batches(&batches))
    }

    /// Mixed list membership is evaluated by indexed kind/color predicates in LanceDB.
    pub(crate) async fn filter_entities(
        &self,
        filter: crate::types::EntityFilter,
    ) -> Result<Vec<crate::types::ListEntity>, EmbeddingsError> {
        let predicate = self.tag_predicate_for(&[], filter, None)?;
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&Self::SUMMARY_COLUMNS))
            .only_if(self.visible_rows(&predicate, None))
            .execute()
            .await?
            .try_collect()
            .await?;
        Ok(list_entities_from_batches(&batches))
    }

    pub(super) fn tag_predicate(
        &self,
        ids: &[String],
        filter: crate::types::EntityFilter,
    ) -> Result<String, EmbeddingsError> {
        self.tag_predicate_for(ids, filter, Some(Kind::Entry))
    }

    pub(super) fn tag_predicate_for(
        &self,
        ids: &[String],
        filter: crate::types::EntityFilter,
        kind: Option<Kind>,
    ) -> Result<String, EmbeddingsError> {
        let mut predicate = kind
            .map(|kind| kind.predicate().to_owned())
            .unwrap_or_else(|| "kind IN ('entry', 'annotation')".into());
        let mut labels = Vec::new();
        for id in ids {
            let parsed = uuid::Uuid::parse_str(id)
                .map_err(|_| EmbeddingsError::Parse("invalid tag ID".into()))?;
            if parsed.get_version_num() != 4 || parsed.to_string() != *id {
                return Err(EmbeddingsError::Parse("invalid tag ID".into()));
            }
            labels.push(format!("'{id}'"));
        }
        if !labels.is_empty() {
            predicate.push_str(&format!(" AND array_has_all(tags, [{}])", labels.join(",")));
        }
        match filter {
            crate::types::EntityFilter::Unread => {
                predicate.push_str(" AND kind = 'entry' AND is_unread = true")
            }
            crate::types::EntityFilter::Bookmarked => {
                predicate.push_str(" AND kind = 'entry' AND color != ''")
            }
            crate::types::EntityFilter::Saved => {
                predicate.push_str(" AND ");
                predicate.push_str(&self.saved_predicate(kind));
            }
            crate::types::EntityFilter::All => {}
        }
        Ok(predicate)
    }

    /// Direct article and annotation assignments matching every selected identity.
    pub async fn list_tag_entities(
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
    pub async fn list_tag_entity_groups(
        &self,
        groups: &[Vec<String>],
        filter: crate::types::EntityFilter,
    ) -> Result<Vec<crate::types::ListEntity>, EmbeddingsError> {
        let predicate = self.tag_group_predicate_for(groups, filter, None)?;
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&Self::SUMMARY_COLUMNS))
            .only_if(self.visible_rows(&predicate, None))
            .execute()
            .await?
            .try_collect()
            .await?;
        let mut entries = list_entities_from_batches(&batches);
        crate::query::filter::sort_entities(&mut entries);
        Ok(entries)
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
        for (kind, column) in [(Kind::Entry, "id"), (Kind::Annotation, "reference")] {
            let alternatives = tag_ids
                .iter()
                .map(|id| {
                    self.tag_predicate_for(
                        std::slice::from_ref(id),
                        crate::types::EntityFilter::All,
                        Some(kind),
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut predicate = format!("(({}))", alternatives.join(") OR ("));
            if let Some(after) = after {
                predicate.push_str(&format!(" AND {column} > '{}'", after.replace('\'', "''")));
            }
            let batches: Vec<RecordBatch> = self
                .table
                .query()
                .select(Select::columns(&[column]))
                .only_if(predicate)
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
        let predicate =
            self.tag_predicate_for(&[id.into()], crate::types::EntityFilter::All, None)?;
        Ok(self
            .table
            .count_rows(Some(self.visible_rows(&predicate, None)))
            .await? as u64)
    }

    fn tag_group_predicate(
        &self,
        groups: &[Vec<String>],
        filter: crate::types::EntityFilter,
    ) -> Result<String, EmbeddingsError> {
        self.tag_group_predicate_for(groups, filter, Some(Kind::Entry))
    }

    pub(super) fn tag_group_predicate_for(
        &self,
        groups: &[Vec<String>],
        filter: crate::types::EntityFilter,
        kind: Option<Kind>,
    ) -> Result<String, EmbeddingsError> {
        let mut predicate = self.tag_predicate_for(&[], filter, kind)?;
        for group in groups {
            if group.is_empty() {
                return Err(EmbeddingsError::Parse("empty tag identity group".into()));
            }
            let alternatives = group
                .iter()
                .map(|id| {
                    self.tag_predicate_for(
                        std::slice::from_ref(id),
                        crate::types::EntityFilter::All,
                        kind,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            predicate.push_str(&format!(" AND (({}))", alternatives.join(") OR (")));
        }
        Ok(predicate)
    }

    pub(super) fn criteria_predicate(
        &self,
        criteria: &EntityCriteria,
    ) -> Result<String, EmbeddingsError> {
        let mut predicate = self.tag_group_predicate_for(
            &criteria.tag_groups,
            crate::types::EntityFilter::All,
            None,
        )?;
        if let Some(is_unread) = criteria.is_unread {
            predicate.push_str(&format!(" AND is_unread = {is_unread}"));
        }
        if !criteria.colors.is_empty() {
            let colors = criteria
                .colors
                .iter()
                .map(|color| format!("'{}'", color.replace('\'', "''")))
                .collect::<Vec<_>>()
                .join(", ");
            predicate.push_str(&format!(" AND color IN ({colors})"));
        }
        Ok(predicate)
    }

    /// The unread Entries and the Saved Entries and annotations that match `criteria`.
    pub(crate) async fn count_matching(
        &self,
        criteria: &EntityCriteria,
    ) -> Result<(usize, usize), EmbeddingsError> {
        let predicate = self.criteria_predicate(criteria)?;
        let unread = format!("{predicate} AND kind = 'entry' AND is_unread = true");
        let saved = format!("{predicate} AND {}", self.saved_predicate(None));
        Ok(tokio::try_join!(
            self.table
                .count_rows(Some(self.visible_rows(&unread, None))),
            self.table.count_rows(Some(self.visible_rows(&saved, None))),
        )?)
    }

    /// The Entries and annotations that match `criteria`, in no particular order.
    pub(crate) async fn list_matching(
        &self,
        criteria: &EntityCriteria,
    ) -> Result<Vec<crate::types::ListEntity>, EmbeddingsError> {
        let predicate = self.criteria_predicate(criteria)?;
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&Self::SUMMARY_COLUMNS))
            .only_if(self.visible_rows(&predicate, None))
            .execute()
            .await?
            .try_collect()
            .await?;
        Ok(list_entities_from_batches(&batches))
    }

    pub async fn count_tag_group_unread(
        &self,
        groups: &[Vec<String>],
    ) -> Result<usize, EmbeddingsError> {
        Ok(self
            .table
            .count_rows(Some(self.visible_rows(
                &self.tag_group_predicate(groups, crate::types::EntityFilter::Unread)?,
                None,
            )))
            .await?)
    }

    /// Counts every Tag in one scan of the tagged rows, so the cost does not grow with
    /// the number of Tags. `merged` maps each ID of a Tag being merged to the surviving
    /// ID; a row that carries both counts once. Tags without a row are absent.
    pub async fn count_tags(
        &self,
        merged: &HashMap<String, String>,
    ) -> Result<Vec<TagCounts>, EmbeddingsError> {
        // A tagged row is Saved, so the Saved filter keeps all of them.
        let predicate = format!(
            "{} AND array_length(tags) > 0",
            self.tag_predicate_for(&[], crate::types::EntityFilter::Saved, None)?
        );
        let mut batches = self
            .table
            .query()
            .select(Select::columns(&["kind", "is_unread", "tags"]))
            .only_if(self.visible_rows(&predicate, None))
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
                let is_unread = unread.value(row) && kinds.value(row) == Kind::Entry.as_str();
                for id in ids {
                    if !counts.contains_key(id) {
                        counts.insert(
                            id.to_owned(),
                            TagCounts {
                                id: id.to_owned(),
                                unread_count: 0,
                                saved_count: 0,
                            },
                        );
                    }
                    let count = counts.get_mut(id).expect("inserted above");
                    count.unread_count += usize::from(is_unread);
                    count.saved_count += 1;
                }
            }
        }
        Ok(counts.into_values().collect())
    }

    /// The Entry IDs among `ids` that pass `filter`.
    pub(crate) async fn filter_entry_ids(
        &self,
        ids: &[String],
        filter: crate::types::EntityFilter,
    ) -> Result<HashSet<String>, EmbeddingsError> {
        let filter = self.tag_predicate(&[], filter)?;
        let mut matching = HashSet::new();
        for ids in ids.chunks(1024) {
            let in_list: Vec<String> = ids
                .iter()
                .map(|id| format!("'{}'", id.replace('\'', "''")))
                .collect();
            matching.extend(
                self.ids_matching(&format!("{filter} AND id IN ({})", in_list.join(", ")))
                    .await?,
            );
        }
        Ok(matching)
    }

    /// Count the intersection once, independently of list/text filters.
    pub async fn count_tag_unread(&self, ids: &[String]) -> Result<usize, EmbeddingsError> {
        let predicate = self.tag_predicate(ids, crate::types::EntityFilter::Unread)?;
        Ok(self
            .table
            .count_rows(Some(self.visible_rows(&predicate, None)))
            .await?)
    }

    /// All entry rows (`kind = 'entry'`).
    pub async fn list_entries(&self) -> Result<Vec<Entry>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&Self::SUMMARY_COLUMNS))
            .only_if(self.visible_rows(&Kind::Entry.predicate(), None))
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
            .select(Select::columns(&Self::SUMMARY_COLUMNS))
            .only_if(self.visible_rows(
                &format!("{} AND color != ''", Kind::Entry.predicate()),
                None,
            ))
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        Ok(entries_from_batches(&batches))
    }

    /// Read-only per-kind summary: total rows and how many are embedded (non-null
    /// vector). Counts are pushed down to LanceDB (no row materialization). Kinds
    /// with zero rows are omitted.
    pub async fn get_embedding_status(&self) -> Result<Vec<KindStatus>, EmbeddingsError> {
        let mut out = Vec::new();

        for kind in [Kind::Entry, Kind::Annotation, Kind::Topic, Kind::Feed] {
            let total = self
                .table
                .count_rows(Some(kind.predicate()))
                .await
                .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

            if total == 0 {
                continue;
            }

            let embedded = self
                .table
                .count_rows(Some(format!("{} AND vector IS NOT NULL", kind.predicate())))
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

    /// Counts the rows shown by All Entities and its unread and Saved subsets without
    /// materializing rows or vectors.
    pub async fn all_entities_counts(&self) -> Result<AllEntitiesCounts, EmbeddingsError> {
        let saved = self.tag_predicate_for(&[], crate::types::EntityFilter::Saved, None)?;
        let (entry_count, unread_count, saved_count) = tokio::try_join!(
            self.table.count_rows(Some(
                self.visible_rows("kind = 'entry' OR kind = 'annotation'", None)
            )),
            self.table
                .count_rows(Some(self.visible_rows("is_unread = true", None))),
            self.table.count_rows(Some(self.visible_rows(&saved, None))),
        )
        .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        Ok(AllEntitiesCounts {
            entry_count,
            unread_count,
            saved_count,
        })
    }

    /// Returns a map of `id → (checksum, reference, has_vector, kind)` for every row.
    /// `reference` is non-empty only for annotation rows (it holds the parent article ID).
    /// `has_vector` is false for rows inserted before their embedding was computed.
    /// `kind` is the row-kind discriminator ("entry" | "annotation" | "topic" | "feed").
    /// Used by recovery to determine which files need (re-)embedding.
    /// Returns `id → (checksum, reference, has_vector, kind, entities, is_unread)` for every row, in one full scan.
    /// `entities` is the row's membership list — for entry rows, the recorded annotation membership that
    /// recovery diffs against the `.md` to gate the annotation reconcile without a per-entry query.
    pub(crate) async fn list_entries_meta(
        &self,
    ) -> Result<
        HashMap<
            String,
            (
                String,
                String,
                bool,
                String,
                Vec<String>,
                bool,
                String,
                Vec<String>,
            ),
        >,
        EmbeddingsError,
    > {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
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

            let references = batch
                .column_by_name("reference")
                .and_then(|c| c.as_any().downcast_ref::<StringArray>());

            let vectors = batch
                .column_by_name("vector")
                .and_then(|c| c.as_any().downcast_ref::<FixedSizeListArray>());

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
                    let has_vector = vectors.map_or(false, |v| !v.is_null(i));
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

        Ok(map)
    }

    /// Returns a map of `id → checksum` for all annotation rows belonging to `article_id`.
    /// Returns `(checksum, color, tags)` per annotation id for the given article.
    pub(crate) async fn get_annotation_meta_for_article(
        &self,
        article_id: &str,
    ) -> Result<HashMap<String, (String, String, Vec<String>)>, EmbeddingsError> {
        let escaped = article_id.replace('\'', "''");

        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .select(Select::columns(&["id", "checksum", "color", "tags"]))
            .only_if(format!("reference = '{escaped}'"))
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
    pub(crate) async fn get_entry(
        &self,
        id: &str,
    ) -> Result<Option<EmbeddingEntry>, EmbeddingsError> {
        let escaped = id.replace('\'', "''");

        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if(format!("id = '{escaped}'"))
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

    /// The rows for `ids`, keyed by id, as [`Self::get_entry`] returns them. Ids
    /// without a row are absent.
    pub(crate) async fn get_entries(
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
            .only_if(Self::id_predicate(ids))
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

    pub(super) fn id_predicate(ids: &[String]) -> String {
        let ids: Vec<String> = ids
            .iter()
            .map(|id| format!("'{}'", id.replace('\'', "''")))
            .collect();
        format!("id IN ({})", ids.join(", "))
    }

    #[cfg(test)]
    pub(super) async fn find_batch_by_id(
        &self,
        id: &str,
        columns: &[&str],
    ) -> Result<Option<RecordBatch>, EmbeddingsError> {
        let escaped = id.replace('\'', "''");
        let mut batches = self
            .table
            .query()
            .select(Select::columns(columns))
            .only_if(format!("id = '{escaped}'"))
            .limit(1)
            .execute()
            .await?
            .try_collect::<Vec<RecordBatch>>()
            .await
            .map_err(|error| EmbeddingsError::LanceDb(error.to_string()))?;

        Ok(batches.pop().filter(|batch| batch.num_rows() > 0))
    }

    /// Returns all embedded documents sorted by source URL.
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

            for i in 0..batch.num_rows() {
                summaries.push(cols.summary_at(i));
            }
        }

        Ok(summaries)
    }

    /// Returns all annotation rows (those with a non-empty `reference` column),
    /// sorted by `created_at`.
    pub async fn list_annotations(&self) -> Result<Vec<PartialAnnotation>, EmbeddingsError> {
        let batches: Vec<RecordBatch> = self
            .table
            .query()
            .only_if(self.visible_rows(&Kind::Annotation.predicate(), None))
            .execute()
            .await?
            .try_collect()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let mut results = Vec::new();

        for batch in &batches {
            let Some(cols) = BatchSummaryColumns::from_batch(batch) else {
                continue;
            };

            for i in 0..batch.num_rows() {
                results.push(PartialAnnotation {
                    is_saved: crate::saved::ANNOTATION_IS_SAVED,
                    id: cols.ids.value(i).to_string(),
                    reference: cols.reference_at(i),
                    title: cols.titles.value(i).to_string(),
                    color: cols.color_at(i),
                    created_at: cols.created_ats.value(i).to_string(),
                    url: cols.sources.value(i).to_string(),
                });
            }
        }

        results.sort_by(|a, b| a.created_at.cmp(&b.created_at));

        Ok(results)
    }
}
