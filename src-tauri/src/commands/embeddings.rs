use tauri::State;
use xaga_core::query::entities::{self, EmbeddedEntitySource};
use xaga_core::types::{EmbeddedEntity, EmbeddedEntry, Topic};

use super::parse_entity_filter;
use crate::AppState;
use crate::error::AppError;
use crate::library_index::read_feed_state_ids;

#[tauri::command]
pub async fn search_by_entity(
    id: String,
    entity_filter: Option<String>,
    min_similarity: Option<f32>,
    max_similarity: Option<f32>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<EmbeddedEntry>, AppError> {
    let entity_filter = parse_entity_filter(entity_filter)?;
    let db = state.open_index().await?;
    let result = entities::list_embedded_entities(
        &db,
        EmbeddedEntitySource::RelatedTo {
            id,
            limit,
            min_similarity,
            max_similarity,
        },
        entity_filter,
    )
    .await
    .map_err(AppError::from);
    match &result {
        Ok(entries) => log::debug!("search_by_entity: ok ({} entries)", entries.len()),
        Err(e) => log::debug!("search_by_entity: err — {e}"),
    }
    result
}

#[tauri::command]
pub async fn search_by_text(
    text: String,
    entity_filter: Option<String>,
    min_similarity: Option<f32>,
    max_similarity: Option<f32>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<EmbeddedEntity>, AppError> {
    let library = state.library_path();
    let entity_filter = parse_entity_filter(entity_filter)?;

    let db = state.open_index().await?;
    let vector = embed_search_text(&state, String::new(), text).await?;
    let entries = entities::list_embedded_entities(
        &db,
        EmbeddedEntitySource::RelatedToVector {
            vector,
            limit,
            min_similarity,
            max_similarity,
        },
        entity_filter,
    )
    .await
    .map_err(AppError::from)?;

    let (ids, bookmarked) = tokio::join!(read_feed_state_ids(Some(&db)), db.get_bookmarked_ids());
    let result = entities::enrich_embedded(&library, entries, &ids?, &bookmarked?).await;
    log::debug!("search_by_text: ok ({} entries)", result.len());
    Ok(result)
}

#[tauri::command]
pub async fn search_similar_topics(
    title: String,
    summary: String,
    state: State<'_, AppState>,
) -> Result<Vec<Topic>, AppError> {
    let library = state.library_path();
    let db = state.open_index().await?;
    let vector = embed_search_text(&state, title, summary).await?;
    Ok(entities::search_similar_topics(&library, &db, vector).await?)
}

async fn embed_search_text(
    state: &AppState,
    title: String,
    text: String,
) -> Result<Vec<f32>, AppError> {
    let embedder = {
        let guard = state.embedding_query_model.lock().unwrap();
        guard
            .as_ref()
            .ok_or_else(|| "embedding model unavailable".to_string())?
            .clone()
    };

    tokio::task::spawn_blocking(move || embedder.embed(&title, &text))
        .await
        .map_err(|e| e.to_string())?
        .map_err(AppError::from)
}
