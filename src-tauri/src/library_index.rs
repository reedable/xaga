//! The app's access to the library index, and why it cannot be used.
//! See docs/architecture/runtime/index_access.md.

use std::collections::{HashMap, HashSet};

use tauri::{Manager, State};
use xaga_core::embeddings::{BuildStage, EmbeddingsDb, EmbeddingsError, IndexBuild};
use xaga_core::library::reading_history::HistoryPeriod;
use xaga_core::persistence::feeds::{FeedCounts, FeedStateIds, read_feed_counts};
use xaga_core::query::history::list_unread_ids;
use xaga_core::query::topics::{TopicCounts, topic_counts};

use crate::AppState;
use crate::commands::index_rebuild::RebuildState;
use crate::commands::library::UpgradeState;
use crate::error::AppError;
use crate::events::{self, AppEvent};

/// Whether the index can be read. The search model has its own status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum IndexStatus {
    /// **Index documents** is off.
    Off,
    /// The index is not open yet.
    Preparing,
    /// No index exists, and none can be built without the search model or write access.
    NotBuilt,
    Ready {
        missing: MissingPart,
    },
    /// An index exists but could not be opened.
    Failed,
}

/// What a first build or a full rebuild still has to add.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub(crate) enum MissingPart {
    Nothing,
    /// Lists and counts are incomplete, and so is everything that needs vectors.
    Rows,
    /// Text Search, related items, and Topic membership are incomplete.
    Vectors,
}

/// Why there is no index handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClosedIndex {
    Preparing,
    NotBuilt,
    Failed,
}

/// The open index, or why it is not open.
pub(crate) type IndexHandle = Result<EmbeddingsDb, ClosedIndex>;

impl From<&EmbeddingsError> for ClosedIndex {
    fn from(error: &EmbeddingsError) -> Self {
        match error {
            EmbeddingsError::Io(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Self::NotBuilt
            }
            _ => Self::Failed,
        }
    }
}

/// The open index. While it is held, indexing cannot be turned off and a rebuild cannot
/// delete the index.
pub(crate) struct IndexRead<'a> {
    db: EmbeddingsDb,
    _reads: tokio::sync::RwLockReadGuard<'a, ()>,
}

impl IndexRead<'_> {
    /// Runs a command's whole read on the latest saved version, and once more if that
    /// version was replaced; see [`EmbeddingsDb::read_latest`].
    pub(crate) async fn read<'a, T, F: Future<Output = Result<T, AppError>>>(
        &'a self,
        read: impl Fn(&'a EmbeddingsDb) -> F,
    ) -> Result<T, AppError> {
        self.db.read_latest(read).await
    }
}

impl IndexStatus {
    /// Whether the index has a row for every article, so that one it lacks is absent.
    fn has_every_row(self) -> bool {
        matches!(
            self,
            Self::Ready {
                missing: MissingPart::Nothing | MissingPart::Vectors
            }
        )
    }
}

impl AppState {
    pub(crate) fn index_status(&self) -> IndexStatus {
        if !self.document_indexing() {
            return IndexStatus::Off;
        }
        let rebuild = *self.index_rebuild.read().unwrap();
        if rebuild == RebuildState::Preparing
            || matches!(
                *self.library_upgrade.lock().unwrap(),
                UpgradeState::Running { .. }
            )
        {
            return IndexStatus::Preparing;
        }
        match &*self.embeddings_read.lock().unwrap() {
            Ok(_) => IndexStatus::Ready {
                missing: match (rebuild, *self.waiting_build.read().unwrap()) {
                    // A build that ended early may lack either part.
                    (RebuildState::Rows { .. } | RebuildState::Failed, _)
                    | (_, Some(BuildStage::Rows)) => MissingPart::Rows,
                    (RebuildState::Vectors { .. }, _) | (_, Some(BuildStage::Vectors)) => {
                        MissingPart::Vectors
                    }
                    _ => MissingPart::Nothing,
                },
            },
            Err(ClosedIndex::Preparing) => IndexStatus::Preparing,
            Err(ClosedIndex::NotBuilt) => IndexStatus::NotBuilt,
            Err(ClosedIndex::Failed) => IndexStatus::Failed,
        }
    }

    /// The only way a command reads the index. Checks the indexing setting, the library
    /// upgrade, and the index status. [`IndexRead::read`] then reads it.
    pub(crate) async fn open_index(&self) -> Result<IndexRead<'_>, AppError> {
        let reads = self.require_document_indexing().await?;
        let db = match self.index_status() {
            IndexStatus::Off => return Err(AppError::IndexingDisabled),
            IndexStatus::Preparing => return Err(AppError::IndexPreparing),
            IndexStatus::NotBuilt => return Err(AppError::IndexNotBuilt),
            IndexStatus::Failed => return Err(AppError::IndexUnavailable),
            // An upgrade can detach the handle after the status is read.
            IndexStatus::Ready { .. } => self
                .embeddings_read
                .lock()
                .unwrap()
                .clone()
                .map_err(|_| AppError::IndexPreparing)?,
        };
        Ok(IndexRead { db, _reads: reads })
    }

    /// Like [`Self::open_index`], for a command that also works without the index.
    /// `None` when the index cannot be used; a read that fails is still an error.
    pub(crate) async fn open_index_if_ready(&self) -> Result<Option<IndexRead<'_>>, AppError> {
        match self.open_index().await {
            Ok(index) => Ok(Some(index)),
            Err(
                AppError::IndexingDisabled
                | AppError::IndexPreparing
                | AppError::IndexNotBuilt
                | AppError::IndexUnavailable,
            ) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Opens the index for reading while no embedding service can. `waits_for_model` is
    /// whether this window would otherwise finish an unfinished build.
    pub(crate) async fn open_index_reader(&self, waits_for_model: bool) {
        let location = self.library_location();
        let opened = EmbeddingsDb::open_readonly(&location).await;
        let build = match &opened {
            Ok(db) if waits_for_model => IndexBuild::find_unfinished(&location, db)
                .await
                .inspect_err(|error| log::warn!("library index: unfinished build: {error}"))
                .ok()
                .flatten(),
            _ => None,
        };
        *self.waiting_build.write().unwrap() = build.map(|build| build.stage());
        *self.embeddings_read.lock().unwrap() = to_handle(opened);
    }

    /// Gives commands the embedding service's index.
    pub(crate) fn install_service_index(&self, db: EmbeddingsDb) {
        *self.waiting_build.write().unwrap() = None;
        *self.embeddings_read.lock().unwrap() = Ok(db);
    }

    /// Drops the handle because the index is about to be opened again, or turned off.
    pub(crate) fn close_index(&self) {
        *self.embeddings_read.lock().unwrap() = Err(ClosedIndex::Preparing);
    }
}

/// Logs why an index could not be opened.
pub(crate) fn to_handle(opened: Result<EmbeddingsDb, EmbeddingsError>) -> IndexHandle {
    opened.map_err(|error| {
        let reason = ClosedIndex::from(&error);
        match reason {
            ClosedIndex::NotBuilt => log::info!("library index: none exists"),
            _ => log::error!("library index: could not be opened: {error}"),
        }
        reason
    })
}

/// Sends the status to the UI if it changed since it was last sent.
pub(crate) fn publish_status(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    // Held while sending, so that two changes cannot arrive in the wrong order.
    let mut published = state.published_index_status.lock().unwrap();
    let status = state.index_status();
    if *published != Some(status) {
        *published = Some(status);
        events::emit_app(app, AppEvent::IndexStatusChanged(status));
    }
}

#[tauri::command]
pub(crate) fn get_index_status(state: State<'_, AppState>) -> IndexStatus {
    state.index_status()
}

/// The article IDs a Feed write joins with its Atom entries, and the bookmarked ones.
/// A Feed can be saved without them, so a failed read leaves its counts unknown.
pub(crate) async fn read_feed_write_ids(state: &AppState) -> (FeedStateIds, HashSet<String>) {
    let read = async {
        let Some(index) = state.open_index_if_ready().await? else {
            return Ok(None);
        };
        let ids = index.read(|db| async {
            Ok((
                read_feed_state_ids(db).await?,
                db.get_bookmarked_ids().await?,
            ))
        });
        ids.await.map(Some)
    };
    let ids = read.await.unwrap_or_else(|error: AppError| {
        log::error!("library index: Feed counts could not be read: {error}");
        None
    });
    ids.unwrap_or_else(|| {
        let ids = FeedStateIds {
            unknown: true,
            ..Default::default()
        };
        (ids, Default::default())
    })
}

/// The counts that the list of Feeds shows. The Feed files name the Feeds, so a failed
/// read leaves the counts unknown instead of failing the list.
pub(crate) async fn read_feed_list_counts(state: &AppState) -> FeedCounts {
    let read = async {
        match state.open_index_if_ready().await? {
            Some(index) => {
                index
                    .read(|db| async { Ok(read_feed_counts(db).await?) })
                    .await
            }
            None => Ok(FeedCounts::Unknown),
        }
    };
    read.await.unwrap_or_else(|error: AppError| {
        log::error!("library index: Feed counts could not be read: {error}");
        FeedCounts::Unknown
    })
}

/// The counts of each Topic, or `None` when the index cannot be used or the read fails.
/// The Topic files name the Topics, so the list does not need the counts.
pub(crate) async fn read_topic_counts(state: &AppState) -> Option<HashMap<String, TopicCounts>> {
    let read = async {
        match state.open_index_if_ready().await? {
            Some(index) => {
                index
                    .read(|db| async { Ok(Some(topic_counts(db).await?)) })
                    .await
            }
            None => Ok(None),
        }
    };
    read.await.unwrap_or_else(|error: AppError| {
        log::error!("library index: Topic counts could not be read: {error}");
        None
    })
}

/// The IDs of the unread articles visited in a period, which spare a History list the
/// other files. `None` when the index cannot name them all, so the list reads every file.
pub(crate) async fn read_unread_history_ids(
    state: &AppState,
    period: HistoryPeriod,
    as_of: &str,
) -> Option<HashSet<String>> {
    let read = async {
        match state.open_index_if_ready().await? {
            Some(index) if state.index_status().has_every_row() => {
                let library = state.library_path();
                let ids = index.read(|db| async {
                    list_unread_ids(&library, db, period, as_of)
                        .await
                        .map_err(|error| AppError::Message(error.to_string()))
                });
                ids.await.map(Some)
            }
            _ => Ok(None),
        }
    };
    read.await.unwrap_or_else(|error: AppError| {
        log::error!("library index: unread History could not be read: {error}");
        None
    })
}

/// The unread and Saved article IDs that a Feed's counts join with its Atom entries.
pub(crate) async fn read_feed_state_ids(index: &EmbeddingsDb) -> Result<FeedStateIds, AppError> {
    let (unread, saved) = tokio::try_join!(index.unread_ids(), index.saved_ids())?;
    Ok(FeedStateIds {
        unread,
        saved,
        unknown: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use xaga_core::embeddings::EmbeddingService;
    use xaga_core::library::{self, LibraryLocation};
    use xaga_core::library_writer::LibraryWriter;

    fn fixture() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let state = crate::test_app_state::test_state(dir.path().to_path_buf());
        (dir, state)
    }

    async fn create_index(library: &std::path::Path) {
        let lock = library::acquire_lock(&LibraryLocation::local(library)).unwrap();
        EmbeddingsDb::open_writer(&LibraryLocation::local(library), &lock)
            .await
            .unwrap();
    }

    fn save_entry(library: &std::path::Path, id: &str) {
        let path = library::entry_path(library, id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!("---\nid: \"{id}\"\nsource: https://a.example/{id}\ntitle: A\n---\n");
        std::fs::write(path, text).unwrap();
    }

    const READY: IndexStatus = IndexStatus::Ready {
        missing: MissingPart::Nothing,
    };

    async fn read_nothing(state: &AppState) -> Result<(), AppError> {
        state.open_index().await?.read(|_| async { Ok(()) }).await
    }

    async fn error_code(state: &AppState) -> &'static str {
        read_nothing(state).await.expect_err("no index").code()
    }

    #[tokio::test]
    async fn each_status_has_its_own_error_and_opens_nothing() {
        let (dir, state) = fixture();
        assert_eq!(state.index_status(), IndexStatus::Preparing);
        assert_eq!(error_code(&state).await, "index:preparing");

        state.open_index_reader(false).await;
        assert_eq!(state.index_status(), IndexStatus::NotBuilt);
        assert_eq!(error_code(&state).await, "index:not-built");
        assert!(!library::index_path(&LibraryLocation::local(dir.path())).exists());
        assert!(state.open_index_if_ready().await.unwrap().is_none());

        let index = library::index_path(&LibraryLocation::local(dir.path()));
        std::fs::create_dir_all(index.parent().unwrap()).unwrap();
        std::fs::write(&index, "damaged").unwrap();
        state.open_index_reader(false).await;
        assert_eq!(state.index_status(), IndexStatus::Failed);
        assert_eq!(error_code(&state).await, "index:unavailable");
        assert_eq!(std::fs::read_to_string(&index).unwrap(), "damaged");

        // A directory without the table holds no index either.
        std::fs::remove_file(&index).unwrap();
        std::fs::create_dir(&index).unwrap();
        state.open_index_reader(false).await;
        assert_eq!(state.index_status(), IndexStatus::NotBuilt);

        create_index(dir.path()).await;
        state.open_index_reader(false).await;
        assert_eq!(state.index_status(), READY);
        assert!(state.open_index().await.is_ok());

        *state.library_upgrade.lock().unwrap() = UpgradeState::Running { progress: None };
        assert_eq!(state.index_status(), IndexStatus::Preparing);
        assert_eq!(error_code(&state).await, "index:preparing");
        *state.library_upgrade.lock().unwrap() = Default::default();

        state.library.write().unwrap().document_indexing = false;
        assert_eq!(state.index_status(), IndexStatus::Off);
        assert_eq!(error_code(&state).await, "library:indexing-disabled");
    }

    #[tokio::test]
    async fn an_unfinished_build_names_the_missing_part() {
        let (dir, state) = fixture();
        create_index(dir.path()).await;
        state.open_index_reader(true).await;
        assert_eq!(state.index_status(), READY, "an empty library is complete");
        for (rebuild, missing) in [
            (RebuildState::Rows { done: 1, total: 2 }, MissingPart::Rows),
            (
                RebuildState::Vectors { done: 1, total: 2 },
                MissingPart::Vectors,
            ),
            (RebuildState::Failed, MissingPart::Rows),
            (RebuildState::Idle, MissingPart::Nothing),
        ] {
            *state.index_rebuild.write().unwrap() = rebuild;
            assert_eq!(state.index_status(), IndexStatus::Ready { missing });
        }
        *state.index_rebuild.write().unwrap() = RebuildState::Preparing;
        assert_eq!(state.index_status(), IndexStatus::Preparing);
        *state.index_rebuild.write().unwrap() = RebuildState::Idle;

        // Quit before the first row was added, then started without the search model.
        save_entry(dir.path(), "abcdef123456");
        state.open_index_reader(true).await;
        let missing = MissingPart::Rows;
        assert_eq!(state.index_status(), IndexStatus::Ready { missing });
        assert!(state.open_index().await.is_ok());
    }

    #[tokio::test]
    async fn a_failed_read_keeps_its_own_error_and_the_status() {
        let (dir, state) = fixture();
        create_index(dir.path()).await;
        state.open_index_reader(false).await;
        std::fs::remove_dir_all(library::index_path(&LibraryLocation::local(dir.path()))).unwrap();
        for _ in 0..2 {
            assert!(!error_code(&state).await.starts_with("index:"));
            assert_eq!(state.index_status(), READY);
        }
        assert!(read_nothing(&state).await.is_err());
        let (ids, _) = read_feed_write_ids(&state).await;
        assert!(ids.unknown, "a Feed can still be saved");
        assert!(matches!(
            read_feed_list_counts(&state).await,
            FeedCounts::Unknown
        ));
        assert!(read_topic_counts(&state).await.is_none());
    }

    /// Saves a change through a connection of its own, as another Xaga process does.
    async fn save_change(library: &std::path::Path, id: &str) {
        let lock = library::acquire_lock(&LibraryLocation::local(library)).unwrap();
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(library), &lock)
            .await
            .unwrap();
        let topic = xaga_core::types::Topic {
            id: id.into(),
            title: id.into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: None,
            summary: None,
            threshold: None,
            is_favorite: false,
            entry_count: 0,
            unread_count: 0,
            saved_count: 0,
            count_pending: false,
            members: vec![],
        };
        xaga_core::embeddings::upsert_topic_row(&topic, &db)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_read_runs_once_more_only_if_the_index_changed_during_it() {
        let (dir, state) = fixture();
        create_index(dir.path()).await;
        state.open_index_reader(false).await;
        for (changes, failures, runs) in [(1, 1, 2), (2, 2, 2), (0, 1, 1)] {
            let count = std::sync::atomic::AtomicUsize::new(0);
            let index = state.open_index().await.unwrap();
            let read = |_| async {
                let run = count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if run < changes {
                    save_change(dir.path(), &format!("{changes}-{run}")).await;
                }
                match run < failures {
                    true => Err(AppError::Message(format!("run {run}"))),
                    false => Ok(run),
                }
            };
            let result = index.read(read).await;
            assert_eq!(count.load(std::sync::atomic::Ordering::Relaxed), runs);
            match result {
                Ok(run) => assert_eq!((run, failures), (1, 1)),
                Err(error) => assert_eq!(error.to_string(), format!("run {}", runs - 1)),
            }
        }
    }

    #[tokio::test]
    async fn feed_counts_are_unknown_without_an_index() {
        let (dir, state) = fixture();
        assert!(read_feed_write_ids(&state).await.0.unknown);
        assert!(matches!(
            read_feed_list_counts(&state).await,
            FeedCounts::Unknown
        ));
        assert!(read_topic_counts(&state).await.is_none());
        create_index(dir.path()).await;
        state.open_index_reader(false).await;
        assert!(!read_feed_write_ids(&state).await.0.unknown);
        assert!(matches!(
            read_feed_list_counts(&state).await,
            FeedCounts::Indexed(_)
        ));
        assert!(read_topic_counts(&state).await.is_some());
    }

    #[tokio::test]
    async fn unread_history_needs_an_index_with_every_row() {
        let (dir, state) = fixture();
        let period = HistoryPeriod::Today;
        let read = async || {
            read_unread_history_ids(&state, period, "2026-01-01T00:00:00Z")
                .await
                .is_some()
        };
        assert!(!read().await, "the index is preparing");
        create_index(dir.path()).await;
        state.open_index_reader(false).await;
        assert!(read().await);
        for (rebuild, complete) in [
            (RebuildState::Rows { done: 1, total: 2 }, false),
            (RebuildState::Failed, false),
            (RebuildState::Vectors { done: 1, total: 2 }, true),
            (RebuildState::Idle, true),
        ] {
            *state.index_rebuild.write().unwrap() = rebuild;
            assert_eq!(read().await, complete, "{rebuild:?}");
        }
        state.library.write().unwrap().document_indexing = false;
        assert!(!read().await, "indexing is off");
        state.library.write().unwrap().document_indexing = true;
        std::fs::remove_dir_all(library::index_path(&LibraryLocation::local(dir.path()))).unwrap();
        assert!(!read().await, "the read fails");
    }

    #[tokio::test]
    #[ignore = "requires the installed embedding model"]
    async fn a_read_only_window_sees_what_another_process_saves() {
        let (dir, state) = fixture();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let model = xaga_core::embeddings::load_default_embedder()
            .await
            .unwrap();
        let service = EmbeddingService::start_with_model(writer.clone(), model)
            .await
            .unwrap();
        // Its own connection, as in another process.
        state.open_index_reader(false).await;
        for (id, count) in [("abcdef123456", 1), ("abcdef123457", 2)] {
            save_entry(dir.path(), id);
            assert!(service.recover(dir.path().into()).await);
            let index = state.open_index().await.unwrap();
            assert_eq!(
                index
                    .read(|db| async { Ok(db.all_entities_counts().await?.entry_count) })
                    .await
                    .unwrap(),
                count
            );
        }
        service.shutdown().await;
        writer.shutdown().await;
    }
}
