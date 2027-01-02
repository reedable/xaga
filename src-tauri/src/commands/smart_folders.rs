use crate::{AppState, error::AppError};
use tauri::State;
use xaga_core::{
    events::{DomainEvent, FavoriteStatusChange},
    favorites::FavoriteTarget,
    smart_folders::{self, Evaluation, SmartFolder, SmartFolderEdit},
};

#[tauri::command]
pub async fn list_smart_folders(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<SmartFolder>, AppError> {
    Ok(smart_folders::list(&state.library_path()).await?)
}

#[tauri::command]
pub async fn edit_smart_folder(
    edit: SmartFolderEdit,
    app: tauri::AppHandle,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let writer = super::require_writer(&state)?;
    let favorited = match &edit {
        SmartFolderEdit::Create { .. } => Some(true),
        SmartFolderEdit::Delete { .. } => Some(false),
        SmartFolderEdit::Save { .. } => None,
    };
    let id = edit.id().to_string();
    let result = writer.edit_smart_folder(edit).await;
    // A failed two-store change may have saved one of them, so always announce it.
    if let Some(favorited) = favorited {
        crate::events::emit_domain(
            &app,
            DomainEvent::FavoriteChanged(FavoriteStatusChange {
                target: FavoriteTarget::SmartFolder { id },
                favorited,
            }),
        );
    }
    crate::events::emit_domain(&app, DomainEvent::SmartFoldersChanged);
    Ok(result?)
}

/// The identity a merge accepted now would retire.
#[tauri::command]
pub async fn preview_tag_merge(
    source_id: String,
    destination_id: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    let _indexing = state.require_document_indexing().await?;
    let _writer = super::require_writer(&state)?;
    let (response, receiver) = tokio::sync::oneshot::channel();
    state.enqueue(
        xaga_core::embeddings::Tier::Interactive,
        xaga_core::embeddings::Message::PreviewTagMerge {
            source: source_id,
            destination: destination_id,
            response,
        },
    );
    Ok(receiver
        .await
        .map_err(|_| xaga_core::library_writer::WriterError::Closed)??)
}

#[tauri::command]
pub async fn evaluate_smart_folder(
    id: String,
    include_entities: bool,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Evaluation, AppError> {
    let path = state.library_path();
    let folder = smart_folders::read(&path, &id).await?;
    let started = std::time::Instant::now();
    let index = state.open_index().await?;
    let writer = state.writer();
    let read = index.read(|db| async {
        let folder = folder.clone();
        Ok(smart_folders::evaluate(&path, folder, include_entities, writer.as_ref(), db).await?)
    });
    let evaluation = read.await?;
    log::info!(
        "evaluate_smart_folder took {} ms (items listed: {include_entities})",
        started.elapsed().as_millis()
    );
    Ok(evaluation)
}

#[tauri::command]
pub async fn list_smart_folders_referencing(
    topic_id: Option<String>,
    tag_id: Option<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<SmartFolder>, AppError> {
    Ok(smart_folders::list_referencing(
        &state.library_path(),
        topic_id.as_deref(),
        tag_id.as_deref(),
    )
    .await?)
}
