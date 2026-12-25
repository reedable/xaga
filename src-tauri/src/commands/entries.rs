use tauri::State;
use xaga_core::embeddings::{EntityRef, INDEX_BATCH_SIZE, Message, StatePatch, Tier};
use xaga_core::library_writer::Tier as WriteTier;
use xaga_core::persistence::entries;
use xaga_core::query::entities;
use xaga_core::types::{Entry, Kind, ListEntity};

use super::parse_entity_filter;
use crate::error::AppError;
use crate::{AppState, EmbeddingStartupState};

#[derive(serde::Serialize)]
pub(crate) struct ReadEntryResult {
    #[serde(flatten)]
    entry: Entry,
    is_trashed: bool,
}

#[tauri::command]
pub(crate) async fn read_entry(
    id: String,
    state: State<'_, AppState>,
) -> Result<ReadEntryResult, AppError> {
    use xaga_core::persistence::entries::EntryError;
    let library = state.library_path();
    let (entry, is_trashed) =
        match xaga_core::persistence::articles::read_trashed_article(&library, &id).await {
            Ok(article) => (article.meta, true),
            Err(EntryError::NotFound) => (
                xaga_core::persistence::entries::read_entry_with_writer(
                    &library,
                    &id,
                    state.writer().as_ref(),
                )
                .await?,
                false,
            ),
            Err(error) => return Err(error.into()),
        };
    Ok(ReadEntryResult { entry, is_trashed })
}

#[tauri::command]
pub async fn mark_entry_read(
    id: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<Entry, AppError> {
    let writer = crate::commands::require_writer(&state)?;
    let entry = writer
        .set_entry_unread(WriteTier::Interactive, id.clone(), false)
        .await
        .map_err(AppError::from)?;
    if !state.document_indexing() {
        crate::events::emit_domain(
            &app,
            xaga_core::events::DomainEvent::UnreadChanged(vec![entry.clone()]),
        );
        return Ok(entry);
    }
    state.enqueue(
        Tier::Interactive,
        Message::SyncState {
            entity: EntityRef::new(id, Kind::Entry),
            state: StatePatch {
                is_unread: Some(false),
                ..Default::default()
            },
        },
    );
    Ok(entry)
}

/// File writes in progress at once. The writer serves Interactive operations in
/// submission order, so this bounds how long another change waits behind them.
const MARK_READ_WRITES: usize = 8;

/// An Entry that [`mark_entries_read`] could not mark, and why.
#[derive(serde::Serialize)]
pub struct EntryFailure {
    id: String,
    error: AppError,
}

#[tauri::command]
pub async fn mark_entries_read(
    ids: Vec<String>,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<Vec<EntryFailure>, AppError> {
    mark_read(ids, &state, |entry| {
        crate::events::emit_domain(
            &app,
            xaga_core::events::DomainEvent::UnreadChanged(vec![entry]),
        )
    })
    .await
}

/// Saves every Entry, then syncs the index one batch at a time. Saving does not
/// wait for the index, and the index queue holds at most one of these batches.
/// `publish` announces saved Entries when document indexing is off.
async fn mark_read(
    ids: Vec<String>,
    state: &AppState,
    publish: impl Fn(Entry),
) -> Result<Vec<EntryFailure>, AppError> {
    let writer = crate::commands::require_writer(state)?;
    let (batches, saved) = flume::unbounded::<Vec<String>>();
    let save = async move {
        let _deferral = writer.defer_shutdown().await;
        let mut failures = Vec::new();
        let mut batch = Vec::new();
        let mut remaining = ids.into_iter();
        let mut writes = tokio::task::JoinSet::new();
        loop {
            while writes.len() < MARK_READ_WRITES {
                let Some(id) = remaining.next() else { break };
                let writer = writer.clone();
                writes.spawn(async move {
                    let result = writer
                        .set_entry_unread(WriteTier::Interactive, id.clone(), false)
                        .await;
                    (id, result)
                });
            }
            let Some(write) = writes.join_next().await else {
                break;
            };
            match write {
                Ok((id, Ok(entry))) => {
                    if !state.document_indexing() {
                        publish(entry);
                        continue;
                    }
                    batch.push(id);
                    if batch.len() == INDEX_BATCH_SIZE {
                        let _ = batches.send(std::mem::take(&mut batch));
                    }
                }
                Ok((id, Err(error))) => failures.push(EntryFailure {
                    id,
                    error: error.into(),
                }),
                Err(error) => log::error!("mark read task failed: {error}"),
            }
        }
        if !batch.is_empty() {
            let _ = batches.send(batch);
        }
        failures
    };
    let index = async {
        while let Ok(ids) = saved.recv_async().await {
            state.sync_saved_states(ids).await;
        }
    };
    let (failures, ()) = tokio::join!(save, index);
    Ok(failures)
}

#[tauri::command]
pub async fn mark_entry_unread(
    id: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<Entry, AppError> {
    let writer = crate::commands::require_writer(&state)?;
    let entry = writer
        .set_entry_unread(WriteTier::Interactive, id.clone(), true)
        .await
        .map_err(AppError::from)?;
    if !state.document_indexing() {
        crate::events::emit_domain(
            &app,
            xaga_core::events::DomainEvent::UnreadChanged(vec![entry.clone()]),
        );
        return Ok(entry);
    }
    state.enqueue(
        Tier::Interactive,
        Message::SyncState {
            entity: EntityRef::new(id, Kind::Entry),
            state: StatePatch {
                is_unread: Some(true),
                ..Default::default()
            },
        },
    );
    Ok(entry)
}

#[tauri::command]
pub fn embedding_startup_state(state: State<'_, AppState>) -> crate::EmbeddingStartupStatus {
    state.embedding_startup_state.read().unwrap().clone()
}

#[tauri::command]
pub(crate) async fn request_model_download(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let _indexing = state.require_document_indexing().await?;
    admit_model_download(&state)?;
    crate::startup::emit_embedding_startup(&app, EmbeddingStartupState::Downloading);
    state.model_download_requested.notify_one();
    Ok(())
}

fn admit_model_download(state: &AppState) -> Result<(), AppError> {
    let mut startup = state.embedding_startup_state.write().unwrap();
    if state
        .shutdown_started
        .load(std::sync::atomic::Ordering::SeqCst)
        || !matches!(
            startup.state,
            EmbeddingStartupState::Missing
                | EmbeddingStartupState::DownloadFailed
                | EmbeddingStartupState::DownloadBusy
        )
    {
        return Err(AppError::Message(
            "model download is not available in this state".into(),
        ));
    }
    *startup = EmbeddingStartupState::Downloading.into();
    Ok(())
}

#[cfg(test)]
mod model_download_tests {
    use super::*;

    #[test]
    fn download_requires_a_pending_choice_and_only_one_request_is_admitted() {
        let directory = tempfile::tempdir().unwrap();
        let state = crate::test_app_state::test_state(directory.path().to_path_buf());
        for unavailable in [
            EmbeddingStartupState::AwaitingLibraryChoice,
            EmbeddingStartupState::Loading,
            EmbeddingStartupState::Available,
            EmbeddingStartupState::InvalidRemoved,
        ] {
            *state.embedding_startup_state.write().unwrap() = unavailable.into();
            assert!(admit_model_download(&state).is_err());
        }
        for retryable in [
            EmbeddingStartupState::Missing,
            EmbeddingStartupState::DownloadFailed,
            EmbeddingStartupState::DownloadBusy,
        ] {
            *state.embedding_startup_state.write().unwrap() = retryable.into();
            admit_model_download(&state).unwrap();
            assert!(admit_model_download(&state).is_err());
            assert_eq!(
                state.embedding_startup_state.read().unwrap().state,
                EmbeddingStartupState::Downloading
            );
        }
    }
}

#[tauri::command]
pub async fn get_all_entities_counts(
    state: State<'_, AppState>,
) -> Result<Option<xaga_core::embeddings::AllEntitiesCounts>, AppError> {
    let _indexing = state.require_document_indexing().await?;
    crate::ensure_library_reads_available(&state)?;
    let db = state.embeddings_read.lock().unwrap().clone();
    let Some(db) = db else {
        return Ok(None);
    };
    db.reload().await.map_err(AppError::from)?;
    db.all_entities_counts()
        .await
        .map(Some)
        .map_err(AppError::from)
}

#[tauri::command]
pub async fn list_all_entities(
    entity_filter: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<ListEntity>, AppError> {
    let data_dir = state.library_path();
    let entity_filter = parse_entity_filter(entity_filter)?;

    let indexing = state.indexing_reads.read().await;
    if !state.document_indexing() {
        drop(indexing);
        return Ok(entities::list_entities_from_files(
            &data_dir,
            entity_filter,
            state.writer().as_ref(),
        )
        .await);
    }
    entities::list_all_entities(&data_dir, entity_filter)
        .await
        .map_err(AppError::from)
}

#[tauri::command]
pub async fn set_entry_favorite(
    id: String,
    favorited: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Entry, AppError> {
    // Read before committing so a missing article cannot report a failed mutation
    // after successfully creating a favorite. Generic set_favorite also permits unresolved references.
    let mut entry =
        entries::read_entry_with_writer(&state.library_path(), &id, state.writer().as_ref())
            .await?;
    super::favorites::set_favorite(
        xaga_core::favorites::FavoriteTarget::Entry { id },
        favorited,
        None,
        app.clone(),
        state,
    )
    .await?;
    entry.is_favorite = favorited;
    crate::events::emit_domain(
        &app,
        xaga_core::events::DomainEvent::EntryFavoriteChanged(entry.clone()),
    );
    Ok(entry)
}

#[tauri::command]
pub async fn list_favorite_entries(state: State<'_, AppState>) -> Result<Vec<Entry>, AppError> {
    let dir = state.library_path();
    let favorites = xaga_core::favorites::Favorites::read(&dir).await?;
    favorites.list_entries(&dir).await.map_err(AppError::from)
}

/// A source-file read for article scopes; unlike read_article, this does not mark read.
#[tauri::command]
pub async fn read_article_scope(
    id: String,
    state: State<'_, AppState>,
) -> Result<xaga_core::types::Article, AppError> {
    use xaga_core::persistence::{articles, entries::EntryError};
    let library = state.library_path();
    match articles::read_trashed_article(&library, &id).await {
        Ok(article) => return Ok(article),
        Err(EntryError::NotFound) => {}
        Err(error) => return Err(error.into()),
    }
    xaga_core::persistence::articles::read_article_with_writer(
        &state.library_path(),
        &id,
        state.writer().as_ref(),
    )
    .await
    .map_err(AppError::from)
}

/// The usable author names the saved feeds hold for an article, for the Reader byline.
#[tauri::command]
pub async fn read_article_authors(
    id: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, AppError> {
    Ok(xaga_core::persistence::feeds::read_entry_authors(
        &state.library_path(),
        &id,
        state.writer().as_ref(),
    )
    .await)
}

#[cfg(test)]
mod mark_read_tests {
    use std::sync::Mutex;

    use super::*;

    fn seed(library: &std::path::Path, id: &str) {
        let path = xaga_core::library::entry_path(library, id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            "---\nsource: https://example.org/a\ntitle: Saved\nis_unread: true\n---\n\nBody\n",
        )
        .unwrap();
    }

    fn saved(library: &std::path::Path, id: &str) -> String {
        std::fs::read_to_string(xaga_core::library::entry_path(library, id)).unwrap()
    }

    fn writable_state(library: &std::path::Path) -> AppState {
        let state = crate::test_app_state::test_state(library.into());
        let mut handle = state.library.write().unwrap();
        handle.document_indexing = false;
        handle.writer = Some(xaga_core::library_writer::LibraryWriter::start(
            library.into(),
            xaga_core::library::acquire_lock(library).unwrap(),
        ));
        drop(handle);
        state
    }

    #[tokio::test]
    async fn one_failed_entry_is_reported_without_discarding_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let ids: Vec<String> = (0..40).map(|i| format!("entry-{i}")).collect();
        for id in &ids {
            seed(dir.path(), id);
        }
        let state = writable_state(dir.path());
        let mut requested = ids.clone();
        requested.insert(20, "missing".into());
        requested.insert(30, "../outside".into());
        let published = Mutex::new(Vec::new());

        let failures = mark_read(requested, &state, |entry| {
            published.lock().unwrap().push(entry)
        })
        .await
        .unwrap();

        let mut failed: Vec<_> = failures
            .iter()
            .map(|failure| (failure.id.as_str(), failure.error.code()))
            .collect();
        failed.sort();
        assert_eq!(
            failed,
            [
                ("../outside", "entry:invalid-id"),
                ("missing", "entry:not-found")
            ]
        );
        let published = published.into_inner().unwrap();
        assert_eq!(published.len(), ids.len());
        assert!(published.iter().all(|entry| !entry.is_unread));
        for id in &ids {
            assert!(!saved(dir.path(), id).contains("is_unread"));
        }
    }

    #[tokio::test]
    async fn shutdown_saves_the_rest_of_a_started_operation() {
        let dir = tempfile::tempdir().unwrap();
        let ids: Vec<String> = (0..100).map(|i| format!("entry-{i}")).collect();
        for id in &ids {
            seed(dir.path(), id);
        }
        let state = writable_state(dir.path());
        let writer = state.writer().unwrap();
        let started = tokio::sync::Notify::new();

        let marking = mark_read(ids.clone(), &state, |_| started.notify_one());
        let closing = async {
            started.notified().await;
            writer.shutdown().await;
        };
        let (failures, ()) = tokio::join!(marking, closing);

        assert!(failures.unwrap().is_empty());
        for id in &ids {
            assert!(!saved(dir.path(), id).contains("is_unread"));
        }
    }
}
