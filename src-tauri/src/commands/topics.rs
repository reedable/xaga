use tauri::State;
use xaga_core::embeddings::{EntityRef, Message, Payload, Tier};
use xaga_core::library_writer::Tier as WriteTier;
use xaga_core::persistence::topics;
use xaga_core::types::{EntityFilter, EntitySort, Kind, ListEntity, Topic};

use super::{parse_entity_filter, parse_entity_sort};
use crate::error::AppError;
use crate::{AppState, get_unread_ids};

#[tauri::command]
pub async fn save_topic(
    id: String,
    title: String,
    description: String,
    threshold: Option<f32>,
    state: State<'_, AppState>,
) -> Result<Topic, AppError> {
    let writer = crate::commands::require_writer(&state)?;
    let topic = writer
        .edit_topic_meta(WriteTier::Interactive, id, title, description, threshold)
        .await
        .map_err(AppError::from)?;
    state.enqueue(
        Tier::Interactive,
        Message::Upsert(Payload::Topic(topic.clone())),
    );
    Ok(topic)
}

#[tauri::command]
pub async fn create_topic(
    title: String,
    description: String,
    threshold: Option<f32>,
    state: State<'_, AppState>,
) -> Result<Topic, AppError> {
    let writer = crate::commands::require_writer(&state)?;
    let topic = writer
        .create_topic(WriteTier::Interactive, title, description, threshold)
        .await
        .map_err(AppError::from)?;
    state.enqueue(
        Tier::Interactive,
        Message::Upsert(Payload::Topic(topic.clone())),
    );
    Ok(topic)
}

#[tauri::command]
pub async fn set_topic_pinned(
    id: String,
    pinned: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    super::pins::set_pin(
        xaga_core::pins::PinTarget::Topic { id },
        pinned,
        None,
        app,
        state,
    )
    .await
}

#[tauri::command]
pub async fn list_topics(state: State<'_, AppState>) -> Result<Vec<Topic>, AppError> {
    let _indexing = state.require_document_indexing().await?;
    let data_dir = state.library_path();
    let mut topics = topics::list_topics_with_writer(&data_dir, state.writer().as_ref())
        .await
        .map_err(AppError::from)?;

    let unread = get_unread_ids(&state).await?;

    for topic in &mut topics {
        let entities = xaga_core::query::topics::list_topic_entities_with_writer(
            &data_dir,
            &topic.id,
            EntityFilter::All,
            EntitySort::Similarity,
            state.writer().as_ref(),
        )
        .await
        .map_err(AppError::from)?;
        topic.entry_count = entities.len();
        topic.unread_count = entities
            .iter()
            .filter(|entity| unread.contains(&entity.id))
            .count();
        topic.saved_count = entities.iter().filter(|entity| entity.is_saved).count();
    }

    Ok(topics)
}

#[tauri::command]
pub async fn read_topic(id: String, state: State<'_, AppState>) -> Result<Topic, AppError> {
    let data_dir = state.library_path();
    topics::read_topic_with_writer(&data_dir, &id, state.writer().as_ref())
        .await
        .map_err(AppError::from)
}

#[tauri::command]
pub async fn delete_topic(
    id: String,
    smart_folder_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let writer = crate::commands::require_writer(&state)?;
    xaga_core::smart_folders::require_impact(
        &state.library_path(),
        Some(&id),
        None,
        &smart_folder_ids,
    )
    .await?;
    writer
        .delete_topic(WriteTier::Interactive, id.clone())
        .await
        .map_err(AppError::from)?;
    state.enqueue(
        Tier::Interactive,
        Message::Delete {
            entity: EntityRef::new(id, Kind::Topic),
        },
    );
    Ok(())
}

#[tauri::command]
pub async fn list_topic_entities(
    id: String,
    entity_filter: Option<String>,
    sort: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<ListEntity>, AppError> {
    let _indexing = state.require_document_indexing().await?;
    let data_dir = state.library_path();
    let entity_filter = parse_entity_filter(entity_filter)?;
    let sort = parse_entity_sort(sort)?;
    xaga_core::query::topics::list_topic_entities_with_writer(
        &data_dir,
        &id,
        entity_filter,
        sort,
        state.writer().as_ref(),
    )
    .await
    .map_err(AppError::from)
}

#[tauri::command]
pub async fn list_similar_topics(
    id: String,
    state: State<'_, AppState>,
) -> Result<Option<Vec<xaga_core::query::topics::SimilarTopic>>, AppError> {
    let _indexing = state.require_document_indexing().await?;
    let path = crate::settings_path()?;
    let threshold = crate::load_settings(&path)
        .inspector_topic_similarity_threshold
        .unwrap_or(0.8);
    Ok(
        xaga_core::query::topics::list_similar_topics(&state.library_path(), &id, threshold)
            .await?,
    )
}
