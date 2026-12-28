use super::filter::{self, Filter};
use super::rows;
use super::*;

impl EmbeddingsDb {
    pub(crate) async fn update_article_trash(
        &self,
        id: &str,
        trashed: bool,
    ) -> Result<(), EmbeddingsError> {
        let rows = filter::kind(Kind::Entry)
            .and(filter::id(id))
            .or(filter::kind(Kind::Annotation).and(filter::reference(id)))
            .and(filter::trash_differs(trashed));
        self.update_rows(
            rows,
            &rows::RowUpdate {
                is_trashed: Some(trashed),
                ..Default::default()
            },
        )
        .await
    }

    /// Updates the rows that match `rows`, checking write ownership before each commit.
    pub(super) async fn update_rows(
        &self,
        rows: Filter,
        update: &rows::RowUpdate<'_>,
    ) -> Result<(), EmbeddingsError> {
        self.validate_ownership()?;
        rows::update(&self.table, rows, update, rows::UPDATE_BATCH_ROWS, &|| {
            self.validate_ownership()
        })
        .await?;
        Ok(())
    }

    /// Remove one identity from a bounded Entry batch, preserving every other column.
    pub(crate) async fn update_tag_batch(
        &self,
        tag_id: &str,
        replacement: Option<&str>,
        ids: &[String],
    ) -> Result<(), EmbeddingsError> {
        if ids.is_empty() {
            return Ok(());
        }
        if ids.len() > 1024 {
            return Err(std::io::Error::other("tag batch exceeds 1024 Entries").into());
        }
        let selected = self
            .tag_filter_for(&[tag_id.into()], crate::types::EntityFilter::All, None)?
            .and(filter::id_in(ids).or(filter::reference_in(ids)));
        let replacement = match replacement {
            Some(replacement) => {
                self.tag_filter(&[replacement.into()], crate::types::EntityFilter::All)?;
                Some(replacement.to_owned())
            }
            None => None,
        };
        let tag_id = tag_id.to_owned();
        // The losing ID is removed, and the survivor added once where it is absent,
        // in one commit per batch. A crash before the commit leaves the losing IDs
        // eligible for the persisted replay.
        let change = move |tags: &[String]| -> Vec<String> {
            let mut tags: Vec<String> =
                tags.iter().filter(|tag| **tag != tag_id).cloned().collect();
            if let Some(replacement) = &replacement
                && !tags.contains(replacement)
            {
                tags.push(replacement.clone());
            }
            tags
        };
        self.update_rows(
            selected,
            &rows::RowUpdate {
                tags: Some(&change),
                ..Default::default()
            },
        )
        .await
    }

    /// A merge can invalidate the identity carried by an older assignment delta.
    /// This reconciles that Entry's current source assignments without replacing other columns.
    pub(crate) async fn update_entry_tag_ids(
        &self,
        entry: &str,
        tags: &[String],
    ) -> Result<(), EmbeddingsError> {
        self.update_target_tag_ids(entry, None, tags).await
    }

    pub(crate) async fn update_annotation_tag_ids(
        &self,
        entry: &str,
        annotation: &str,
        tags: &[String],
    ) -> Result<(), EmbeddingsError> {
        self.update_target_tag_ids(annotation, Some(entry), tags)
            .await
    }

    async fn update_target_tag_ids(
        &self,
        id: &str,
        parent: Option<&str>,
        tags: &[String],
    ) -> Result<(), EmbeddingsError> {
        self.tag_filter(tags, crate::types::EntityFilter::All)?;
        let target = match parent {
            Some(parent) => filter::kind(Kind::Annotation)
                .and(filter::reference(parent))
                .and(filter::id(id)),
            None => filter::kind(Kind::Entry).and(filter::id(id)),
        };
        let tags = tags.to_vec();
        let change = move |_: &[String]| tags.clone();
        self.update_rows(
            target,
            &rows::RowUpdate {
                tags: Some(&change),
                ..Default::default()
            },
        )
        .await
    }

    /// Sets reading state on the existing Entry rows for `ids` in one commit,
    /// preserving every other column.
    pub(crate) async fn update_unread_batch(
        &self,
        ids: &[String],
        is_unread: bool,
    ) -> Result<(), EmbeddingsError> {
        self.update_entry_columns(
            ids,
            &rows::RowUpdate {
                is_unread: Some(is_unread),
                ..Default::default()
            },
        )
        .await
    }

    /// Sets the color on the existing Entry rows for `ids` in one commit; an
    /// empty color removes the marking.
    pub(crate) async fn update_color_batch(
        &self,
        ids: &[String],
        color: &str,
    ) -> Result<(), EmbeddingsError> {
        self.update_entry_columns(
            ids,
            &rows::RowUpdate {
                color: Some(color),
                ..Default::default()
            },
        )
        .await
    }

    /// Sets the import date on the existing Entry rows for `ids` in one commit.
    pub(crate) async fn update_import_date_batch(
        &self,
        ids: &[String],
        imported_at: &str,
    ) -> Result<(), EmbeddingsError> {
        self.update_entry_columns(
            ids,
            &rows::RowUpdate {
                imported_at: Some(imported_at),
                ..Default::default()
            },
        )
        .await
    }

    /// Records whether the existing Entry rows for `ids` have a comment, in one commit.
    pub(crate) async fn update_comment_batch(
        &self,
        ids: &[String],
        has_comment: bool,
    ) -> Result<(), EmbeddingsError> {
        self.update_entry_columns(
            ids,
            &rows::RowUpdate {
                has_comment: Some(has_comment),
                ..Default::default()
            },
        )
        .await
    }

    /// Replaces the saved titles of the rows that match `rows`, and their summaries when
    /// given, with the text of each. Every other column keeps its value.
    pub(crate) async fn update_saved_text(
        &self,
        rows: Filter,
        title: rows::SavedTextChange<'_>,
        summary: Option<rows::SavedTextChange<'_>>,
    ) -> Result<(), EmbeddingsError> {
        let update = rows::RowUpdate {
            title: Some(title),
            summary,
            ..Default::default()
        };
        self.validate_ownership()?;
        rows::update(
            &self.table,
            rows,
            &update,
            rows::BULK_UPDATE_BATCH_ROWS,
            &|| self.validate_ownership(),
        )
        .await?;
        Ok(())
    }

    async fn update_entry_columns(
        &self,
        ids: &[String],
        update: &rows::RowUpdate<'_>,
    ) -> Result<(), EmbeddingsError> {
        if ids.is_empty() {
            return Ok(());
        }
        self.update_rows(filter::kind(Kind::Entry).and(filter::id_in(ids)), update)
            .await
    }

    /// Makes `members`, the article IDs the Feed's `.atom` lists, the only Entry
    /// rows that carry `feed_id`. Rows that already agree are not rewritten.
    pub(crate) async fn update_feed_members(
        &self,
        feed_id: &str,
        members: &[String],
    ) -> Result<(), EmbeddingsError> {
        let members: HashSet<&str> = members.iter().map(String::as_str).collect();
        let current = self
            .scan_ids(filter::kind(Kind::Entry).and(filter::in_feed(feed_id)))
            .await?;
        let joining: Vec<String> = members
            .iter()
            .filter(|id| !current.contains(**id))
            .map(|id| (*id).to_owned())
            .collect();
        let leaving: Vec<String> = current
            .into_iter()
            .filter(|id| !members.contains(id.as_str()))
            .collect();
        let join = |_: &str, feeds: &[String]| -> Vec<String> {
            let mut feeds = feeds.to_vec();
            if !feeds.iter().any(|feed| feed == feed_id) {
                feeds.push(feed_id.to_owned());
                feeds.sort();
            }
            feeds
        };
        let leave = |_: &str, feeds: &[String]| -> Vec<String> {
            feeds
                .iter()
                .filter(|feed| *feed != feed_id)
                .cloned()
                .collect()
        };
        let changes: [(&[String], rows::ListChange<'_>); 2] =
            [(&joining, &join), (&leaving, &leave)];
        for (ids, change) in changes {
            for ids in ids.chunks(rows::UPDATE_BATCH_ROWS) {
                self.update_rows(
                    filter::kind(Kind::Entry).and(filter::id_in(ids)),
                    &rows::RowUpdate {
                        feeds: Some(change),
                        ..Default::default()
                    },
                )
                .await?;
            }
        }
        Ok(())
    }

    /// Gives every Entry row the Feed IDs that `expected` lists for it, sorted, and
    /// none when it is absent. `expected` must come from every `.atom` file.
    /// Returns the number of rows corrected.
    pub(crate) async fn reconcile_feed_members(
        &self,
        expected: &HashMap<String, Vec<String>>,
    ) -> Result<usize, EmbeddingsError> {
        let stale: Vec<String> = self
            .feed_memberships()
            .await?
            .into_iter()
            .filter(|(id, feeds)| {
                let wanted = expected.get(id).map(Vec::as_slice).unwrap_or_default();
                feeds.as_deref() != Some(wanted)
            })
            .map(|(id, _)| id)
            .collect();
        self.replace_feeds(&stale, expected).await?;
        Ok(stale.len())
    }

    /// Gives the Entry rows `ids` the Feed IDs that `expected` lists for them.
    pub(crate) async fn replace_feeds(
        &self,
        ids: &[String],
        expected: &HashMap<String, Vec<String>>,
    ) -> Result<(), EmbeddingsError> {
        let change = |id: &str, _: &[String]| expected.get(id).cloned().unwrap_or_default();
        for ids in ids.chunks(rows::UPDATE_BATCH_ROWS) {
            self.update_rows(
                filter::kind(Kind::Entry).and(filter::id_in(ids)),
                &rows::RowUpdate {
                    feeds: Some(&change),
                    ..Default::default()
                },
            )
            .await?;
        }
        Ok(())
    }

    /// Inserts an embedding row, replacing any existing row with the same id.
    pub(crate) async fn upsert(&self, entry: EmbeddingEntry) -> Result<(), EmbeddingsError> {
        // Delete before insert rather than using merge_insert.
        //
        // merge_insert performs a relational join between the incoming row and all
        // matching rows in the table.  If the table already contains two rows with
        // the same id (from a previous bug or interrupted recovery), merge_insert
        // emits one updated output row per match — doubling the duplicates on every
        // subsequent upsert instead of cleaning them up.
        //
        // An explicit delete-then-insert guarantees exactly one row per id
        // regardless of prior state.  The service processes one message at a time
        // on a single thread, so this two-step operation is effectively atomic from
        // the application's perspective.
        let mut entry = entry;
        self.assign_topics(&mut entry);
        self.validate_ownership()?;
        rows::delete(&self.table, filter::id(&entry.id))
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let batch = entry_to_batch(entry, &self.schema)?;

        let reader: Box<dyn RecordBatchReader + Send> = Box::new(RecordBatchIterator::new(
            vec![Ok(batch)],
            self.schema.clone(),
        ));

        self.validate_ownership()?;
        self.table
            .add(reader)
            .execute()
            .await
            .map(|_| ())
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))
    }

    /// Inserts many rows in a single `add`, with no per-row `find_entry_by_id`/`delete`.
    /// Intended for bulk recovery into a table that has no pre-existing rows for
    /// these ids (e.g. a fresh post-deletion recovery); it does not de-duplicate.
    pub(crate) async fn create_batch(
        &self,
        entries: Vec<EmbeddingEntry>,
    ) -> Result<(), EmbeddingsError> {
        if entries.is_empty() {
            return Ok(());
        }
        let mut entries = entries;
        for entry in &mut entries {
            self.assign_topics(entry);
        }

        let batch = entries_to_batch(entries, &self.schema)?;

        let reader: Box<dyn RecordBatchReader + Send> = Box::new(RecordBatchIterator::new(
            vec![Ok(batch)],
            self.schema.clone(),
        ));

        self.validate_ownership()?;
        self.table
            .add(reader)
            .execute()
            .await
            .map(|_| ())
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))
    }

    /// Deletes the row whose `id` column matches exactly.
    pub(crate) async fn delete_by_id(&self, id: &str) -> Result<(), EmbeddingsError> {
        self.validate_ownership()?;
        rows::delete(&self.table, filter::id(id)).await?;
        Ok(())
    }

    /// Deletes all rows whose `id` is in `ids` using a single operation.
    /// Skips the call entirely when `ids` is empty.
    pub(crate) async fn delete_by_ids(&self, ids: &[String]) -> Result<(), EmbeddingsError> {
        if ids.is_empty() {
            return Ok(());
        }

        self.validate_ownership()?;
        rows::delete(&self.table, filter::id_in(ids)).await?;

        Ok(())
    }
}
