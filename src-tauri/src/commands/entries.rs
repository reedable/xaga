use tauri::State;
use xaga_core::embeddings::{EntityRef, INDEX_BATCH_SIZE, Message, StatePatch, Tier};
use xaga_core::library_writer::{LibraryWriter, Tier as WriteTier, WriterError};
use xaga_core::query::{entities, imported};
use xaga_core::types::{Entry, Kind, ListEntity};

use super::parse_entity_filter;
use crate::error::AppError;
use crate::{AppState, EmbeddingStartupState};

#[tauri::command]
pub(crate) async fn read_entry(
    id: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Entry, AppError> {
    use xaga_core::persistence::entries::EntryError;
    let library = state.library_path();
    let (mut entry, is_trashed) =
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
    entry.is_trashed = is_trashed;
    Ok(entry)
}

#[tauri::command]
pub async fn mark_entry_read(
    id: String,
    _library: crate::library_switch::LibraryUse,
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
        Message::UpdateState {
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
const BULK_WRITES: usize = 8;

/// An Entry that a bulk action could not save, and why.
#[derive(serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct EntryFailure {
    id: String,
    #[cfg_attr(test, ts(as = "crate::error::SerializedError"))]
    error: AppError,
}

#[cfg(test)]
impl EntryFailure {
    /// For the generated UI samples.
    pub(crate) fn sample() -> Self {
        Self {
            id: "entry".into(),
            error: AppError::Message("Message".into()),
        }
    }
}

#[tauri::command]
pub async fn mark_entries_read(
    ids: Vec<String>,
    _library: crate::library_switch::LibraryUse,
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

async fn mark_read(
    ids: Vec<String>,
    state: &AppState,
    publish: impl Fn(Entry),
) -> Result<Vec<EntryFailure>, AppError> {
    let write = |writer: LibraryWriter, id| async move {
        writer
            .set_entry_unread(WriteTier::Interactive, id, false)
            .await
    };
    save_entries(ids, state, write, publish).await
}

/// Takes the Entries out of Imported and changes nothing else about them.
#[tauri::command]
pub async fn clear_imported(
    ids: Vec<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<EntryFailure>, AppError> {
    clear_import_dates(ids, &state).await
}

async fn clear_import_dates(
    ids: Vec<String>,
    state: &AppState,
) -> Result<Vec<EntryFailure>, AppError> {
    let write = |writer: LibraryWriter, id| async move {
        writer.clear_import_date(WriteTier::Interactive, id).await
    };
    save_entries(ids, state, write, |()| {}).await
}

/// Saves every Entry with `write`, then updates the index one batch at a time. Saving
/// does not wait for the index, and the index queue holds at most one of these batches.
/// `publish` announces saved Entries when document indexing is off.
async fn save_entries<T, W>(
    ids: Vec<String>,
    state: &AppState,
    write: impl Fn(LibraryWriter, String) -> W,
    publish: impl Fn(T),
) -> Result<Vec<EntryFailure>, AppError>
where
    T: Send + 'static,
    W: Future<Output = Result<T, WriterError>> + Send + 'static,
{
    let writer = crate::commands::require_writer(state)?;
    let (batches, saved) = flume::unbounded::<Vec<String>>();
    let save = async move {
        let _deferral = writer.defer_shutdown().await;
        let mut failures = Vec::new();
        let mut batch = Vec::new();
        let mut remaining = ids.into_iter();
        let mut writes = tokio::task::JoinSet::new();
        loop {
            while writes.len() < BULK_WRITES {
                let Some(id) = remaining.next() else { break };
                let write = write(writer.clone(), id.clone());
                writes.spawn(async move { (id, write.await) });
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
                Err(error) => log::error!("saving an entry failed: {error}"),
            }
        }
        if !batch.is_empty() {
            let _ = batches.send(batch);
        }
        failures
    };
    let index = async {
        while let Ok(ids) = saved.recv_async().await {
            state.update_saved_states(ids).await;
        }
    };
    let (failures, ()) = tokio::join!(save, index);
    Ok(failures)
}

#[tauri::command]
pub async fn mark_entry_unread(
    id: String,
    _library: crate::library_switch::LibraryUse,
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
        Message::UpdateState {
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
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<xaga_core::embeddings::AllEntitiesCounts, AppError> {
    let index = state.open_index().await?;
    let read = index.read(|db| async { Ok(db.all_entities_counts().await?) });
    read.await
}

#[tauri::command]
pub async fn list_all_entities(
    entity_filter: Option<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<ListEntity>, AppError> {
    let entity_filter = parse_entity_filter(entity_filter)?;
    match state.open_index().await {
        Ok(index) => {
            let read = index
                .read(|db| async { Ok(entities::list_all_entities(db, entity_filter).await?) });
            read.await
        }
        Err(AppError::IndexingDisabled) => Ok(entities::list_entities_from_files(
            &state.library_path(),
            entity_filter,
            state.writer().as_ref(),
        )
        .await),
        Err(error) => Err(error),
    }
}

#[tauri::command]
pub async fn list_imported_entries(
    entity_filter: Option<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<imported::ImportedEntry>, AppError> {
    let entity_filter = parse_entity_filter(entity_filter)?;
    match state.open_index().await {
        Ok(index) => {
            let read = index
                .read(|db| async { Ok(imported::list_imported_entries(db, entity_filter).await?) });
            read.await
        }
        Err(AppError::IndexingDisabled) => Ok(imported::list_imported_entries_from_files(
            &state.library_path(),
            entity_filter,
            state.writer().as_ref(),
        )
        .await),
        Err(error) => Err(error),
    }
}

#[tauri::command]
pub async fn list_favorite_entries(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<Entry>, AppError> {
    let dir = state.library_path();
    let favorites = xaga_core::favorites::Favorites::read(&dir).await?;
    favorites.list_entries(&dir).await.map_err(AppError::from)
}

/// A source-file read for article scopes; unlike read_article, this does not mark read.
#[tauri::command]
pub async fn read_article_scope(
    id: String,
    _library: crate::library_switch::LibraryUse,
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
    _library: crate::library_switch::LibraryUse,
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
    use xaga_core::library::LibraryLocation;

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
            LibraryLocation::local(library),
            xaga_core::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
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
    async fn clearing_imported_reports_a_failed_entry_and_clears_the_others() {
        let dir = tempfile::tempdir().unwrap();
        for id in ["a", "b"] {
            seed(dir.path(), id);
            let document = saved(dir.path(), id)
                .replace("is_unread", "imported: '2026-01-01T00:00:00Z'\nis_unread");
            std::fs::write(xaga_core::library::entry_path(dir.path(), id), document).unwrap();
        }
        let state = writable_state(dir.path());

        let ids = ["a", "missing", "b"].map(String::from).to_vec();
        let failures = clear_import_dates(ids, &state).await.unwrap();

        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].id, "missing");
        for id in ["a", "b"] {
            assert!(!saved(dir.path(), id).contains("imported"));
            assert!(saved(dir.path(), id).contains("is_unread: true"));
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
