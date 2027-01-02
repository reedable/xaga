use crate::AppState;
use crate::error::AppError;
use tauri::State;
use xaga_core::embeddings::{Message, Tier};
use xaga_core::library_writer::Tier as WriteTier;
use xaga_core::types::Article;

#[tauri::command]
pub(crate) async fn add_annotation(
    article_id: String,
    id: String,
    text: Vec<String>,
    occurrence: Vec<u32>,
    color: String,
    comment: Option<String>,
    _library: crate::library_switch::LibraryUse,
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
        comment,
        created_at: String::new(),
    };
    let article = writer
        .add_annotation(WriteTier::Interactive, article_id.clone(), annotation)
        .await
        .map_err(AppError::from)?;
    // Insert/refresh the annotation row now (embedder-free, immediately listable), then defer the
    // ONNX embed so the new annotation gets a vector — without it, search_related
    // raise "id not found". update_entry_vector is checksum-gated, so it skips the unchanged article
    // body and only fills the pending annotation vector via update_annotation_vectors. Tier mirrors the
    // live-edit vector_tier() (Interactive -> Regular). Both jobs carry the domain object.
    state.enqueue_annotations(article.clone());
    state.enqueue(
        Tier::Regular,
        Message::UpdateVector(xaga_core::embeddings::Payload::Article(article.clone())),
    );
    Ok(article)
}

/// Replaces an annotation under a new id — the write path for a color change, which is
/// modeled as delete/create (color is part of the annotation's identity). The delete/create
/// lands in one atomic `.md` write; a crash after it strands nothing silent, because the
/// changed id set is exactly what the recovery and reconciliation membership diffs detect. The cost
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
    comment: Option<String>,
    preserve_comment: Option<bool>,
    _library: crate::library_switch::LibraryUse,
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
        comment,
        created_at: String::new(),
    };
    let article = writer
        .replace_annotation_with_comment_policy(
            WriteTier::Interactive,
            article_id.clone(),
            old_id.clone(),
            annotation,
            preserve_comment.unwrap_or_default(),
        )
        .await
        .map_err(AppError::from)?;

    // Row reconcile first: ReconcileAnnotations deletes the old id's row (gone from the `.md`) and
    // inserts the new one with a pending vector; the deferred Embed message fills it. Enqueued
    // Tier mirrors add_annotation.
    state.enqueue_annotations(article.clone());
    state.enqueue(
        Tier::Regular,
        Message::UpdateVector(xaga_core::embeddings::Payload::Article(article.clone())),
    );

    let replacement = article
        .annotations
        .iter()
        .find(|annotation| annotation.id == id)
        .map(|annotation| {
            xaga_core::types::ListEntity::from_annotation(annotation, &article.meta.url)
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
pub(crate) async fn delete_annotation(
    window: tauri::Window,
    article_id: String,
    annotation_id: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Article, AppError> {
    let _indexing = state.indexing_reads.read().await;
    let writer = crate::commands::require_writer(&state)?;
    let article = writer
        .delete_annotation(
            WriteTier::Interactive,
            article_id.clone(),
            annotation_id.clone(),
        )
        .await
        .map_err(AppError::from)?;

    state.enqueue_annotations(article.clone());

    crate::events::emit_domain(
        &window,
        xaga_core::events::DomainEvent::AnnotationDeleted {
            id: annotation_id.clone(),
        },
    );

    Ok(article)
}
