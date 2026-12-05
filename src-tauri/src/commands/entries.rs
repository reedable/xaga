use tauri::State;
use xaga_core::embeddings::{EntityRef, Job, StatePatch, Tier};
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
            xaga_core::events::DomainEvent::UnreadChanged(entry.clone()),
        );
        return Ok(entry);
    }
    state.enqueue(
        Tier::Interactive,
        Job::SyncState {
            entity: EntityRef::new(id, Kind::Entry),
            state: StatePatch {
                is_unread: Some(false),
                ..Default::default()
            },
        },
    );
    Ok(entry)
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
            xaga_core::events::DomainEvent::UnreadChanged(entry.clone()),
        );
        return Ok(entry);
    }
    state.enqueue(
        Tier::Interactive,
        Job::SyncState {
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
pub async fn set_entry_pinned(
    id: String,
    pinned: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Entry, AppError> {
    // Read before committing so a missing article cannot report a failed mutation
    // after successfully creating a pin. Generic set_pin also permits unresolved references.
    let mut entry =
        entries::read_entry_with_writer(&state.library_path(), &id, state.writer().as_ref())
            .await?;
    super::pins::set_pin(
        xaga_core::pins::PinTarget::Entry { id },
        pinned,
        None,
        app.clone(),
        state,
    )
    .await?;
    entry.is_pinned = pinned;
    crate::events::emit_domain(
        &app,
        xaga_core::events::DomainEvent::EntryPinChanged(entry.clone()),
    );
    Ok(entry)
}

#[tauri::command]
pub async fn list_pinned_entries(state: State<'_, AppState>) -> Result<Vec<Entry>, AppError> {
    let dir = state.library_path();
    let pins = xaga_core::pins::Pins::read(&dir).await?;
    pins.list_entries(&dir).await.map_err(AppError::from)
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
