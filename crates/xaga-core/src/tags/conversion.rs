//! Indexed merge/deletion steps, driven by the command queue or recovery's index writer.
use super::{Mutation, Phase, Progress, Tags, TagsError, Transition};
use crate::{
    embeddings::EmbeddingsDb,
    library_writer::{LibraryWriter, WriterError},
};

const BATCH_SIZE: usize = 1024;

async fn checkpoint(
    writer: &LibraryWriter,
    id: &str,
    revision: u64,
    phase: Phase,
    progress: Progress,
) -> Result<u64, WriterError> {
    writer
        .mutate_tags(Mutation::Checkpoint {
            id: id.into(),
            revision,
            phase,
            progress,
        })
        .await?;
    Ok(revision + 1)
}

/// One bounded step. True means another step is needed. Source files precede
/// cache removal; both pending checkpoints precede either mutation.
pub(crate) async fn step(
    writer: &LibraryWriter,
    db: &EmbeddingsDb,
    id: &str,
) -> Result<bool, WriterError> {
    if writer.is_shutting_down() {
        return Err(writer.refusal());
    }
    let store = Tags::read(writer.library_dir()).await?;
    let Some((mut revision, names, replacement_name, candidates, losing, survivor, files, index)) =
        store.transitions.iter().find_map(|t| match t {
            Transition::Delete {
                id: target,
                revision,
                files,
                index,
            } if target == id => Some((
                *revision,
                vec![store.tag(id).ok()?.name.clone()],
                None,
                vec![id.to_owned()],
                id.to_owned(),
                None,
                files.clone(),
                index.clone(),
            )),
            Transition::Merge {
                source_id,
                destination_id,
                survivor_id,
                destination_name,
                revision,
                files,
                index,
            } if source_id == id => {
                let losing = if survivor_id == source_id {
                    destination_id
                } else {
                    source_id
                };
                Some((
                    *revision,
                    vec![
                        store.tag(source_id).ok()?.name.clone(),
                        store.tag(destination_id).ok()?.name.clone(),
                    ],
                    Some(destination_name.clone()),
                    vec![source_id.clone(), destination_id.clone()],
                    losing.clone(),
                    Some(survivor_id.clone()),
                    files.clone(),
                    index.clone(),
                ))
            }
            _ => None,
        })
    else {
        return Ok(false);
    };
    let replay = !files.pending.is_empty() || !index.pending.is_empty();
    let pending = if !index.pending.is_empty() {
        index.pending.clone()
    } else if !files.pending.is_empty() {
        files.pending.clone()
    } else {
        db.tag_entry_id_batch_any(&candidates, files.after.as_deref(), BATCH_SIZE)
            .await
            .map_err(index_error)?
    };
    if pending.is_empty() {
        revision = checkpoint(
            writer,
            id,
            revision,
            Phase::Files,
            Progress {
                complete: true,
                ..Default::default()
            },
        )
        .await?;
        revision = checkpoint(
            writer,
            id,
            revision,
            Phase::Index,
            Progress {
                complete: true,
                ..Default::default()
            },
        )
        .await?;
        // The last steps before retirement. The transition record survives until
        // Finish, so an interrupted run repeats these idempotent updates.
        if let Some(survivor) = &survivor {
            writer
                .merge_tag_favorites(
                    candidates[0].clone(),
                    candidates[1].clone(),
                    survivor.clone(),
                )
                .await?;
        }
        writer
            .retire_smart_folder_tag(losing.clone(), survivor.clone())
            .await?;
        writer
            .mutate_tags(Mutation::Finish {
                id: id.into(),
                revision,
            })
            .await?;
        return Ok(false);
    }
    let next = if replay {
        files.after.clone()
    } else {
        pending.last().cloned()
    };
    // Discovery can append file work after a previous batch's file checkpoint.
    // Keep that work intact while replaying the independently persisted index batch.
    let remaining_files: Vec<_> = files
        .pending
        .iter()
        .filter(|entry| !pending.contains(entry))
        .cloned()
        .collect();
    let file_progress = Progress {
        after: files.after.clone(),
        pending: if replay && !index.pending.is_empty() {
            files.pending.clone()
        } else {
            pending.clone()
        },
        complete: false,
    };
    revision = checkpoint(writer, id, revision, Phase::Files, file_progress).await?;
    revision = checkpoint(
        writer,
        id,
        revision,
        Phase::Index,
        Progress {
            after: files.after,
            pending: pending.clone(),
            complete: false,
        },
    )
    .await?;
    use futures::{StreamExt, TryStreamExt};
    futures::stream::iter(pending.iter().cloned())
        .map(|entry| writer.patch_tag_labels(entry, names.clone(), replacement_name.clone()))
        .buffer_unordered(8)
        .try_collect::<Vec<_>>()
        .await?;
    db.update_tag_batch(&losing, survivor.as_deref(), &pending)
        .await
        .map_err(index_error)?;
    let progress = Progress {
        after: next,
        ..Default::default()
    };
    revision = checkpoint(
        writer,
        id,
        revision,
        Phase::Files,
        Progress {
            pending: remaining_files,
            ..progress.clone()
        },
    )
    .await?;
    checkpoint(writer, id, revision, Phase::Index, progress).await?;
    Ok(true)
}

/// Applies every unfinished rename, merge, and deletion to all Entry files, found by
/// reading the files instead of the index.
///
/// The steps above find their files through the index. If the index is deleted first,
/// they find none and retire the Tag, and the labels left in the files then become a
/// new Tag. Call this before deleting the index. The transitions stay recorded, and
/// recovery finishes them.
pub(crate) async fn patch_files(writer: &LibraryWriter) -> Result<(), WriterError> {
    let dir = writer.library_dir();
    let store = Tags::read(dir).await?;
    let mut changes = Vec::new();
    for transition in &store.transitions {
        changes.push(match transition {
            Transition::Rename { id, old_name, .. } => {
                (vec![old_name.clone()], Some(store.tag(id)?.name.clone()))
            }
            Transition::Merge {
                source_id,
                destination_id,
                destination_name,
                ..
            } => (
                vec![
                    store.tag(source_id)?.name.clone(),
                    store.tag(destination_id)?.name.clone(),
                ],
                Some(destination_name.clone()),
            ),
            Transition::Delete { id, .. } => (vec![store.tag(id)?.name.clone()], None),
        });
    }
    if changes.is_empty() {
        return Ok(());
    }
    use futures::{StreamExt, TryStreamExt};
    let trash = crate::library::trash_dir(dir);
    crate::library::check_trash_entry_roots(dir).map_err(TagsError::from)?;
    crate::library::scan_entry_documents(dir)
        .chain(crate::library::scan_entry_documents(&trash))
        .map_err(|error| WriterError::from(TagsError::from(error)))
        .try_filter_map(|(path, selected)| async move {
            Ok(selected.then(|| crate::util::entity_id(&path)))
        })
        .try_for_each_concurrent(8, |entry| {
            let changes = &changes;
            async move {
                for (names, replacement) in changes {
                    writer
                        .patch_tag_labels(entry.clone(), names.clone(), replacement.clone())
                        .await?;
                }
                Ok(())
            }
        })
        .await
}

fn index_error(error: crate::embeddings::EmbeddingsError) -> WriterError {
    TagsError::Invalid(error.to_string()).into()
}

pub(crate) async fn resume(writer: &LibraryWriter, db: &EmbeddingsDb) -> Result<(), WriterError> {
    let snapshot = Tags::read(writer.library_dir()).await?.snapshot();
    let ids = snapshot
        .deleting
        .into_iter()
        .chain(snapshot.merging.into_iter().map(|merge| merge.source_id));
    for id in ids {
        let mut batches = 0;
        loop {
            match step(writer, db, &id).await {
                Err(WriterError::Tags(TagsError::Stale)) => continue,
                result => {
                    if !result? {
                        break;
                    }
                }
            }
            batches += 1;
            if batches % 100 == 0 {
                db.maintain().await.map_err(index_error)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{
        embeddings::EmbeddingEntry,
        library_writer::Tier,
        persistence::{articles, entries},
    };
    use std::path::Path;

    fn entry(dir: &Path, id: &str, tags: &str) {
        let path = crate::library::entry_path(dir, id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("---\nsource: https://example.org/{id}\ntitle: Saved\ncustom: retained\nis_unread: true\ncolor: blue\ntags: [{tags}]\n---\n\nExact **body**\n")).unwrap();
    }
    fn writer(dir: &Path) -> LibraryWriter {
        LibraryWriter::start(
            LibraryLocation::local(dir),
            crate::library::acquire_lock(&LibraryLocation::local(dir)).unwrap(),
        )
    }
    async fn index(writer: &LibraryWriter, entry: &str) -> EmbeddingsDb {
        let db = EmbeddingsDb::open_writer(
            &LibraryLocation::local(writer.library_dir()),
            &writer.lock(),
        )
        .await
        .unwrap();
        let article = articles::read_article(writer.library_dir(), entry)
            .await
            .unwrap();
        let (_, ids) = writer.resolve_entry_tags(entry.into()).await.unwrap();
        let mut row = EmbeddingEntry::from_article(&article, Some(vec![0.5; 384]), ids);
        row.is_favorite = true;
        db.create_batch(vec![row]).await.unwrap();
        db
    }
    fn write_folders(dir: &Path, folders: &[(&str, &[&str])]) {
        let folders: Vec<_> = folders
            .iter()
            .map(|(id, tags)| {
                serde_json::json!({ "id": id, "name": id, "criteria": { "tagIds": tags } })
            })
            .collect();
        let path = crate::library::smart_folders_path(dir);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, serde_json::to_vec(&folders).unwrap()).unwrap();
    }
    fn folder_tags(dir: &Path) -> Vec<(String, Vec<String>)> {
        let saved: Vec<serde_json::Value> = serde_json::from_slice(
            &std::fs::read(crate::library::smart_folders_path(dir)).unwrap(),
        )
        .unwrap();
        saved
            .iter()
            .map(|folder| {
                (
                    folder["id"].as_str().unwrap().to_owned(),
                    folder["criteria"]["tagIds"]
                        .as_array()
                        .map(|ids| {
                            ids.iter()
                                .map(|id| id.as_str().unwrap().to_owned())
                                .collect()
                        })
                        .unwrap_or_default(),
                )
            })
            .collect()
    }

    struct Sink;
    impl crate::recovery::CorrectionSink for Sink {
        fn topic(&mut self, _: crate::types::Topic) {}
        fn entry(&mut self, _: crate::types::Entry) {}
        fn article(
            &mut self,
            _: crate::types::Article,
            _: Vec<String>,
            _: crate::tags::AnnotationTagIds,
        ) {
        }
    }
    async fn recover(writer: &LibraryWriter, db: &EmbeddingsDb) {
        crate::recovery::embeddings::scan_library(
            writer.library_dir(),
            db,
            &mut Sink,
            Some(writer),
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn tag_delete_preserves_other_data_and_refuses_conflicting_operations() {
        let dir = tempfile::tempdir().unwrap();
        entry(dir.path(), "a", "Research, Other");
        let writer = writer(dir.path());
        let db = index(&writer, "a").await;
        let store = Tags::read(dir.path()).await.unwrap();
        let id = store.tags[0].id.clone();
        let other = store.tags[1].id.clone();
        let before = db.find_entry_by_id("a").await.unwrap().unwrap();
        let favorite = crate::favorites::FavoriteTarget::Tag { id: id.clone() };
        writer.set_favorite(favorite.clone(), true).await.unwrap();
        let updates = writer.subscribe_to_tag_updates();
        let snapshot = writer.delete_tag(id.clone()).await.unwrap();
        assert_eq!(snapshot.deleting, vec![id.clone()]);
        assert_eq!(
            updates.recv_async().await.unwrap().unwrap().deleting,
            vec![id.clone()]
        );
        assert!(matches!(
            writer.rename_tag(id.clone(), "New".into()).await,
            Err(WriterError::Tags(TagsError::Busy))
        ));
        assert!(writer.delete_tag(id.clone()).await.is_err());
        assert!(writer.create_tag("RESEARCH".into()).await.is_err());
        assert!(
            writer
                .set_entry_tag("a".into(), id.clone(), true)
                .await
                .is_err()
        );
        let (result, read) = tokio::join!(
            step(&writer, &db, &id),
            writer.set_entry_unread(Tier::Interactive, "a".into(), false)
        );
        assert!(result.unwrap());
        read.unwrap();
        assert_eq!(
            entries::read_entry_tags(dir.path(), "a").await.unwrap(),
            vec!["Other"]
        );
        let after = db.find_entry_by_id("a").await.unwrap().unwrap();
        assert_eq!(after.tags, vec![other]);
        assert_eq!(after.vector, before.vector);
        assert_eq!(after.color, before.color);
        assert_eq!(after.is_favorite, before.is_favorite);
        assert_eq!(after.is_unread, before.is_unread); // deletion owns only the tags cache column
        let raw = std::fs::read_to_string(crate::library::entry_path(dir.path(), "a")).unwrap();
        assert!(raw.contains("custom: retained"));
        assert!(raw.ends_with("Exact **body**\n"));
        assert!(
            !entries::read_entry(dir.path(), "a")
                .await
                .unwrap()
                .is_unread
        );
        assert!(!step(&writer, &db, &id).await.unwrap());
        assert!(!step(&writer, &db, &id).await.unwrap());
        assert!(
            updates
                .recv_async()
                .await
                .unwrap()
                .unwrap()
                .deleting
                .is_empty()
        );
        let mut stale = before.tags;
        db.retain_current_tag_ids(&mut stale).await.unwrap();
        assert!(!stale.contains(&id));
        // The favorite stays, unavailable, until the user removes it.
        assert!(
            crate::favorites::Favorites::read(dir.path())
                .await
                .unwrap()
                .contains(&favorite)
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_delete_removes_the_tag_from_smart_folders_before_retirement() {
        let dir = tempfile::tempdir().unwrap();
        entry(dir.path(), "a", "Research, Other");
        let writer = writer(dir.path());
        let db = index(&writer, "a").await;
        let store = Tags::read(dir.path()).await.unwrap();
        let id = store.tags[0].id.clone();
        let other = store.tags[1].id.clone();
        write_folders(
            dir.path(),
            &[
                ("both", &[&id, &other]),
                ("only", &[&id]),
                ("none", &[&other]),
            ],
        );
        writer.delete_tag(id.clone()).await.unwrap();
        // The folders keep the reserved ID while the work runs.
        assert_eq!(folder_tags(dir.path())[1].1, vec![id.clone()]);
        while step(&writer, &db, &id).await.unwrap() {}
        assert!(Tags::read(dir.path()).await.unwrap().transitions.is_empty());
        assert_eq!(
            folder_tags(dir.path()),
            vec![
                ("both".into(), vec![other.clone()]),
                ("only".into(), vec![]),
                ("none".into(), vec![other]),
            ]
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_delete_folder_update_is_repeatable_after_an_interruption_before_retirement() {
        let dir = tempfile::tempdir().unwrap();
        entry(dir.path(), "a", "Research, Other");
        let original = writer(dir.path());
        let db = index(&original, "a").await;
        let store = Tags::read(dir.path()).await.unwrap();
        let id = store.tags[0].id.clone();
        let other = store.tags[1].id.clone();
        write_folders(dir.path(), &[("both", &[&id, &other])]);
        original.delete_tag(id.clone()).await.unwrap();
        // The folder update committed, then the process stopped before Finish.
        original
            .retire_smart_folder_tag(id.clone(), None)
            .await
            .unwrap();
        assert!(!Tags::read(dir.path()).await.unwrap().transitions.is_empty());
        original.shutdown().await;
        drop(db);
        drop(original);
        let reopened = writer(dir.path());
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &reopened.lock())
            .await
            .unwrap();
        resume(&reopened, &db).await.unwrap();
        assert!(Tags::read(dir.path()).await.unwrap().transitions.is_empty());
        assert_eq!(folder_tags(dir.path()), vec![("both".into(), vec![other])]);
        reopened.shutdown().await;
    }

    #[tokio::test]
    async fn tag_delete_recovery_resumes_pending_files_even_after_cache_rebuild() {
        let dir = tempfile::tempdir().unwrap();
        entry(dir.path(), "a", "Research, Other");
        entry(dir.path(), "external", "Research");
        let writer = writer(dir.path());
        let mut db = index(&writer, "a").await;
        let id = Tags::read(dir.path()).await.unwrap().tags[0].id.clone();
        writer.delete_tag(id.clone()).await.unwrap();
        // Encountering an unindexed source while reserved records that file as work.
        let (store, ids) = writer.resolve_entry_tags("external".into()).await.unwrap();
        assert!(ids.is_empty());
        assert!(
            matches!(&store.transitions[0], Transition::Delete { files, .. } if files.pending == vec!["external"])
        );
        // Persist an interrupted batch before either file or cache work completes.
        let revision = store.transitions[0].revision();
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: id.clone(),
                revision,
                phase: Phase::Files,
                progress: Progress {
                    pending: vec!["a".into(), "external".into(), "missing".into()],
                    ..Default::default()
                },
            })
            .await
            .unwrap();
        db.replace_documents_table().await.unwrap();
        writer.shutdown().await;
        drop(db);
        drop(writer);
        let reopened = self::writer(dir.path());
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &reopened.lock())
            .await
            .unwrap();
        recover(&reopened, &db).await;
        let store = Tags::read(dir.path()).await.unwrap();
        assert!(!store.tags.iter().any(|tag| tag.name == "Research"));
        assert!(store.transitions.is_empty());
        assert_eq!(
            entries::read_entry_tags(dir.path(), "a").await.unwrap(),
            vec!["Other"]
        );
        assert!(
            entries::read_entry_tags(dir.path(), "external")
                .await
                .unwrap()
                .is_empty()
        );
        reopened.shutdown().await;
    }

    #[tokio::test]
    async fn tag_delete_missed_labels_create_new_identity_only_after_retirement() {
        let dir = tempfile::tempdir().unwrap();
        entry(dir.path(), "known", "Research");
        entry(dir.path(), "missed", "Research");
        let writer = writer(dir.path());
        let db = index(&writer, "known").await;
        let id = Tags::read(dir.path()).await.unwrap().tags[0].id.clone();
        writer.delete_tag(id.clone()).await.unwrap();
        resume(&writer, &db).await.unwrap();
        assert!(Tags::read(dir.path()).await.unwrap().tags.is_empty());
        assert_eq!(
            entries::read_entry_tags(dir.path(), "missed")
                .await
                .unwrap(),
            vec!["Research"]
        );
        recover(&writer, &db).await;
        let tags = Tags::read(dir.path()).await.unwrap();
        assert_eq!(tags.tags.len(), 1);
        assert_eq!(tags.tags[0].name, "Research");
        assert_ne!(tags.tags[0].id, id);
        // Old queued IDs cannot become the new definition or resurrect the old one.
        let mut stale = vec![id.clone(), tags.tags[0].id.clone()];
        db.retain_current_tag_ids(&mut stale).await.unwrap();
        assert_eq!(stale, vec![tags.tags[0].id.clone()]);
        let empty = writer.create_tag("Unassigned".into()).await.unwrap().tag;
        writer.delete_tag(empty.id.clone()).await.unwrap();
        assert!(!step(&writer, &db, &empty.id).await.unwrap());
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_delete_failed_file_batch_remains_durable_for_retry() {
        let dir = tempfile::tempdir().unwrap();
        entry(dir.path(), "a", "Research");
        let writer = writer(dir.path());
        let db = index(&writer, "a").await;
        let id = Tags::read(dir.path()).await.unwrap().tags[0].id.clone();
        writer.delete_tag(id.clone()).await.unwrap();
        std::fs::write(
            crate::library::entry_path(dir.path(), "a"),
            "---\ntags: [\n---\nBody",
        )
        .unwrap();
        assert!(step(&writer, &db, &id).await.is_err());
        let store = Tags::read(dir.path()).await.unwrap();
        assert!(
            matches!(&store.transitions[0], Transition::Delete { files, index, .. } if files.pending == vec!["a"] && index.pending == vec!["a"])
        );
        assert_eq!(
            db.find_entry_by_id("a").await.unwrap().unwrap().tags,
            vec![id.clone()]
        );
        entry(dir.path(), "a", "Research, Added");
        resume(&writer, &db).await.unwrap();
        assert_eq!(
            entries::read_entry_tags(dir.path(), "a").await.unwrap(),
            vec!["Added"]
        );
        assert!(Tags::read(dir.path()).await.unwrap().transitions.is_empty());
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_delete_limits_index_batches_and_skips_missing_or_unrelated_sources() {
        let dir = tempfile::tempdir().unwrap();
        entry(dir.path(), "base", "Research");
        entry(dir.path(), "unrelated", "Other");
        let writer = writer(dir.path());
        let db = index(&writer, "base").await;
        let before = db.find_entry_by_id("base").await.unwrap().unwrap();
        let id = before.tags[0].clone();
        let article = articles::read_article(dir.path(), "base").await.unwrap();
        let mut rows = Vec::new();
        for i in 0..1030 {
            let mut row = EmbeddingEntry::from_article(&article, None, vec![id.clone()]);
            row.id = format!("missing-{i:04}");
            rows.push(row);
        }
        let mut row = EmbeddingEntry::from_article(&article, None, vec![id.clone()]);
        row.id = "unrelated".into();
        rows.push(row);
        db.create_batch(rows).await.unwrap();
        writer.delete_tag(id.clone()).await.unwrap();
        assert!(step(&writer, &db, &id).await.unwrap());
        assert_eq!(db.count_tag_unread(&[id.clone()]).await.unwrap(), 8);
        resume(&writer, &db).await.unwrap();
        assert_eq!(db.count_tag_unread(&[id]).await.unwrap(), 0);
        assert_eq!(
            entries::read_entry_tags(dir.path(), "unrelated")
                .await
                .unwrap(),
            vec!["Other"]
        );
        assert!(db.find_entry_by_id("unrelated").await.unwrap().is_some());
        writer.shutdown().await;
    }

    /// Every unfinished change, on live, trashed, unindexed, and annotated files.
    #[tokio::test]
    async fn deleting_the_index_does_not_bring_back_a_tag_that_was_changing() {
        let dir = tempfile::tempdir().unwrap();
        let trash = crate::library::trash_dir(dir.path());
        entry(dir.path(), "a", "Deleted, Renamed, Losing, Winning, Other");
        entry(dir.path(), "unindexed", "deleted, renamed, losing");
        entry(&trash, "trashed", "Deleted, Renamed, Losing");
        entry(dir.path(), "annotated", "Other");
        let writer = writer(dir.path());
        let db = index(&writer, "a").await;
        writer.resolve_entry_tags("trashed".into()).await.unwrap();
        let store = Tags::read(dir.path()).await.unwrap();
        let id = |name: &str| {
            let tag = store.tags.iter().find(|tag| tag.name == name);
            tag.unwrap().id.clone()
        };
        let (deleted, renamed) = (id("Deleted"), id("Renamed"));
        let (losing, winning) = (id("Losing"), id("Winning"));
        writer
            .add_annotation(
                Tier::Interactive,
                "annotated".into(),
                crate::types::Annotation {
                    tag_ids: Default::default(),
                    id: "highlight".into(),
                    tags: vec![],
                    title: "Exact".into(),
                    reference: "annotated".into(),
                    text: vec!["Exact".into()],
                    occurrence: vec![0],
                    color: "yellow".into(),
                    comment: None,
                    created_at: "2026-01-01T00:00:00Z".into(),
                },
            )
            .await
            .unwrap();
        writer
            .set_annotation_tag(
                "annotated".into(),
                "highlight".into(),
                deleted.clone(),
                true,
            )
            .await
            .unwrap();

        writer.delete_tag(deleted.clone()).await.unwrap();
        writer
            .mutate_tags(Mutation::Rename {
                id: renamed.clone(),
                name: "New name".into(),
            })
            .await
            .unwrap();
        let merging = crate::tags::merge::begin(&writer, &db, losing, winning, None)
            .await
            .unwrap()
            .merging
            .remove(0);

        patch_files(&writer).await.unwrap();
        assert_eq!(Tags::read(dir.path()).await.unwrap().transitions.len(), 3);
        drop(db);
        EmbeddingsDb::delete_index_directory(&LibraryLocation::local(dir.path()), &writer.lock())
            .unwrap();
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        recover(&writer, &db).await;

        let store = Tags::read(dir.path()).await.unwrap();
        assert!(store.transitions.is_empty());
        let mut names: Vec<_> = store.tags.iter().map(|tag| tag.name.as_str()).collect();
        names.sort();
        let mut expected = vec!["New name", "Other", merging.destination_name.as_str()];
        expected.sort();
        assert_eq!(names, expected);
        assert_eq!(store.tag(&renamed).unwrap().name, "New name");
        assert!(store.tag(&merging.survivor_id).is_ok());
        for (root, entry) in [
            (dir.path(), "a"),
            (dir.path(), "unindexed"),
            (dir.path(), "annotated"),
            (trash.as_path(), "trashed"),
        ] {
            let raw = std::fs::read_to_string(crate::library::entry_path(root, entry))
                .unwrap()
                .to_lowercase();
            for old in ["deleted", "renamed", "losing"] {
                assert!(!raw.contains(old), "{entry} keeps {old}:\n{raw}");
            }
            assert!(raw.ends_with("exact **body**\n"));
        }
        writer.shutdown().await;
    }
}
