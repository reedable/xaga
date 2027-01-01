//! Merge acceptance runs on the indexing service so populations share one write order.
use super::{Mutation, TagSnapshot, TagsError};
use crate::{
    embeddings::EmbeddingsDb,
    library_writer::{LibraryWriter, WriterError},
};

/// What the user confirmed: the identity to be retired and the folders using it.
#[derive(Debug, Clone)]
pub struct MergeImpact {
    pub losing_id: String,
    pub smart_folder_ids: Vec<String>,
}

/// The identity a merge accepted now would retire.
pub(crate) async fn losing_id(
    db: &EmbeddingsDb,
    source: &str,
    destination: &str,
) -> Result<String, WriterError> {
    let (source_count, destination_count) = populations(db, source, destination).await?;
    Ok(retired(source, destination, source_count, destination_count).to_string())
}

/// The larger indexed population survives; the destination wins ties.
fn retired<'a>(
    source: &'a str,
    destination: &'a str,
    source_count: u64,
    destination_count: u64,
) -> &'a str {
    if source_count > destination_count {
        destination
    } else {
        source
    }
}

async fn populations(
    db: &EmbeddingsDb,
    source: &str,
    destination: &str,
) -> Result<(u64, u64), WriterError> {
    Ok((
        db.count_tag_assignments(source)
            .await
            .map_err(index_error)?,
        db.count_tag_assignments(destination)
            .await
            .map_err(index_error)?,
    ))
}

pub(crate) async fn begin(
    writer: &LibraryWriter,
    db: &EmbeddingsDb,
    source: String,
    destination: String,
    confirmed: Option<&MergeImpact>,
) -> Result<TagSnapshot, WriterError> {
    // No other cache job can run between these counts and the durable choice.
    let (source_count, destination_count) = populations(db, &source, &destination).await?;
    if let Some(confirmed) = confirmed {
        let losing = retired(&source, &destination, source_count, destination_count);
        if losing != confirmed.losing_id {
            return Err(TagsError::ImpactChanged.into());
        }
        crate::smart_folders::require_impact(
            writer.library_dir(),
            None,
            Some(losing),
            &confirmed.smart_folder_ids,
        )
        .await
        .map_err(|error| match error {
            crate::smart_folders::SmartFolderError::ImpactChanged => TagsError::ImpactChanged,
            error => TagsError::Invalid(error.to_string()),
        })?;
    }
    Ok(writer
        .mutate_tags(Mutation::Merge {
            source,
            destination,
            source_count,
            destination_count,
        })
        .await?
        .snapshot())
}

fn index_error(error: crate::embeddings::EmbeddingsError) -> WriterError {
    TagsError::Invalid(error.to_string()).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{
        embeddings::EmbeddingEntry,
        persistence::{articles, entries},
        tags::{Phase, Progress, Tags, Transition, conversion},
        types::EntityFilter,
    };
    use std::path::Path;

    fn entry(dir: &Path, id: &str, names: &str) {
        let path = crate::library::entry_path(dir, id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("---\nsource: https://example.org/{id}\ntitle: Saved\ncustom: retained\nis_unread: true\ncolor: blue\ntags: [{names}]\n---\n\nExact **body**\n")).unwrap();
    }
    fn writer(dir: &Path) -> LibraryWriter {
        LibraryWriter::start(
            LibraryLocation::local(dir),
            crate::library::acquire_lock(&LibraryLocation::local(dir)).unwrap(),
        )
    }
    async fn fixture(
        source_wins: bool,
    ) -> (
        tempfile::TempDir,
        LibraryWriter,
        EmbeddingsDb,
        String,
        String,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let writer = writer(dir.path());
        let source = writer.create_tag("Research".into()).await.unwrap().tag.id;
        let destination = writer.create_tag("Work".into()).await.unwrap().tag.id;
        writer.create_tag("Other".into()).await.unwrap();
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        let mut rows = Vec::new();
        for (id, names) in [
            ("source", "Research, Other"),
            ("destination", "Work"),
            ("both", "Research, Work, RESEARCH"),
        ] {
            entry(dir.path(), id, names);
            let article = articles::read_article(dir.path(), id).await.unwrap();
            let (_, tags) = writer.resolve_entry_tags(id.into()).await.unwrap();
            let mut row = EmbeddingEntry::from_article(&article, Some(vec![0.25; 384]), tags);
            row.is_favorite = true;
            rows.push(row);
        }
        if source_wins {
            entry(dir.path(), "extra", "Research");
            let article = articles::read_article(dir.path(), "extra").await.unwrap();
            rows.push(EmbeddingEntry::from_article(
                &article,
                None,
                vec![source.clone()],
            ));
        }
        db.create_batch(rows).await.unwrap();
        (dir, writer, db, source, destination)
    }
    #[tokio::test]
    async fn merge_is_refused_when_the_confirmed_impact_is_out_of_date() {
        let (dir, writer, db, source, destination) = fixture(true).await;
        let path = crate::library::tags_path(dir.path());
        let before = std::fs::read(&path).unwrap();
        // The larger source population survives, so the destination is retired.
        for confirmed in [
            MergeImpact {
                losing_id: source.clone(),
                smart_folder_ids: vec![],
            },
            MergeImpact {
                losing_id: destination.clone(),
                smart_folder_ids: vec!["folder".into()],
            },
        ] {
            let refused = begin(
                &writer,
                &db,
                source.clone(),
                destination.clone(),
                Some(&confirmed),
            )
            .await;
            assert!(matches!(
                refused,
                Err(WriterError::Tags(TagsError::ImpactChanged))
            ));
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        assert_eq!(
            losing_id(&db, &source, &destination).await.unwrap(),
            destination
        );
        let confirmed = MergeImpact {
            losing_id: destination.clone(),
            smart_folder_ids: vec![],
        };
        begin(&writer, &db, source, destination, Some(&confirmed))
            .await
            .unwrap();
        writer.shutdown().await;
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
    async fn tag_merge_preserves_union_and_destination_name_with_either_survivor() {
        for source_wins in [false, true] {
            let (dir, writer, db, source, destination) = fixture(source_wins).await;
            let before = db.find_entry_by_id("both").await.unwrap().unwrap();
            let snapshot = begin(&writer, &db, source.clone(), destination.clone(), None)
                .await
                .unwrap();
            let merge = &snapshot.merging[0];
            let survivor = if source_wins { &source } else { &destination };
            assert_eq!(&merge.survivor_id, survivor);
            assert_eq!(
                snapshot
                    .tags
                    .iter()
                    .filter(|tag| tag.name == "Work")
                    .count(),
                1
            );
            assert!(snapshot.tags.iter().all(|tag| tag.name != "Research"));
            let group = vec![source.clone(), destination.clone()];
            assert_eq!(
                db.list_tag_entity_groups(&[group.clone()], EntityFilter::All)
                    .await
                    .unwrap()
                    .len(),
                if source_wins { 4 } else { 3 }
            );
            assert_eq!(
                db.count_tag_group_unread(&[group]).await.unwrap(),
                if source_wins { 4 } else { 3 }
            );
            assert!(
                writer
                    .rename_tag(source.clone(), "Changed".into())
                    .await
                    .is_err()
            );
            assert!(writer.delete_tag(destination.clone()).await.is_err());
            assert!(
                begin(&writer, &db, source.clone(), destination.clone(), None)
                    .await
                    .is_err()
            );
            entry(dir.path(), "new", "Other");
            let change = writer
                .set_entry_tag("new".into(), merge.losing_id().into(), true)
                .await
                .unwrap();
            assert_eq!(&change.tag_id, survivor);
            assert_eq!(
                entries::read_entry_tags(dir.path(), "new").await.unwrap(),
                vec!["Other", "Work"]
            );
            conversion::resume(&writer, &db).await.unwrap();
            for id in ["source", "destination", "both"] {
                let names = entries::read_entry_tags(dir.path(), id).await.unwrap();
                assert_eq!(
                    names.iter().filter(|name| name.as_str() == "Work").count(),
                    1
                );
                assert!(
                    names
                        .iter()
                        .all(|name| !name.eq_ignore_ascii_case("Research"))
                );
                let raw =
                    std::fs::read_to_string(crate::library::entry_path(dir.path(), id)).unwrap();
                assert!(raw.contains("custom: retained"));
                assert!(raw.ends_with("Exact **body**\n"));
            }
            let after = db.find_entry_by_id("both").await.unwrap().unwrap();
            assert_eq!(after.tags, vec![survivor.clone()]);
            assert_eq!(after.vector, before.vector);
            assert_eq!(after.color, before.color);
            assert_eq!(after.is_unread, before.is_unread);
            assert_eq!(after.is_favorite, before.is_favorite);
            let store = Tags::read(dir.path()).await.unwrap();
            assert!(store.transitions.is_empty());
            assert_eq!(
                store
                    .tags
                    .iter()
                    .find(|tag| &tag.id == survivor)
                    .unwrap()
                    .name,
                "Work"
            );
            assert!(!conversion::step(&writer, &db, &source).await.unwrap());
            writer.shutdown().await;
        }
    }

    #[tokio::test]
    async fn tag_merge_pending_files_survive_cache_rebuild_and_discovery_reserves_old_labels() {
        let (dir, writer, mut db, source, destination) = fixture(true).await;
        begin(&writer, &db, source.clone(), destination.clone(), None)
            .await
            .unwrap();
        entry(dir.path(), "external", "Research, Work");
        let (store, ids) = writer.resolve_entry_tags("external".into()).await.unwrap();
        assert_eq!(ids, vec![source.clone()]);
        let revision = store.transitions[0].revision();
        assert!(
            matches!(&store.transitions[0], Transition::Merge { files, .. } if files.pending == vec!["external"])
        );
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: source.clone(),
                revision,
                phase: Phase::Files,
                progress: Progress {
                    pending: vec![
                        "source".into(),
                        "destination".into(),
                        "both".into(),
                        "extra".into(),
                        "external".into(),
                        "missing".into(),
                    ],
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
        assert!(store.transitions.is_empty());
        assert_eq!(
            store.tags.iter().find(|tag| tag.name == "Work").unwrap().id,
            source
        );
        assert!(
            !store
                .tags
                .iter()
                .any(|tag| tag.name == "Research" || tag.id == destination)
        );
        assert_eq!(
            entries::read_entry_tags(dir.path(), "external")
                .await
                .unwrap(),
            vec!["Work"]
        );
        reopened.shutdown().await;
    }

    #[tokio::test]
    async fn tag_merge_failed_batch_retries_and_missed_label_creates_new_identity_after_retirement()
    {
        let (dir, writer, db, source, destination) = fixture(false).await;
        entry(dir.path(), "missed", "Research");
        begin(&writer, &db, source.clone(), destination.clone(), None)
            .await
            .unwrap();
        std::fs::write(
            crate::library::entry_path(dir.path(), "source"),
            "---\ntags: [\n---\nBody",
        )
        .unwrap();
        assert!(conversion::step(&writer, &db, &source).await.is_err());
        let store = Tags::read(dir.path()).await.unwrap();
        assert!(
            matches!(&store.transitions[0], Transition::Merge { files, index, .. } if !files.pending.is_empty() && files.pending == index.pending)
        );
        assert_eq!(db.count_tag_assignments(&source).await.unwrap(), 2);
        entry(dir.path(), "source", "Research, Other");
        conversion::resume(&writer, &db).await.unwrap();
        assert!(
            !Tags::read(dir.path())
                .await
                .unwrap()
                .tags
                .iter()
                .any(|tag| tag.name == "Research")
        );
        recover(&writer, &db).await;
        let store = Tags::read(dir.path()).await.unwrap();
        let recreated = store
            .tags
            .iter()
            .find(|tag| tag.name == "Research")
            .unwrap();
        assert_ne!(recreated.id, source);
        assert_ne!(recreated.id, destination);
        assert_eq!(
            entries::read_entry_tags(dir.path(), "missed")
                .await
                .unwrap(),
            vec!["Research"]
        );
        writer.shutdown().await;
    }

    fn tag_favorite(id: &str) -> crate::favorites::FavoriteTarget {
        crate::favorites::FavoriteTarget::Tag { id: id.into() }
    }
    fn feed_favorite(id: &str) -> crate::favorites::FavoriteTarget {
        crate::favorites::FavoriteTarget::Feed { id: id.into() }
    }

    #[tokio::test]
    async fn tag_merge_replaces_favorites_with_one_favorite_on_the_survivor_in_the_destination_place()
     {
        // (source favorited, destination favorited) with either tag surviving.
        for source_wins in [false, true] {
            for (source_favorite, destination_favorite) in
                [(true, true), (true, false), (false, true), (false, false)]
            {
                let (dir, writer, db, source, destination) = fixture(source_wins).await;
                let survivor = if source_wins { &source } else { &destination };
                // Favorites the merge must leave alone surround the tag favorites.
                writer
                    .set_favorite(feed_favorite("first"), true)
                    .await
                    .unwrap();
                if source_favorite {
                    writer
                        .set_favorite(tag_favorite(&source), true)
                        .await
                        .unwrap();
                }
                writer
                    .set_favorite(feed_favorite("middle"), true)
                    .await
                    .unwrap();
                if destination_favorite {
                    writer
                        .set_favorite(tag_favorite(&destination), true)
                        .await
                        .unwrap();
                }
                writer
                    .set_favorite(feed_favorite("last"), true)
                    .await
                    .unwrap();
                begin(&writer, &db, source.clone(), destination.clone(), None)
                    .await
                    .unwrap();
                // The favorites change only when the conversion reaches its final step.
                assert_eq!(
                    crate::favorites::Favorites::read(dir.path())
                        .await
                        .unwrap()
                        .targets()[1..]
                        .iter()
                        .filter(|target| matches!(
                            target,
                            crate::favorites::FavoriteTarget::Tag { .. }
                        ))
                        .count(),
                    usize::from(source_favorite) + usize::from(destination_favorite)
                );
                conversion::resume(&writer, &db).await.unwrap();
                let mut expected = vec![feed_favorite("first")];
                if source_favorite && destination_favorite {
                    // The destination's place is kept, and the other favorite is removed.
                    expected.extend([feed_favorite("middle"), tag_favorite(survivor)]);
                } else if source_favorite {
                    expected.extend([tag_favorite(survivor), feed_favorite("middle")]);
                } else if destination_favorite {
                    expected.extend([feed_favorite("middle"), tag_favorite(survivor)]);
                } else {
                    expected.push(feed_favorite("middle"));
                }
                expected.push(feed_favorite("last"));
                assert_eq!(
                    crate::favorites::Favorites::read(dir.path())
                        .await
                        .unwrap()
                        .targets(),
                    expected,
                    "source_wins={source_wins} source={source_favorite} destination={destination_favorite}"
                );
                writer.shutdown().await;
            }
        }
    }

    #[tokio::test]
    async fn tag_merge_replaces_the_losing_tag_in_smart_folders_with_the_survivor() {
        for source_wins in [false, true] {
            let (dir, writer, db, source, destination) = fixture(source_wins).await;
            let (survivor, losing) = if source_wins {
                (&source, &destination)
            } else {
                (&destination, &source)
            };
            let other = Tags::read(dir.path()).await.unwrap().tags[2].id.clone();
            write_folders(
                dir.path(),
                &[
                    ("losing", &[losing, &other]),
                    ("both", &[&other, losing, survivor]),
                    ("survivor", &[survivor]),
                    ("none", &[&other]),
                ],
            );
            begin(&writer, &db, source.clone(), destination.clone(), None)
                .await
                .unwrap();
            conversion::resume(&writer, &db).await.unwrap();
            assert!(Tags::read(dir.path()).await.unwrap().transitions.is_empty());
            assert_eq!(
                folder_tags(dir.path()),
                vec![
                    ("losing".into(), vec![survivor.clone(), other.clone()]),
                    ("both".into(), vec![other.clone(), survivor.clone()]),
                    ("survivor".into(), vec![survivor.clone()]),
                    ("none".into(), vec![other]),
                ]
            );
            writer.shutdown().await;
        }
    }

    #[tokio::test]
    async fn tag_merge_folder_update_is_repeatable_after_an_interruption_before_retirement() {
        let (dir, original, db, source, destination) = fixture(true).await;
        write_folders(dir.path(), &[("folder", &[&destination])]);
        begin(&original, &db, source.clone(), destination.clone(), None)
            .await
            .unwrap();
        // The folder update committed, then the process stopped before Finish.
        original
            .retire_smart_folder_tag(destination.clone(), Some(source.clone()))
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
        conversion::resume(&reopened, &db).await.unwrap();
        assert!(Tags::read(dir.path()).await.unwrap().transitions.is_empty());
        assert_eq!(
            folder_tags(dir.path()),
            vec![("folder".into(), vec![source])]
        );
        reopened.shutdown().await;
    }

    #[tokio::test]
    async fn tag_merge_favorite_update_is_repeatable_after_an_interruption_before_retirement() {
        let (dir, original, db, source, destination) = fixture(true).await;
        original
            .set_favorite(tag_favorite(&source), true)
            .await
            .unwrap();
        begin(&original, &db, source.clone(), destination.clone(), None)
            .await
            .unwrap();
        // The favorite update committed, then the process stopped before Finish.
        original
            .merge_tag_favorites(source.clone(), destination.clone(), source.clone())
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
        conversion::resume(&reopened, &db).await.unwrap();
        assert!(Tags::read(dir.path()).await.unwrap().transitions.is_empty());
        assert_eq!(
            crate::favorites::Favorites::read(dir.path())
                .await
                .unwrap()
                .targets(),
            vec![tag_favorite(&source)]
        );
        reopened.shutdown().await;
    }

    #[tokio::test]
    async fn tag_merge_resumes_after_index_commit_and_rejects_stale_checkpoints() {
        let (dir, writer, mut db, source, destination) = fixture(false).await;
        begin(&writer, &db, source.clone(), destination.clone(), None)
            .await
            .unwrap();
        let pending = vec!["source".into(), "both".into()];
        for (revision, phase) in [(0, Phase::Files), (1, Phase::Index)] {
            writer
                .mutate_tags(Mutation::Checkpoint {
                    id: source.clone(),
                    revision,
                    phase,
                    progress: Progress {
                        pending: pending.clone(),
                        ..Default::default()
                    },
                })
                .await
                .unwrap();
        }
        for id in &pending {
            writer
                .patch_tag_labels(
                    id.clone(),
                    vec!["Research".into(), "Work".into()],
                    Some("Work".into()),
                )
                .await
                .unwrap();
        }
        db.update_tag_batch(&source, Some(&destination), &pending)
            .await
            .unwrap();
        writer
            .mutate_tags(Mutation::Checkpoint {
                id: source.clone(),
                revision: 2,
                phase: Phase::Files,
                progress: Progress::default(),
            })
            .await
            .unwrap();
        // Discovery interrupts the old worker and adds a file missing from the index.
        entry(dir.path(), "external", "Research");
        writer.resolve_entry_tags("external".into()).await.unwrap();
        assert!(matches!(
            writer
                .mutate_tags(Mutation::Finish {
                    id: source.clone(),
                    revision: 3
                })
                .await,
            Err(WriterError::Tags(TagsError::Stale))
        ));
        // The file and index pending lists now differ. Both must survive a missing cache.
        entry(dir.path(), "source", "Research");
        db.replace_documents_table().await.unwrap();
        conversion::resume(&writer, &db).await.unwrap();
        assert_eq!(
            entries::read_entry_tags(dir.path(), "source")
                .await
                .unwrap(),
            vec!["Work"]
        );
        assert!(Tags::read(dir.path()).await.unwrap().transitions.is_empty());
        assert_eq!(
            entries::read_entry_tags(dir.path(), "external")
                .await
                .unwrap(),
            vec!["Work"]
        );
        assert_eq!(db.count_tag_assignments(&source).await.unwrap(), 0);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_merge_waits_for_existing_transitions_and_handles_unassigned_ties() {
        let (dir, writer, db, source, destination) = fixture(false).await;
        writer
            .mutate_tags(Mutation::Rename {
                id: destination.clone(),
                name: "Weekend".into(),
            })
            .await
            .unwrap();
        assert!(matches!(
            begin(&writer, &db, source.clone(), destination.clone(), None).await,
            Err(WriterError::Tags(TagsError::Busy))
        ));
        writer.wait_for_indexed_renames().await.unwrap();
        begin(&writer, &db, source.clone(), destination, None)
            .await
            .unwrap();
        conversion::resume(&writer, &db).await.unwrap();
        let a = writer.create_tag("Empty A".into()).await.unwrap().tag;
        let b = writer.create_tag("Empty B".into()).await.unwrap().tag;
        let status = begin(&writer, &db, a.id.clone(), b.id.clone(), None)
            .await
            .unwrap();
        assert_eq!(status.merging[0].survivor_id, b.id);
        assert!(!conversion::step(&writer, &db, &a.id).await.unwrap());
        assert!(Tags::read(dir.path()).await.unwrap().transitions.is_empty());
        writer.shutdown().await;
    }

    #[tokio::test]
    #[ignore = "explicit two-million-row merge batch measurement"]
    async fn tag_merge_at_design_scale() {
        use std::time::Instant;
        let total: usize = std::env::var("XAGA_TAG_MERGE_SCALE_ROWS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(2_000_000);
        assert!(total >= 4096 && total % 4 == 0);
        let dir = tempfile::tempdir().unwrap();
        let writer = writer(dir.path());
        let source = writer.create_tag("Research".into()).await.unwrap().tag.id;
        let destination = writer.create_tag("Work".into()).await.unwrap().tag.id;
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        entry(dir.path(), "template", "Research");
        let mut article = articles::read_article(dir.path(), "template")
            .await
            .unwrap();
        let build = Instant::now();
        let mut rows = Vec::new();
        for i in 0..total {
            let id = format!("entry-{i:07}");
            let (names, tags) = match i % 4 {
                0 | 1 => ("Research", vec![source.clone()]),
                2 => ("Work", vec![destination.clone()]),
                _ => ("Research, Work", vec![source.clone(), destination.clone()]),
            };
            if i < 3072 {
                entry(dir.path(), &id, names);
            }
            article.meta.id = id;
            rows.push(EmbeddingEntry::from_article(&article, None, tags));
            if rows.len() == 8192 || i + 1 == total {
                db.create_batch(std::mem::take(&mut rows)).await.unwrap();
                if (i + 1) % (8192 * 50) == 0 {
                    db.maintain().await.unwrap();
                    eprintln!(
                        "merge_scale built={} elapsed_s={:.2}",
                        i + 1,
                        build.elapsed().as_secs_f64()
                    );
                }
            }
        }
        db.maintain().await.unwrap();
        eprintln!(
            "merge_scale total={total} build_s={:.3}",
            build.elapsed().as_secs_f64()
        );
        let start = Instant::now();
        let snapshot = begin(&writer, &db, source.clone(), destination.clone(), None)
            .await
            .unwrap();
        eprintln!(
            "merge_scale total={total} acceptance_ms={}",
            start.elapsed().as_millis()
        );
        assert_eq!(snapshot.merging[0].survivor_id, source);
        for batch in 0..3 {
            let start = Instant::now();
            assert!(conversion::step(&writer, &db, &source).await.unwrap());
            eprintln!(
                "merge_scale total={total} batch={batch} entries=1024 elapsed_ms={}",
                start.elapsed().as_millis()
            );
            let remaining = db.count_tag_assignments(&destination).await.unwrap();
            assert_eq!(remaining, (total / 2 - (batch + 1) * 512) as u64);
        }
        assert_eq!(
            entries::read_entry_tags(dir.path(), "entry-0000000")
                .await
                .unwrap(),
            vec!["Work"]
        );
        assert_eq!(
            entries::read_entry_tags(dir.path(), "entry-0000003")
                .await
                .unwrap(),
            vec!["Work"]
        );
        writer.shutdown().await;
    }
}
