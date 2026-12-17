use crate::AppState;
use crate::error::AppError;
use tauri::State;
use xaga_core::embeddings::{EmbeddingsDb, Message, Tier};
use xaga_core::library_writer::Tier as WriteTier;
use xaga_core::types::{Article, PartialAnnotation};

#[tauri::command]
pub(crate) async fn add_annotation(
    article_id: String,
    id: String,
    text: Vec<String>,
    occurrence: Vec<u32>,
    color: String,
    note: Option<String>,
    state: State<'_, AppState>,
) -> Result<Article, AppError> {
    let writer = crate::commands::require_writer(&state)?;
    let annotation = xaga_core::types::Annotation {
        tag_ids: Default::default(),
        tags: vec![],
        id,
        title: text.join(" "),
        reference: article_id.clone(),
        text,
        occurrence,
        color,
        content: note.unwrap_or_default(),
        created_at: String::new(),
    };
    let article = writer
        .add_annotation(WriteTier::Interactive, article_id.clone(), annotation)
        .await
        .map_err(AppError::from)?;
    // Insert/refresh the annotation row now (embedder-free, immediately listable), then defer the
    // ONNX embed so the new annotation gets a vector — without it, search_related
    // raise "id not found". embed_entry_vector is checksum-gated, so it skips the unchanged article
    // body and only fills the pending annotation vector via embed_annotations. Tier mirrors the
    // live-edit embed_follow() (Interactive -> Regular). Both jobs carry the domain object.
    state.enqueue_annotations(article.clone());
    state.enqueue(
        Tier::Regular,
        Message::Embed(xaga_core::embeddings::Payload::Article(article.clone())),
    );
    Ok(article)
}

/// Replaces an annotation under a new id — the write path for a color change, which is
/// modeled as delete/create (color is part of the annotation's identity). The delete/create
/// lands in one atomic `.md` write; a crash after it strands nothing silent, because the
/// changed id set is exactly what the recovery and sync membership diffs detect. The cost
/// (one annotation re-embed) is attributed to the annotation that changed.
#[tauri::command]
pub(crate) async fn replace_annotation(
    window: tauri::Window,
    article_id: String,
    old_id: String,
    id: String,
    text: Vec<String>,
    occurrence: Vec<u32>,
    color: String,
    note: Option<String>,
    preserve_note: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Article, AppError> {
    let _indexing = state.indexing_reads.read().await;
    let writer = crate::commands::require_writer(&state)?;
    let annotation = xaga_core::types::Annotation {
        tag_ids: Default::default(),
        tags: vec![],
        id: id.clone(),
        title: text.join(" "),
        reference: article_id.clone(),
        text,
        occurrence,
        color,
        content: note.unwrap_or_default(),
        created_at: String::new(),
    };
    let article = writer
        .replace_annotation_with_note_policy(
            WriteTier::Interactive,
            article_id.clone(),
            old_id.clone(),
            annotation,
            preserve_note.unwrap_or_default(),
        )
        .await
        .map_err(AppError::from)?;

    // Row reconcile first: SyncAnnotations deletes the old id's row (gone from the `.md`) and
    // inserts the new one with a pending vector; the deferred Embed message fills it. Enqueued
    // Tier mirrors add_annotation.
    state.enqueue_annotations(article.clone());
    state.enqueue(
        Tier::Regular,
        Message::Embed(xaga_core::embeddings::Payload::Article(article.clone())),
    );

    let replacement = article
        .annotations
        .iter()
        .find(|annotation| annotation.id == id)
        .map(|annotation| xaga_core::types::ListEntity {
            is_saved: true,
            tag_ids: annotation.tag_ids.clone(),
            id: annotation.id.clone(),
            title: annotation.title.clone(),
            created_at: annotation.created_at.clone(),
            url: article.meta.url.clone(),
            is_unread: false,
            is_pinned: false,
            reference: Some(annotation.reference.clone()),
            color: Some(annotation.color.clone()),
            published_at: None,
            updated_at: None,
        })
        .ok_or_else(|| AppError::Message("replacement annotation missing".into()))?;
    crate::events::emit_domain(
        &window,
        xaga_core::events::DomainEvent::AnnotationReplaced(
            xaga_core::events::AnnotationReplacement {
                old_id: old_id.clone(),
                entity: replacement,
            },
        ),
    );

    Ok(article)
}

#[tauri::command]
pub(crate) async fn remove_annotation(
    window: tauri::Window,
    article_id: String,
    annotation_id: String,
    state: State<'_, AppState>,
) -> Result<Article, AppError> {
    let _indexing = state.indexing_reads.read().await;
    let writer = crate::commands::require_writer(&state)?;
    let article = writer
        .remove_annotation(
            WriteTier::Interactive,
            article_id.clone(),
            annotation_id.clone(),
        )
        .await
        .map_err(AppError::from)?;

    state.enqueue_annotations(article.clone());

    crate::events::emit_domain(
        &window,
        xaga_core::events::DomainEvent::AnnotationRemoved {
            id: annotation_id.clone(),
        },
    );

    Ok(article)
}

#[tauri::command]
pub(crate) async fn list_annotations(
    state: State<'_, AppState>,
) -> Result<Vec<PartialAnnotation>, AppError> {
    let _indexing = state.require_document_indexing().await?;
    let data_dir = state.library_path();
    let db = EmbeddingsDb::open_readonly(&data_dir)
        .await
        .map_err(AppError::from)?;
    db.list_annotations().await.map_err(AppError::from)
}
