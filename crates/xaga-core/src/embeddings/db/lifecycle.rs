use std::sync::atomic::Ordering;

use super::*;
use crate::library::LibraryLocation;

impl EmbeddingsDb {
    /// Refuses every later mutation through this handle and its clones once write
    /// ownership is lost. A mutation already submitted may finish.
    pub(crate) fn set_mutation_ownership(&mut self, ownership: crate::library_writer::Ownership) {
        self.ownership = Some(ownership);
    }

    pub(super) fn validate_ownership(&self) -> std::io::Result<()> {
        self.ownership
            .map_or(Ok(()), crate::library_writer::Ownership::ensure_owned)
    }

    /// Bulk CLI maintenance uses the same compaction/pruning as the service,
    /// then catches scalar indexes up with newly written fragments.
    pub(crate) async fn maintain(&self) -> Result<(), EmbeddingsError> {
        self.reload().await?;
        if self.count().await? == 0 {
            return Ok(());
        }
        self.compact().await?;
        self.create_missing_indexes().await?;
        self.validate_ownership()?;
        self.table
            .optimize(lancedb::table::optimize::OptimizeAction::Index(
                Default::default(),
            ))
            .await?;
        self.reload().await
    }

    /// Opens an existing embeddings table without creating or migrating it. The error is
    /// an I/O `NotFound` when there is no index.
    pub async fn open_readonly(location: &LibraryLocation) -> Result<Self, EmbeddingsError> {
        let db_path = crate::library::index_path(location);
        // Connecting to a missing local database may create its directory.
        // Read-only startup must not initialize a cache for an older library.
        if !tokio::fs::metadata(&db_path).await?.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "embeddings path is not a directory",
            )
            .into());
        }
        let connection = lancedb::connect(db_path.to_str().ok_or_else(|| {
            EmbeddingsError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "non-UTF-8 path",
            ))
        })?)
        .execute()
        .await?;
        let table = match connection.open_table("documents").execute().await {
            Err(lancedb::Error::TableNotFound { .. }) => {
                return Err(std::io::Error::from(std::io::ErrorKind::NotFound).into());
            }
            table => table?,
        };
        let schema = table.schema().await?;
        let has_saved_column = schema.field_with_name("is_saved").is_ok();
        let keep_from = Arc::new(table.version().await?.into());

        Ok(Self {
            tag_resolver: crate::tags::CachedResolver::new(location.root()),
            _connection: connection,
            table,
            schema,
            has_saved_column,
            ownership: None,
            topic_scorer: Default::default(),
            topic_records_path: Arc::new(crate::library::topic_records_path(location)),
            topic_records_cleared: Default::default(),
            keep_from,
        })
    }

    /// Opens the embeddings table for mutation. Possession of the library lock is required for
    /// creation and schema migration as well as subsequent writes through the returned handle.
    pub async fn open_writer(
        location: &LibraryLocation,
        _lock: &FileLock,
    ) -> Result<Self, EmbeddingsError> {
        let retired = crate::library::retired_index_path(location);
        if let Ok(Err(error)) = tokio::task::spawn_blocking(move || remove_index(&retired)).await {
            log::warn!("EmbeddingsDb: files of a deleted index remain: {error}");
        }
        Self::open_mutating(location).await
    }

    /// Test databases are isolated and do not participate in the process-level library lock.
    #[cfg(test)]
    pub(crate) async fn open(location: &LibraryLocation) -> Result<Self, EmbeddingsError> {
        Self::open_mutating(location).await
    }

    /// Removes a column, as a table from before it existed lacks it.
    #[cfg(test)]
    pub(crate) async fn drop_column(&self, name: &str) {
        self.table.drop_columns(&[name]).await.unwrap();
    }

    /// Opens the `embeddings.lance` database of the library at `location`, creating an empty table only
    /// on first run (when it does not exist yet).
    ///
    /// If the table exists but cannot be opened, this returns the open error rather than recreating
    /// it. A transient open failure (corruption, fd exhaustion, an IO hiccup) must never be
    /// "fixed" by overwriting or deleting a populated index — doing so has wiped the entire
    /// embeddings mirror. Deleting a damaged index is a separate, explicit operation
    /// ([`Self::delete_index_directory`]).
    async fn open_mutating(location: &LibraryLocation) -> Result<Self, EmbeddingsError> {
        let schema = make_schema();
        let db_path = crate::library::index_path(location);
        let connection = lancedb::connect(db_path.to_str().ok_or_else(|| {
            EmbeddingsError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "non-UTF-8 path",
            ))
        })?)
        .execute()
        .await?;

        match connection.open_table("documents").execute().await {
            Ok(table) => {
                // Roll the `items` column onto a table created before it existed. `AllNulls`
                // is metadata-only (no fragment rewrite, no re-embed) — see lance schema_evolution.
                if table.schema().await?.field_with_name("items").is_err() {
                    log::info!(
                        "EmbeddingsDb: adding 'items' column to existing table (metadata-only)"
                    );
                    let entities_schema = Arc::new(Schema::new(vec![Field::new(
                        "items",
                        DataType::List(Arc::new(Field::new("item", DataType::Utf8, true))),
                        true,
                    )]));
                    table
                        .add_columns(
                            lancedb::table::NewColumnTransform::AllNulls(entities_schema),
                            None,
                        )
                        .await?;
                }
                if table.schema().await?.field_with_name("is_trashed").is_err() {
                    let trash_schema = Arc::new(Schema::new(vec![Field::new(
                        "is_trashed",
                        DataType::Boolean,
                        true,
                    )]));
                    table
                        .add_columns(
                            lancedb::table::NewColumnTransform::AllNulls(trash_schema),
                            None,
                        )
                        .await?;
                }
                // Recovery fills which articles have a comment; until then none is Saved for it.
                if table
                    .schema()
                    .await?
                    .field_with_name("has_comment")
                    .is_err()
                {
                    log::info!("EmbeddingsDb: adding 'has_comment' column to existing table");
                    let comment_schema = Arc::new(Schema::new(vec![Field::new(
                        "has_comment",
                        DataType::Boolean,
                        true,
                    )]));
                    table
                        .add_columns(
                            lancedb::table::NewColumnTransform::AllNulls(comment_schema),
                            None,
                        )
                        .await?;
                }
                // Unlike the columns above, `is_saved` is derived from each row in the
                // same commit, so no row is ever without it. This rewrites every fragment once.
                if table.schema().await?.field_with_name("is_saved").is_err() {
                    log::info!("EmbeddingsDb: adding 'is_saved' column to existing table");
                    table
                        .add_columns(
                            lancedb::table::NewColumnTransform::SqlExpressions(vec![(
                                "is_saved".into(),
                                filter::IS_SAVED_SQL.into(),
                            )]),
                            None,
                        )
                        .await?;
                }
                // Recovery fills Feed membership from the `.atom` files; until then
                // every row reads as in no Feed.
                if table.schema().await?.field_with_name("feeds").is_err() {
                    log::info!("EmbeddingsDb: adding 'feeds' column to existing table");
                    let feeds_schema = Arc::new(Schema::new(vec![Field::new(
                        "feeds",
                        DataType::List(Arc::new(Field::new("item", DataType::Utf8, true))),
                        true,
                    )]));
                    table
                        .add_columns(
                            lancedb::table::NewColumnTransform::AllNulls(feeds_schema),
                            None,
                        )
                        .await?;
                }
                // Recovery fills the details of each Feed; until then the Feed list reads
                // the `.atom` files.
                if table
                    .schema()
                    .await?
                    .field_with_name("feed_details")
                    .is_err()
                {
                    log::info!("EmbeddingsDb: adding 'feed_details' column to existing table");
                    let details_schema = Arc::new(Schema::new(vec![Field::new(
                        "feed_details",
                        DataType::Utf8,
                        true,
                    )]));
                    table
                        .add_columns(
                            lancedb::table::NewColumnTransform::AllNulls(details_schema),
                            None,
                        )
                        .await?;
                }
                // Recovery fills the import dates; until then no row reads as imported.
                if table
                    .schema()
                    .await?
                    .field_with_name("imported_at")
                    .is_err()
                {
                    log::info!("EmbeddingsDb: adding 'imported_at' column to existing table");
                    let imported_schema = Arc::new(Schema::new(vec![Field::new(
                        "imported_at",
                        DataType::Utf8,
                        true,
                    )]));
                    table
                        .add_columns(
                            lancedb::table::NewColumnTransform::AllNulls(imported_schema),
                            None,
                        )
                        .await?;
                }
                // The upgrade to 0.36 fills the text of titles and Feed descriptions; until
                // then text filters match the saved form.
                if table.schema().await?.field_with_name("title_text").is_err() {
                    log::info!("EmbeddingsDb: adding text columns to existing table");
                    let text_schema = Arc::new(Schema::new(vec![
                        Field::new("title_text", DataType::Utf8, true),
                        Field::new("summary_text", DataType::Utf8, true),
                    ]));
                    table
                        .add_columns(
                            lancedb::table::NewColumnTransform::AllNulls(text_schema),
                            None,
                        )
                        .await?;
                }
                let keep_from = Arc::new(table.version().await?.into());
                Ok(EmbeddingsDb {
                    tag_resolver: crate::tags::CachedResolver::new(location.root()),
                    _connection: connection,
                    table,
                    schema,
                    has_saved_column: true,
                    ownership: None,
                    topic_scorer: Default::default(),
                    topic_records_path: Arc::new(crate::library::topic_records_path(location)),
                    topic_records_cleared: Default::default(),
                    keep_from,
                })
            }
            // First run: the table genuinely does not exist yet — create it empty.
            Err(lancedb::Error::TableNotFound { .. }) => {
                create_empty_documents_table(&connection, &schema).await?;
                let table = connection.open_table("documents").execute().await?;
                let keep_from = Arc::new(table.version().await?.into());
                Ok(EmbeddingsDb {
                    tag_resolver: crate::tags::CachedResolver::new(location.root()),
                    _connection: connection,
                    table,
                    schema,
                    has_saved_column: true,
                    ownership: None,
                    topic_scorer: Default::default(),
                    topic_records_path: Arc::new(crate::library::topic_records_path(location)),
                    topic_records_cleared: Default::default(),
                    keep_from,
                })
            }
            // The table exists but failed to open. Surface the error — never recreate/overwrite,
            // which would delete a populated index on a merely transient failure.
            Err(e) => Err(e.into()),
        }
    }

    /// Drops and recreates the "documents" table, erasing all indexed data.
    /// The `EmbeddingsDb` instance remains valid and ready for new inserts.
    #[cfg(test)]
    pub(crate) async fn replace_documents_table(&mut self) -> Result<(), EmbeddingsError> {
        self.validate_ownership()?;
        self._connection.drop_table("documents", &[]).await?;

        self.validate_ownership()?;
        create_empty_documents_table(&self._connection, &self.schema).await?;
        self.table = self._connection.open_table("documents").execute().await?;
        self.keep_from
            .store(self.table.version().await?, Ordering::Relaxed);
        // The Topic vectors went with the table; each Topic's embedding adds it back.
        let mut scorer = self
            .topic_scorer
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if scorer.is_some() {
            *scorer = Some(Default::default());
        }
        Ok(())
    }

    /// Deletes the index without opening it, so it also works on a damaged one.
    ///
    /// The directory is renamed first. An interruption therefore leaves either the whole
    /// index or none, never a partial one that can no longer be opened. Files that remain
    /// after the rename are removed by the next deletion or writable open.
    /// Silently succeeds if there is no index.
    pub fn delete_index_directory(
        location: &LibraryLocation,
        _lock: &FileLock,
    ) -> std::io::Result<()> {
        let index = crate::library::index_path(location);
        let retired = crate::library::retired_index_path(location);
        remove_index(&retired)?;
        match std::fs::rename(&index, &retired) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            result => result?,
        }
        super::super::BuildStage::clear(location);
        if let Err(error) = remove_index(&retired) {
            log::warn!("EmbeddingsDb: files of a deleted index remain: {error}");
        }
        Ok(())
    }

    /// Creates scalar indexes when absent, idempotently: BTree on `id` (id-set retrieval) and
    /// `published_at` (ordered reads); Bitmap on low-cardinality state and kind columns
    /// `is_unread`/`color`/`kind`/`is_pinned` (Favorites)/`is_trashed`/`is_saved` so state filters and counts are index-driven rather
    /// than full scans. Intended to run after recovery has populated the rows, so indexes train
    /// over real data.
    pub(crate) async fn create_missing_indexes(&self) -> Result<(), EmbeddingsError> {
        let indexed: HashSet<String> = self
            .table
            .list_indices()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?
            .into_iter()
            .flat_map(|idx| idx.columns)
            .collect();

        for col in ["id", "published_at"] {
            if indexed.contains(col) {
                continue;
            }
            self.validate_ownership()?;
            self.table
                .create_index(&[col], lancedb::index::Index::BTree(Default::default()))
                .execute()
                .await
                .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;
            log::info!("EmbeddingsDb: created BTree index on `{col}`");
        }

        // Bitmap indexes serve the state id-sets, sidebar counts, and Saved membership.
        for col in [
            "is_unread",
            FAVORITE_COLUMN,
            "is_trashed",
            "is_saved",
            "color",
            "kind",
        ] {
            if indexed.contains(col) {
                continue;
            }
            self.validate_ownership()?;
            self.table
                .create_index(&[col], lancedb::index::Index::Bitmap(Default::default()))
                .execute()
                .await
                .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;
            log::info!("EmbeddingsDb: created Bitmap index on `{col}`");
        }
        for col in ["tags", "feeds", "topics"] {
            if indexed.contains(col) {
                continue;
            }
            self.validate_ownership()?;
            let created = self
                .table
                .create_index(&[col], lancedb::index::Index::LabelList(Default::default()))
                .execute()
                .await;
            match created {
                Ok(()) => log::info!("EmbeddingsDb: created LabelList index on `{col}`"),
                // Feed and Topic queries still work without it, by scanning; the next
                // run retries.
                Err(error) if col != "tags" => {
                    log::warn!("EmbeddingsDb: LabelList index on `{col}` failed: {error}")
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    /// Refreshes this handle to the latest committed table version, so reads see writes
    /// made by another connection (e.g. the embedding service). LanceDB table handles are
    /// pinned to the version they opened at until checked out.
    pub(crate) async fn reload(&self) -> Result<(), EmbeddingsError> {
        self.table
            .checkout_latest()
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))
    }

    /// Runs `read` on the latest saved version. If it fails and another version was saved
    /// meanwhile, runs it once more from the latest one, because compaction may have deleted
    /// the files that it was using. Any other failure is the index's own.
    ///
    /// `read` must build its whole result from the handle it is given, so that the second
    /// run keeps nothing from the first.
    pub async fn read_latest<'a, T, E: From<EmbeddingsError>, F: Future<Output = Result<T, E>>>(
        &'a self,
        read: impl Fn(&'a Self) -> F,
    ) -> Result<T, E> {
        self.reload().await?;
        // A clone may move the shared handle on before the read starts. The read then uses a
        // later version than this one, and at worst is repeated without need.
        let started = self.version().await?;
        let error = match read(self).await {
            Ok(result) => return Ok(result),
            Err(error) => error,
        };
        let latest = async {
            self.reload().await?;
            self.version().await
        };
        match latest.await {
            Ok(latest) if latest != started => {
                log::info!(
                    "library index: a read of version {started} failed; reading again from {latest}"
                );
                read(self).await
            }
            Ok(_) => Err(error),
            Err(reload) => {
                log::warn!("library index: the latest version could not be opened: {reload}");
                Err(error)
            }
        }
    }

    async fn version(&self) -> Result<u64, EmbeddingsError> {
        Ok(self.table.version().await?)
    }

    /// Runs scheduled compaction and reports failures without interrupting the caller's work.
    pub(crate) async fn compact_and_report(&self, start: &str, failure: &str) {
        log::info!("{start}");
        if let Err(error) = self.compact().await {
            log::error!("{failure}: {error}");
        }
    }

    /// Compacts small fragment files and deletes the versions from before the previous
    /// compaction, or from before the index was opened.
    ///
    /// The files that this compaction replaces stay until the next one, so a read that is
    /// using them finishes, here or in another process. Versions are selected by number:
    /// their age says when they were created, not when they stopped being the latest.
    ///
    /// Call this after bulk ingestion to keep the on-disk layout tidy and
    /// prevent Lance's auto-cleanup from blocking the next write.
    pub(crate) async fn compact(&self) -> Result<(), EmbeddingsError> {
        use lance::dataset::cleanup::CleanupPolicy;
        use lancedb::table::optimize::{CompactionOptions, OptimizeAction};

        log::info!("EmbeddingsDb::compact: compacting fragments");
        self.validate_ownership()?;
        self.table
            .optimize(OptimizeAction::Compact {
                options: CompactionOptions::default(),
                remap_options: None,
            })
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;

        let keep_from = self.keep_from.load(Ordering::Relaxed);
        log::info!("EmbeddingsDb::compact: pruning versions before {keep_from}");
        self.validate_ownership()?;
        let compacted = rows::snapshot(&self.table).await?;
        compacted
            .cleanup_with_policy(CleanupPolicy {
                before_version: Some(keep_from),
                delete_unverified: true,
                error_if_tagged_old_versions: false,
                ..Default::default()
            })
            .await
            .map_err(|e| EmbeddingsError::LanceDb(e.to_string()))?;
        self.keep_from
            .store(compacted.version().version, Ordering::Relaxed);

        log::info!("EmbeddingsDb::compact: done");

        // Moves this handle and its clones, including the app's, to the compacted version, so
        // a read that does not refresh first also starts on a version that the next compaction
        // keeps.
        self.reload().await?;
        log::info!("EmbeddingsDb::compact: read handle reloaded to compacted version");
        Ok(())
    }
}

/// Removes an index directory, or a file standing in its place.
fn remove_index(path: &Path) -> std::io::Result<()> {
    let removed = match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(error) => Err(error),
    };
    match removed {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
