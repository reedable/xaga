use crate::{AppState, error::AppError};
use tauri::State;
use xaga_core::smart_folders::{self, Evaluation, SmartFolder, SmartFolderEdit};

#[tauri::command]
pub async fn list_smart_folders(state: State<'_, AppState>) -> Result<Vec<SmartFolder>, AppError> {
    Ok(smart_folders::list(&state.library_path()).await?)
}

#[tauri::command]
pub async fn edit_smart_folder(
    edit: SmartFolderEdit,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    Ok(super::require_writer(&state)?
        .edit_smart_folder(edit)
        .await?)
}

#[tauri::command]
pub async fn evaluate_smart_folder(
    id: String,
    include_entities: bool,
    state: State<'_, AppState>,
) -> Result<Evaluation, AppError> {
    crate::ensure_library_reads_available(&state)?;
    let path = state.library_path();
    let folder = smart_folders::read(&path, &id).await?;
    let _indexing = if folder.has_topic_criteria() {
        Some(state.require_document_indexing().await?)
    } else {
        None
    };
    Ok(smart_folders::evaluate(&path, folder, include_entities, state.writer().as_ref()).await?)
}

#[tauri::command]
pub async fn list_smart_folders_referencing(
    topic_id: Option<String>,
    tag_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<SmartFolder>, AppError> {
    Ok(smart_folders::list_referencing(
        &state.library_path(),
        topic_id.as_deref(),
        tag_id.as_deref(),
    )
    .await?)
}
