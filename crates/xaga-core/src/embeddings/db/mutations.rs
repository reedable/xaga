use super::filter::{self, Filter};
use super::rows;
use super::*;

impl EmbeddingsDb {
    pub(crate) async fn set_article_trash(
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
    async fn update_rows(
        &self,
        rows: Filter,
        update: &rows::RowUpdate<'_>,
    ) -> Result<(), EmbeddingsError> {
        self.ensure_owned()?;
        rows::update(&self.table, rows, update, rows::UPDATE_BATCH_ROWS, &|| {
            self.ensure_owned()
        })
        .await?;
        Ok(())
    }

    /// Remove one identity from a bounded Entry batch, preserving every other column.
    pub(crate) async fn patch_tag_batch(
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
    pub(crate) async fn set_entry_tag_ids(
        &self,
        entry: &str,
        tags: &[String],
    ) -> Result<(), EmbeddingsError> {
        self.set_target_tag_ids(entry, None, tags).await
    }

    pub(crate) async fn set_annotation_tag_ids(
        &self,
        entry: &str,
        annotation: &str,
        tags: &[String],
    ) -> Result<(), EmbeddingsError> {
        self.set_target_tag_ids(annotation, Some(entry), tags).await
    }

    async fn set_target_tag_ids(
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
    pub(crate) async fn set_unread_batch(
        &self,
        ids: &[String],
        is_unread: bool,
    ) -> Result<(), EmbeddingsError> {
        self.set_entry_columns(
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
    pub(crate) async fn set_color_batch(
        &self,
        ids: &[String],
        color: &str,
    ) -> Result<(), EmbeddingsError> {
        self.set_entry_columns(
            ids,
            &rows::RowUpdate {
                color: Some(color),
                ..Default::default()
            },
        )
        .await
    }

    async fn set_entry_columns(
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
        self.ensure_owned()?;
        rows::delete(&self.table, filter::id(&entry.id))
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let batch = entry_to_batch(entry, &self.schema)?;

        let reader: Box<dyn RecordBatchReader + Send> = Box::new(RecordBatchIterator::new(
            vec![Ok(batch)],
            self.schema.clone(),
        ));

        self.ensure_owned()?;
        self.table
            .add(reader)
            .execute()
            .await
            .map(|_| ())
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))
    }

    /// Inserts many rows in a single `add`, with no per-row `get_entry`/`delete`.
    /// Intended for bulk recovery into a table that has no pre-existing rows for
    /// these ids (e.g. a fresh post-`reset` recovery); it does not de-duplicate.
    pub(crate) async fn add_batch(
        &self,
        entries: Vec<EmbeddingEntry>,
    ) -> Result<(), EmbeddingsError> {
        if entries.is_empty() {
            return Ok(());
        }

        let batch = entries_to_batch(entries, &self.schema)?;

        let reader: Box<dyn RecordBatchReader + Send> = Box::new(RecordBatchIterator::new(
            vec![Ok(batch)],
            self.schema.clone(),
        ));

        self.ensure_owned()?;
        self.table
            .add(reader)
            .execute()
            .await
            .map(|_| ())
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))
    }

    /// Deletes the row whose `id` column matches exactly.
    pub(crate) async fn delete_by_id(&self, id: &str) -> Result<(), EmbeddingsError> {
        self.ensure_owned()?;
        rows::delete(&self.table, filter::id(id)).await?;
        Ok(())
    }

    /// Deletes all rows whose `id` is in `ids` using a single operation.
    /// Skips the call entirely when `ids` is empty.
    pub(crate) async fn delete_by_ids(&self, ids: &[String]) -> Result<(), EmbeddingsError> {
        if ids.is_empty() {
            return Ok(());
        }

        self.ensure_owned()?;
        rows::delete(&self.table, filter::id_in(ids)).await?;

        Ok(())
    }
}
