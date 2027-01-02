use tauri::State;
use xaga_core::embeddings::{EntityRef, Message, Payload, Tier};
use xaga_core::library_writer::Tier as WriteTier;
use xaga_core::persistence::topics;
use xaga_core::types::{Kind, ListEntity, Topic};

use super::{parse_entity_filter, parse_entity_sort};
use crate::AppState;
use crate::error::AppError;

#[tauri::command]
pub async fn save_topic(
    id: String,
    title: String,
    summary: String,
    threshold: Option<f32>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Topic, AppError> {
    let writer = crate::commands::require_writer(&state)?;
    let topic = writer
        .edit_topic_meta(WriteTier::Interactive, id, title, summary, threshold)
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
    summary: String,
    threshold: Option<f32>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Topic, AppError> {
    let writer = crate::commands::require_writer(&state)?;
    let topic = writer
        .create_topic(WriteTier::Interactive, title, summary, threshold)
        .await
        .map_err(AppError::from)?;
    state.enqueue(
        Tier::Interactive,
        Message::Upsert(Payload::Topic(topic.clone())),
    );
    Ok(topic)
}

#[tauri::command]
pub async fn list_topics(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<Topic>, AppError> {
    let data_dir = state.library_path();
    let mut topics = topics::list_topics_with_writer(&data_dir, state.writer().as_ref())
        .await
        .map_err(AppError::from)?;

    // Each row records the Topics it belongs to, so every Topic counts in one pass.
    let counts = crate::library_index::read_topic_counts(&state).await;
    for topic in &mut topics {
        topic.count_pending = counts.is_none();
        let counts = counts.as_ref().and_then(|counts| counts.get(&topic.id));
        let counts = counts.copied().unwrap_or_default();
        topic.entry_count = counts.entry_count;
        topic.unread_count = counts.unread_count;
        topic.saved_count = counts.saved_count;
    }

    Ok(topics)
}

#[tauri::command]
pub async fn read_topic(
    id: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Topic, AppError> {
    let data_dir = state.library_path();
    topics::read_topic_with_writer(&data_dir, &id, state.writer().as_ref())
        .await
        .map_err(AppError::from)
}

#[tauri::command]
pub async fn delete_topic(
    id: String,
    smart_folder_ids: Vec<String>,
    _library: crate::library_switch::LibraryUse,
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
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<ListEntity>, AppError> {
    let data_dir = state.library_path();
    let entity_filter = parse_entity_filter(entity_filter)?;
    let sort = parse_entity_sort(sort)?;
    let index = state.open_index().await?;
    let writer = state.writer();
    let read = index.read(|db| async {
        xaga_core::query::topics::list_topic_entities(
            &data_dir,
            db,
            &id,
            entity_filter,
            sort,
            writer.as_ref(),
        )
        .await
        .map_err(AppError::from)
    });
    read.await
}

#[tauri::command]
pub async fn list_similar_topics(
    id: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Option<Vec<xaga_core::query::topics::SimilarTopic>>, AppError> {
    let path = crate::settings_path()?;
    let threshold = crate::load_settings(&path)
        .inspector_topic_similarity_threshold
        .unwrap_or(0.8);
    let index = state.open_index().await?;
    let read = index.read(|db| async {
        Ok(xaga_core::query::topics::list_similar_topics(db, &id, threshold).await?)
    });
    read.await
}
