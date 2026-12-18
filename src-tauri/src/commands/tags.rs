use crate::{AppState, error::AppError};
use tauri::State;
use xaga_core::{
    library_writer::LibraryWriter,
    tags::{Tag, Tags},
};

#[tauri::command]
pub async fn list_tags(state: State<'_, AppState>) -> Result<Vec<Tag>, AppError> {
    list_in_library(&state.library_path()).await
}

#[tauri::command]
pub async fn read_tag_status(
    state: State<'_, AppState>,
) -> Result<xaga_core::tags::TagSnapshot, AppError> {
    Ok(Tags::read(&state.library_path()).await?.snapshot())
}

#[tauri::command]
pub async fn rename_tag(
    id: String,
    name: String,
    state: State<'_, AppState>,
) -> Result<xaga_core::tags::TagSnapshot, AppError> {
    let _indexing = state.require_document_indexing().await?;
    Ok(super::require_writer(&state)?.rename_tag(id, name).await?)
}

#[tauri::command]
pub async fn merge_tags(
    source_id: String,
    destination_id: String,
    losing_id: String,
    smart_folder_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<xaga_core::tags::TagSnapshot, AppError> {
    let _indexing = state.require_document_indexing().await?;
    let confirmed = xaga_core::tags::MergeImpact {
        losing_id,
        smart_folder_ids,
    };
    merge_in_library(
        source_id,
        destination_id,
        Some(confirmed),
        state.writer(),
        |job| {
            state.enqueue(xaga_core::embeddings::Tier::Interactive, job);
        },
    )
    .await
}

async fn merge_in_library(
    source: String,
    destination: String,
    confirmed: Option<xaga_core::tags::MergeImpact>,
    writer: Option<LibraryWriter>,
    enqueue: impl FnOnce(xaga_core::embeddings::Message),
) -> Result<xaga_core::tags::TagSnapshot, AppError> {
    let _writer = writer.ok_or(AppError::ReadOnly)?;
    let (response, receiver) = tokio::sync::oneshot::channel();
    enqueue(xaga_core::embeddings::Message::BeginTagMerge {
        source,
        destination,
        confirmed,
        response,
    });
    Ok(receiver
        .await
        .map_err(|_| xaga_core::library_writer::WriterError::Closed)??)
}

#[tauri::command]
pub async fn delete_tag(
    id: String,
    smart_folder_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<xaga_core::tags::TagSnapshot, AppError> {
    let _indexing = state.require_document_indexing().await?;
    xaga_core::smart_folders::require_impact(
        &state.library_path(),
        None,
        Some(&id),
        &smart_folder_ids,
    )
    .await?;
    delete_in_library(id, state.writer(), |id| {
        state.enqueue(
            xaga_core::embeddings::Tier::Interactive,
            xaga_core::embeddings::Message::DeleteTag { id },
        );
    })
    .await
}

async fn delete_in_library(
    id: String,
    writer: Option<LibraryWriter>,
    on_committed: impl FnOnce(String),
) -> Result<xaga_core::tags::TagSnapshot, AppError> {
    let snapshot = writer
        .ok_or(AppError::ReadOnly)?
        .delete_tag(id.clone())
        .await?;
    on_committed(id);
    Ok(snapshot)
}

async fn list_in_library(dir: &std::path::Path) -> Result<Vec<Tag>, AppError> {
    Ok(Tags::read(dir).await?.snapshot().tags)
}

#[tauri::command]
pub async fn create_tag(
    name: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Tag, AppError> {
    create_in_library(name, state.writer(), |tag| {
        crate::events::emit_domain(&app, xaga_core::events::DomainEvent::TagCreated(tag));
    })
    .await
}

async fn create_in_library(
    name: String,
    writer: Option<LibraryWriter>,
    on_created: impl FnOnce(Tag),
) -> Result<Tag, AppError> {
    let writer = writer.ok_or(AppError::ReadOnly)?;
    let result = writer.create_tag(name).await?;
    if result.created {
        on_created(result.tag.clone());
    }
    Ok(result.tag)
}

#[tauri::command]
pub async fn read_annotation_tags(
    entry_id: String,
    annotation_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, AppError> {
    let dir = state.library_path();
    let labels = xaga_core::persistence::articles::read_annotation_tags_with_writer(
        &dir,
        &entry_id,
        &annotation_id,
        state.writer().as_ref(),
    )
    .await?;
    Ok(Tags::read(&dir).await?.resolver().resolve(&labels)?)
}

#[tauri::command]
pub async fn set_annotation_tag(
    entry_id: String,
    annotation_id: String,
    tag_id: String,
    assigned: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<xaga_core::tags::AnnotationTagChange, AppError> {
    let writer = state.writer().ok_or(AppError::ReadOnly)?;
    let change = writer
        .set_annotation_tag(entry_id, annotation_id, tag_id, assigned)
        .await?;
    state.enqueue(
        xaga_core::embeddings::Tier::Interactive,
        xaga_core::embeddings::Message::SetAnnotationTag(change.clone()),
    );
    crate::events::emit_domain(
        &app,
        xaga_core::events::DomainEvent::AnnotationTagsChanged(change.clone()),
    );
    Ok(change)
}

#[tauri::command]
pub async fn read_entry_tags(
    id: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, AppError> {
    let dir = state.library_path();
    let names = xaga_core::persistence::entries::read_entry_tags_with_writer(
        &dir,
        &id,
        state.writer().as_ref(),
    )
    .await?;
    Ok(Tags::read(&dir).await?.resolver().resolve(&names)?)
}

#[tauri::command]
pub async fn set_entry_tag(
    id: String,
    tag_id: String,
    assigned: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<xaga_core::tags::EntryTagChange, AppError> {
    assign_in_library(id, tag_id, assigned, state.writer(), |change| {
        state.enqueue(
            xaga_core::embeddings::Tier::Interactive,
            xaga_core::embeddings::Message::SetEntryTag(change.clone()),
        );
        crate::events::emit_domain(
            &app,
            xaga_core::events::DomainEvent::EntryTagsChanged(change),
        );
    })
    .await
}

async fn assign_in_library(
    id: String,
    tag_id: String,
    assigned: bool,
    writer: Option<LibraryWriter>,
    on_committed: impl FnOnce(xaga_core::tags::EntryTagChange),
) -> Result<xaga_core::tags::EntryTagChange, AppError> {
    let change = writer
        .ok_or(AppError::ReadOnly)?
        .set_entry_tag(id, tag_id, assigned)
        .await?;
    on_committed(change.clone());
    Ok(change)
}

fn selected_ids(
    registry: &Tags,
    ids: &[String],
) -> Result<Option<Vec<String>>, xaga_core::tags::TagsError> {
    let resolver = registry.resolver();
    let mut resolved = Vec::new();
    for id in ids {
        let Some(tag) = registry.tags.iter().find(|tag| tag.id == *id) else {
            return Ok(None);
        };
        let targets = resolver.resolve(std::slice::from_ref(&tag.name))?;
        if targets.is_empty() {
            return Ok(None);
        }
        for target in targets {
            if !resolved.contains(&target) {
                resolved.push(target);
            }
        }
    }
    Ok(Some(resolved))
}

fn selected_groups(
    registry: &Tags,
    ids: &[String],
) -> Result<Option<Vec<Vec<String>>>, xaga_core::tags::TagsError> {
    let merges = registry.snapshot().merging;
    Ok(selected_ids(registry, ids)?.map(|ids| {
        ids.into_iter()
            .map(|id| {
                merges
                    .iter()
                    .find(|merge| merge.survivor_id == id)
                    .map(|merge| vec![merge.source_id.clone(), merge.destination_id.clone()])
                    .unwrap_or_else(|| vec![id])
            })
            .collect()
    }))
}

#[tauri::command]
pub async fn list_tag_entities(
    tag_ids: Vec<String>,
    entity_filter: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<xaga_core::types::ListEntity>, AppError> {
    let _indexing = state.require_document_indexing().await?;
    let filter = super::parse_entity_filter(entity_filter)?;
    let Some(ids) = selected_groups(&Tags::read(&state.library_path()).await?, &tag_ids)? else {
        return Ok(vec![]);
    };
    let db = state
        .embeddings_read
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| AppError::Message("embeddings read handle unavailable".into()))?;
    db.reload().await?;
    Ok(db.list_tag_entity_groups(&ids, filter).await?)
}

#[tauri::command]
pub async fn count_tag_unread(
    tag_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<usize, AppError> {
    let _indexing = state.require_document_indexing().await?;
    let Some(ids) = selected_groups(&Tags::read(&state.library_path()).await?, &tag_ids)? else {
        return Ok(0);
    };
    let db = state
        .embeddings_read
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| AppError::Message("embeddings read handle unavailable".into()))?;
    db.reload().await?;
    Ok(db.count_tag_group_unread(&ids).await?)
}

/// The unread and Saved counts of every Tag with an assignment. Tags being merged
/// are counted together under the surviving ID.
#[tauri::command]
pub async fn count_tags(
    state: State<'_, AppState>,
) -> Result<Vec<xaga_core::embeddings::TagCounts>, AppError> {
    let _indexing = state.require_document_indexing().await?;
    let merged = Tags::read(&state.library_path())
        .await?
        .snapshot()
        .merging
        .into_iter()
        .flat_map(|merge| {
            [merge.source_id, merge.destination_id].map(|id| (id, merge.survivor_id.clone()))
        })
        .collect();
    let db = state
        .embeddings_read
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| AppError::Message("embeddings read handle unavailable".into()))?;
    db.reload().await?;
    Ok(db.count_tags(&merged).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tauri::Listener;

    fn writer(dir: &std::path::Path) -> LibraryWriter {
        LibraryWriter::start(dir.into(), xaga_core::library::acquire_lock(dir).unwrap())
    }

    #[tokio::test]
    async fn merge_requires_write_right_and_an_available_index_service() {
        let dir = tempfile::tempdir().unwrap();
        let writer = writer(dir.path());
        let source = writer.create_tag("Research".into()).await.unwrap().tag;
        let destination = writer.create_tag("Work".into()).await.unwrap().tag;
        let before = std::fs::read(xaga_core::library::tags_path(dir.path())).unwrap();
        let refused = merge_in_library(
            source.id.clone(),
            destination.id.clone(),
            None,
            None,
            |_| panic!("read-only enqueue"),
        )
        .await
        .unwrap_err();
        assert_eq!(refused.code(), "library:read-only");
        assert!(super::super::is_write_refused("merge_tags", true));
        assert!(
            merge_in_library(source.id, destination.id, None, Some(writer.clone()), drop)
                .await
                .is_err()
        );
        assert_eq!(
            std::fs::read(xaga_core::library::tags_path(dir.path())).unwrap(),
            before
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn deletion_requires_write_right_and_enqueues_only_committed_reservations() {
        let dir = tempfile::tempdir().unwrap();
        let writer = writer(dir.path());
        let tag = writer.create_tag("Research".into()).await.unwrap().tag;
        let refused = delete_in_library(tag.id.clone(), None, |_| panic!("read-only enqueue"))
            .await
            .unwrap_err();
        assert_eq!(refused.code(), "library:read-only");
        assert!(super::super::is_write_refused("delete_tag", true));
        let snapshot = delete_in_library(tag.id.clone(), Some(writer.clone()), |id| {
            let raw = std::fs::read_to_string(xaga_core::library::tags_path(dir.path())).unwrap();
            assert!(raw.contains("type: delete"));
            assert_eq!(id, tag.id);
        })
        .await
        .unwrap();
        assert_eq!(snapshot.deleting, vec![tag.id.clone()]);
        assert!(
            delete_in_library(tag.id, Some(writer.clone()), |_| panic!(
                "conflicting enqueue"
            ))
            .await
            .is_err()
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_browsing_selection_follows_definitions_without_writing_or_losing_missing_ids() {
        let dir = tempfile::tempdir().unwrap();
        let writer = writer(dir.path());
        let tag = writer.create_tag("Research".into()).await.unwrap().tag;
        writer.shutdown().await;
        let path = xaga_core::library::tags_path(dir.path());
        let raw = std::fs::read_to_string(&path)
            .unwrap()
            .replace("Research", "Renamed");
        std::fs::write(&path, &raw).unwrap();
        let store = Tags::read(dir.path()).await.unwrap();
        assert_eq!(
            selected_ids(&store, std::slice::from_ref(&tag.id)).unwrap(),
            Some(vec![tag.id.clone()])
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        std::fs::write(&path, "tags: []\n").unwrap();
        let store = Tags::read(dir.path()).await.unwrap();
        assert_eq!(selected_ids(&store, &[tag.id]).unwrap(), None);
        assert_eq!(selected_ids(&store, &[]).unwrap(), Some(vec![]));
        assert!(!super::super::is_write_refused("list_tag_entities", true));
        assert!(!super::super::is_write_refused("count_tag_unread", true));
        assert!(!super::super::is_write_refused("count_tags", true));
    }

    #[tokio::test]
    async fn assignment_notifies_only_after_commit_and_refuses_readonly_or_foreign_tags() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let writer = writer(first.path());
        let other = self::writer(second.path());
        let path = xaga_core::library::entry_path(first.path(), "article");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "---\nsource: https://example.org/a\ntitle: Saved\n---\nBody\n",
        )
        .unwrap();
        let tag = writer.create_tag("Research".into()).await.unwrap().tag;
        let foreign = other.create_tag("Other".into()).await.unwrap().tag;
        let notified = Arc::new(Mutex::new(Vec::new()));
        let change = assign_in_library(
            "article".into(),
            tag.id.clone(),
            true,
            Some(writer.clone()),
            |change| {
                assert!(std::fs::read_to_string(&path).unwrap().contains("Research"));
                notified.lock().unwrap().push(change);
            },
        )
        .await
        .unwrap();
        assert_eq!(change.tag_id, tag.id);
        assert!(change.assigned);
        assert_eq!(notified.lock().unwrap().len(), 1);
        let before = std::fs::read(&path).unwrap();
        for (id, tag_id, writer) in [
            ("article", tag.id.clone(), None),
            ("article", foreign.id, Some(writer.clone())),
            ("missing", tag.id.clone(), Some(writer.clone())),
        ] {
            assert!(
                assign_in_library(id.into(), tag_id, false, writer, |_| panic!(
                    "failed assignment notification"
                ))
                .await
                .is_err()
            );
        }
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(super::super::is_write_refused("set_entry_tag", true));
        assert!(super::super::is_write_refused("set_annotation_tag", true));
        assert!(!super::super::is_write_refused(
            "read_annotation_tags",
            true
        ));
        assert!(!super::super::is_write_refused("read_entry_tags", true));
        writer.shutdown().await;
        other.shutdown().await;
    }

    #[tokio::test]
    async fn tag_creation_is_committed_before_notification_and_duplicates_do_not_notify() {
        let dir = tempfile::tempdir().unwrap();
        let writer = writer(dir.path());
        let events = Arc::new(Mutex::new(Vec::new()));
        let app = tauri::test::mock_builder()
            .build(crate::app_context())
            .unwrap();
        let received = events.clone();
        app.listen("tag:created", move |event| {
            received
                .lock()
                .unwrap()
                .push(serde_json::from_str::<Tag>(event.payload()).unwrap());
        });
        let create = |name: &str| {
            let app = app.handle().clone();
            let path = dir.path().to_path_buf();
            create_in_library(name.to_owned(), Some(writer.clone()), move |tag| {
                assert!(
                    std::fs::read_to_string(xaga_core::library::tags_path(&path))
                        .unwrap()
                        .contains(&tag.id)
                );
                crate::events::emit_domain(&app, xaga_core::events::DomainEvent::TagCreated(tag));
            })
        };
        let (a, b, c) = tokio::join!(create("Research"), create("RESEARCH"), create(" research "));
        let a = a.unwrap();
        assert_eq!(a, b.unwrap());
        assert_eq!(a, c.unwrap());
        assert_eq!(events.lock().unwrap().len(), 1);
        assert_eq!(list_in_library(dir.path()).await.unwrap(), vec![a.clone()]);
        let before = std::fs::read(xaga_core::library::tags_path(dir.path())).unwrap();
        assert!(create(" \n ").await.is_err());
        assert_eq!(events.lock().unwrap().len(), 1);
        assert_eq!(
            std::fs::read(xaga_core::library::tags_path(dir.path())).unwrap(),
            before
        );
        let path = xaga_core::library::tags_path(dir.path());
        std::fs::write(&path, "tags: invalid").unwrap();
        assert!(create("New").await.is_err());
        assert_eq!(events.lock().unwrap().len(), 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "tags: invalid");
        std::fs::write(&path, before).unwrap();
        writer.shutdown().await;
        drop(writer);
        let reopened = self::writer(dir.path());
        let same = create_in_library(a.name.clone(), Some(reopened.clone()), |_| {
            panic!("duplicate event after restart")
        })
        .await
        .unwrap();
        assert_eq!(same, a);
        assert_eq!(list_in_library(dir.path()).await.unwrap(), vec![a]);
        reopened.shutdown().await;
    }

    #[tokio::test]
    async fn tag_commands_preserve_readonly_isolation_and_external_registry_edits() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        assert!(list_in_library(first.path()).await.unwrap().is_empty());
        let refused = create_in_library("Research".into(), None, |_| {
            panic!("read-only notification")
        })
        .await
        .unwrap_err();
        assert_eq!(refused.code(), "library:read-only");
        assert!(super::super::is_write_refused("create_tag", true));
        assert!(!super::super::is_write_refused("list_tags", true));
        assert!(!xaga_core::library::tags_path(first.path()).exists());
        let first_writer = writer(first.path());
        let second_writer = writer(second.path());
        let a = create_in_library("straße".into(), Some(first_writer.clone()), |_| {})
            .await
            .unwrap();
        let b = create_in_library("strasse".into(), Some(first_writer.clone()), |_| {})
            .await
            .unwrap();
        assert_ne!(a.id, b.id);
        let isolated = create_in_library("straße".into(), Some(second_writer.clone()), |_| {})
            .await
            .unwrap();
        assert_ne!(a.id, isolated.id);
        first_writer.shutdown().await;
        let path = xaga_core::library::tags_path(first.path());
        let raw = std::fs::read_to_string(&path)
            .unwrap()
            .replace("straße", "External");
        std::fs::write(&path, &raw).unwrap();
        let tags = list_in_library(first.path()).await.unwrap();
        assert_eq!(
            tags.iter().find(|tag| tag.id == a.id).unwrap().name,
            "External"
        );
        assert_eq!(
            list_in_library(second.path()).await.unwrap(),
            vec![isolated]
        );
        std::fs::write(&path, "tags: invalid").unwrap();
        assert!(list_in_library(first.path()).await.is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "tags: invalid");
        second_writer.shutdown().await;
    }
}
