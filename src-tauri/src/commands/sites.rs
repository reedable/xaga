use tauri::State;
use xaga_core::types::{Entry, SiteSummary};

use super::parse_entity_filter;
use crate::{AppState, error::AppError};

#[tauri::command]
pub async fn list_sites(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<SiteSummary>, AppError> {
    let index = state.open_index().await?;
    let read = index.read(|db| async { Ok(xaga_core::query::sites::list_sites(db).await?) });
    read.await
}

#[tauri::command]
pub async fn list_site_entries(
    hostname: String,
    entity_filter: Option<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<Entry>, AppError> {
    let entity_filter = parse_entity_filter(entity_filter)?;
    let index = state.open_index().await?;
    let read = index.read(|db| async {
        Ok(xaga_core::query::sites::list_site_entries(db, &hostname, entity_filter).await?)
    });
    read.await
}
