use super::*;
use crate::tags::{Progress, Tag, Transition};

fn write(path: &Path, contents: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

async fn save(writer: &LibraryWriter, id: &str, criteria: Criteria) {
    let folder = SmartFolder {
        id: id.into(),
        name: "  My folder  ".into(),
        criteria,
    };
    let created = writer
        .edit_smart_folder(SmartFolderEdit::Create {
            folder: folder.clone(),
        })
        .await;
    if created.is_err() {
        writer
            .edit_smart_folder(SmartFolderEdit::Save { folder })
            .await
            .unwrap();
    }
}

async fn evaluate_saved(
    dir: &Path,
    id: &str,
    include_entities: bool,
    writer: Option<&LibraryWriter>,
) -> Result<Evaluation, SmartFolderError> {
    evaluate(dir, read(dir, id).await?, include_entities, writer).await
}

#[tokio::test]
async fn evaluates_topic_tag_color_state_and_dates_against_saved_entities() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let url = "https://example.org/document";
    let id = crate::util::url_hash12(url);
    let entry = id.as_str();
    let resource = library::resource_reference(entry);
    write(
        &library::entry_path(dir, entry),
        format!(
            "---\nid: \"{entry}\"\nsource: {url}\nreference: {resource}\ntitle: Paper\ncreated: 2026-01-01\npublished: 2026-02-01\nupdated: 2026-03-01\nis_unread: true\ncolor: red\ntags: [Research]\nannotations:\n  - id: note\n    text: [Passage]\n    occurrence: [0]\n    color: red\n    created_at: '2026-03-01'\n    tags: [Research]\n---\nBody\n"
        ),
    );
    write(
        &library::pdf_path(dir, &crate::util::url_hash12(url)),
        b"%PDF-1.7\n",
    );
    for id in ["first", "second"] {
        write(
            &library::topic_path(dir, id),
            format!("---\nid: {id}\ntitle: Original Topic\n---\n"),
        );
    }
    let tag = writer.create_tag("Research".into()).await.unwrap().tag;
    let db = crate::embeddings::EmbeddingsDb::open_writer(dir, &writer.lock())
        .await
        .unwrap();
    let article = crate::persistence::articles::read_article(dir, entry)
        .await
        .unwrap();
    let mut vector = vec![0.0; 384];
    vector[0] = 1.0;
    use crate::embeddings::db::EmbeddingEntry;
    for id in ["first", "second"] {
        let topic = crate::persistence::topics::read_topic(dir, id)
            .await
            .unwrap();
        db.upsert(EmbeddingEntry::from_topic(&topic, Some(vector.clone())))
            .await
            .unwrap();
    }
    db.upsert(EmbeddingEntry::from_article(
        &article,
        Some(vector.clone()),
        vec![tag.id.clone()],
    ))
    .await
    .unwrap();
    let mut annotation = crate::embeddings::pipeline::annotation_embedding_entry(
        &article.meta,
        &article.annotations[0],
        Vec::new(),
        Some(vector),
    );
    annotation.tags.push(tag.id.clone());
    db.upsert(annotation).await.unwrap();
    let mut criteria = Criteria {
        topic_ids: vec!["first".into(), "second".into()],
        tag_ids: vec![tag.id.clone()],
        colors: vec!["red".into(), "violet".into()],
        date_range: Some(DateRange::Absolute {
            first: NaiveDate::from_ymd_opt(2026, 2, 28).unwrap(),
            last: NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
        }),
        ..Criteria::default()
    };
    save(&writer, "folder", criteria.clone()).await;
    let found = evaluate_saved(dir, "folder", true, None).await.unwrap();
    assert_eq!(found.unread_count, 1);
    assert_eq!(found.saved_count, 2);
    assert_eq!(
        found
            .entities
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        [entry, "note"]
    );
    assert_eq!(found.topic_names["second"], "Original Topic");
    assert_eq!(found.tag_names[&tag.id], "Research");
    let effective = crate::domain::effective_at(&found.entities[0]).unwrap();
    assert_eq!(effective.to_rfc3339(), "2026-03-01T00:00:00+00:00");

    writer
        .edit_topic_meta(
            crate::library_writer::Tier::Interactive,
            "second".into(),
            "Renamed Topic".into(),
            String::new(),
            None,
        )
        .await
        .unwrap();
    let (events, _) = flume::unbounded();
    let (annotations, _) = flume::unbounded();
    crate::embeddings::sync_entry_row(&article, &db, &events, &flume::unbounded().0, &annotations)
        .await
        .unwrap();
    let updates = writer.subscribe_to_tag_updates();
    writer
        .rename_tag(tag.id.clone(), "Renamed Tag".into())
        .await
        .unwrap();

    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        loop {
            let update = updates.recv_async().await.unwrap().unwrap();
            if update.renaming.is_empty()
                && Tags::read(dir)
                    .await
                    .unwrap()
                    .snapshot()
                    .renaming
                    .is_empty()
            {
                break;
            }
        }
    })
    .await
    .unwrap();

    let count = evaluate_saved(dir, "folder", false, None).await.unwrap();
    assert_eq!(count.unread_count, 1);
    assert_eq!(count.saved_count, 2);
    assert!(count.entities.is_empty());
    assert_eq!(count.topic_names["second"], "Renamed Topic");
    assert_eq!(count.tag_names[&tag.id], "Renamed Tag");

    criteria.read_status = Some(ReadStatus::Read);
    criteria.document_type = Some(DocumentType::Text);
    save(&writer, "folder", criteria.clone()).await;
    let found = evaluate_saved(dir, "folder", true, None).await.unwrap();
    assert_eq!(found.unread_count, 0);
    assert_eq!(found.saved_count, 1);
    assert_eq!(found.entities[0].id, "note");
    assert_eq!(found.entities.len(), 1);
    // A count request for a read-status folder walks the saved files as well.
    let count = evaluate_saved(dir, "folder", false, None).await.unwrap();
    assert_eq!((count.unread_count, count.saved_count), (0, 1));

    criteria.read_status = Some(ReadStatus::Unread);
    criteria.document_type = Some(DocumentType::Pdf);
    save(&writer, "folder", criteria).await;
    let found = evaluate_saved(dir, "folder", true, None).await.unwrap();
    assert_eq!(found.entities.len(), 1);
    assert_eq!(found.entities[0].id, entry);
    assert_eq!(found.unread_count, 1);
    assert_eq!(found.saved_count, 1);

    let path = library::smart_folders_path(dir);
    let before = std::fs::read(&path).unwrap();
    std::fs::remove_file(library::topic_path(dir, "second")).unwrap();
    assert!(matches!(
        evaluate_saved(dir, "folder", true, None).await,
        Err(SmartFolderError::MissingCriteria { topic_ids, tag_ids })
            if topic_ids == ["second"] && tag_ids.is_empty()
    ));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(
        list_referencing(dir, Some("second"), None).await.unwrap()[0].name,
        "  My folder  "
    );
    writer.shutdown().await;
}

#[tokio::test]
async fn saved_count_matches_the_saved_articles_and_annotations_the_list_shows() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let article = |url: &str, extra: &str| {
        let id = crate::util::url_hash12(url);
        write(
            &library::entry_path(dir, &id),
            format!(
                "---\nid: \"{id}\"\nsource: {url}\ntitle: Article\ncreated: 2026-01-01\n{extra}---\nBody\n"
            ),
        );
    };
    article("https://example.org/plain", "");
    article("https://example.org/colored", "color: red\n");
    article(
        "https://example.org/annotated",
        "annotations:\n  - id: note\n    text: [Passage]\n    occurrence: [0]\n    color: blue\n    created_at: '2026-01-02'\n",
    );
    let reading = |read_status| Criteria {
        read_status,
        ..Criteria::default()
    };

    for status in [None, Some(ReadStatus::Read)] {
        save(&writer, "folder", reading(status)).await;
        let count = evaluate_saved(dir, "folder", false, None).await.unwrap();
        let listed = evaluate_saved(dir, "folder", true, None).await.unwrap();
        // The colored and the annotated article, plus the annotation.
        assert_eq!(count.saved_count, 3, "{status:?}");
        assert_eq!(
            listed.entities.iter().filter(|row| row.is_saved).count(),
            count.saved_count
        );
        assert_eq!(listed.entities.len(), 4);
    }
    writer.shutdown().await;
}

#[tokio::test]
async fn merge_retires_only_losing_id_and_keeps_old_labels_matching_survivor() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let loser = "00000000-0000-4000-8000-000000000001";
    let winner = "00000000-0000-4000-8000-000000000002";
    let mut tags = Tags {
        tags: vec![
            Tag {
                id: loser.into(),
                name: "Old name".into(),
            },
            Tag {
                id: winner.into(),
                name: "Current name".into(),
            },
        ],
        transitions: vec![],
    };
    write(&library::tags_path(dir), tags.serialize().unwrap());
    write(
        &library::entry_path(dir, "article"),
        "---\nid: article\nsource: https://example.org/\ntitle: Article\nis_unread: true\ntags: [Old name]\n---\n",
    );
    // Both folders were saved before the merge began.
    for id in [winner, loser] {
        save(
            &writer,
            id,
            Criteria {
                tag_ids: vec![id.into()],
                ..Criteria::default()
            },
        )
        .await;
    }
    tags.transitions = vec![Transition::Merge {
        source_id: loser.into(),
        destination_id: winner.into(),
        survivor_id: winner.into(),
        destination_name: "Current name".into(),
        index: Progress::default(),
        files: Progress::default(),
        revision: 1,
    }];
    write(&library::tags_path(dir), tags.serialize().unwrap());
    let resolved = evaluate_saved(dir, winner, false, None).await.unwrap();
    assert_eq!(resolved.tag_names[winner], "Current name");
    assert_eq!(resolved.unread_count, 1);
    assert!(matches!(
        evaluate_saved(dir, loser, false, None).await,
        Err(SmartFolderError::MissingCriteria { topic_ids, tag_ids })
            if tag_ids == [loser] && topic_ids.is_empty()
    ));
    assert_eq!(
        list_referencing(dir, None, Some(loser))
            .await
            .unwrap()
            .len(),
        1
    );
    writer.shutdown().await;
}

#[test]
fn local_days_use_midnight_boundaries_across_dst_and_rolling_days_use_elapsed_time() {
    let zone = chrono_tz::America::New_York;
    let day = NaiveDate::from_ymd_opt(2026, 3, 8).unwrap();
    let now = Utc.with_ymd_and_hms(2026, 3, 9, 9, 0, 0).unwrap();
    let (start, end) = DateRange::Absolute {
        first: day,
        last: day,
    }
    .bounds(now, &zone)
    .unwrap();
    assert_eq!(end - start, Duration::hours(23));
    let criteria = Criteria::default();
    assert!(criteria.matches(
        false,
        None,
        Some(end - Duration::milliseconds(1)),
        Some((start, end))
    ));
    assert!(!criteria.matches(false, None, Some(end), Some((start, end))));
    assert_eq!(
        DateRange::LastSevenDays.bounds(now, &zone).unwrap(),
        (now - Duration::hours(168), now)
    );
}

#[test]
fn saved_entity_dates_skip_missing_invalid_and_epoch_values_in_display_order() {
    let mut entry = crate::types::Entry {
        resource_reference: Default::default(),
        tag_ids: Default::default(),
        is_trashed: false,
        has_annotations: None,
        id: "entry".into(),
        url: "https://example.org".into(),
        title: "Title".into(),
        created_at: "2026-01-01".into(),
        published_at: Some("2026-02-01".into()),
        updated_at: Some("2026-03-01".into()),
        description: None,
        is_pinned: false,
        is_unread: true,
        color: None,
        tags: crate::domain::TagValues::Unknown,
    };
    for (update, published, expected) in [
        (
            Some("2026-03-01"),
            Some("2026-02-01"),
            "2026-03-01T00:00:00Z",
        ),
        (Some("invalid"), Some("2026-02-01"), "2026-02-01T00:00:00Z"),
        (Some("1970-01-01"), None, "2026-01-01T00:00:00Z"),
    ] {
        entry.updated_at = update.map(str::to_owned);
        entry.published_at = published.map(str::to_owned);
        assert_eq!(
            domain::effective_at(&entry),
            Some(expected.parse().unwrap())
        );
        assert_eq!(
            serde_json::to_value(&entry).unwrap()["effective_at"],
            expected
        );
    }
}

#[tokio::test]
async fn definitions_and_shortcuts_are_created_and_removed_together() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let target = PinTarget::SmartFolder {
        id: "folder".into(),
    };
    save(&writer, "folder", Criteria::default()).await;
    assert!(Pins::read(dir).await.unwrap().contains(&target));
    writer
        .edit_smart_folder(SmartFolderEdit::Delete {
            id: "folder".into(),
        })
        .await
        .unwrap();
    assert!(!Pins::read(dir).await.unwrap().contains(&target));
    assert!(list(dir).await.unwrap().is_empty());
    assert!(!library::smart_folder_journal_path(dir).exists());
}

#[tokio::test]
async fn interrupted_creation_and_removal_finish_on_resume() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let target = PinTarget::SmartFolder {
        id: "folder".into(),
    };
    // The journal alone, as left by a stop before either store was written.
    write(
        &library::smart_folder_journal_path(dir),
        r#"{"action":"create","folder":{"id":"folder","name":"Saved","criteria":{}}}"#,
    );
    writer.resume_smart_folders().await.unwrap();
    assert_eq!(list(dir).await.unwrap().len(), 1);
    assert!(Pins::read(dir).await.unwrap().contains(&target));

    write(
        &library::smart_folder_journal_path(dir),
        r#"{"action":"delete","id":"folder"}"#,
    );
    writer.resume_smart_folders().await.unwrap();
    assert!(list(dir).await.unwrap().is_empty());
    assert!(!Pins::read(dir).await.unwrap().contains(&target));
    assert!(!library::smart_folder_journal_path(dir).exists());
}

#[tokio::test]
async fn saving_cannot_recreate_a_removed_folder_and_impact_must_match() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let missing = SmartFolder {
        id: "folder".into(),
        name: "Saved".into(),
        criteria: Criteria::default(),
    };
    assert!(
        writer
            .edit_smart_folder(SmartFolderEdit::Save { folder: missing })
            .await
            .is_err()
    );
    assert!(list(dir).await.unwrap().is_empty());

    save(
        &writer,
        "folder",
        Criteria {
            topic_ids: vec!["topic".into()],
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(
        require_impact(dir, Some("topic"), None, &[]).await,
        Err(SmartFolderError::ImpactChanged)
    ));
    require_impact(dir, Some("topic"), None, &["folder".into()])
        .await
        .unwrap();
}

/// Explicit scale verification of Smart Folder counts: two million saved articles, half
/// of them unread, a quarter colored and a tenth with one annotation. No index or model.
#[tokio::test]
#[ignore = "creates two million saved articles"]
async fn saved_count_at_design_scale() {
    // The design target; a smaller multiple of 20 checks the fixture quickly.
    let entry_count: usize = std::env::var("XAGA_SMART_FOLDER_ENTRIES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2_000_000);
    assert_eq!(entry_count % 20, 0);
    // Unread: even indexes. Colored: multiples of four (all unread). Annotated: indexes
    // ending in 1 (all read).
    let annotations = entry_count / 10;
    let saved_articles = entry_count / 4 + annotations;

    let existing = std::env::var_os("XAGA_SMART_FOLDER_FIXTURE").map(std::path::PathBuf::from);
    let scratch = existing.is_none().then(|| tempfile::tempdir().unwrap());
    let dir = existing
        .as_deref()
        .unwrap_or_else(|| scratch.as_ref().unwrap().path());
    if scratch.is_some() {
        std::fs::create_dir_all(library::entry_path(dir, "fixture").parent().unwrap()).unwrap();
        let start = std::time::Instant::now();
        for index in 0..entry_count {
            let url = format!("https://example.com/{index}");
            let id = crate::util::url_hash12(&url);
            let unread = if index % 2 == 0 {
                "is_unread: true\n"
            } else {
                ""
            };
            let color = if index % 4 == 0 { "color: red\n" } else { "" };
            let annotation = if index % 10 == 1 {
                format!(
                    "annotations:\n  - id: note-{index}\n    text: [Passage]\n    occurrence: [0]\n    color: yellow\n    created_at: '2026-01-02'\n"
                )
            } else {
                String::new()
            };
            std::fs::write(
                library::entry_path(dir, &id),
                format!(
                    "---\nid: \"{id}\"\nsource: {url}\ntitle: Article {index}\ncreated: 2026-01-01\n{unread}{color}{annotation}---\nBody\n"
                ),
            )
            .unwrap();
        }
        eprintln!(
            "Created {entry_count} article files in {:?}",
            start.elapsed()
        );
    }

    let folder = |read_status| SmartFolder {
        id: "benchmark".into(),
        name: "Benchmark".into(),
        criteria: Criteria {
            read_status,
            ..Criteria::default()
        },
    };

    // Read status Read: before Saved counts, a count request returned before the walk.
    let start = std::time::Instant::now();
    let read = evaluate(dir, folder(Some(ReadStatus::Read)), false, None)
        .await
        .unwrap();
    eprintln!(
        "Counted a Read-status folder in {:?}: unread {}, Saved {}",
        start.elapsed(),
        read.unread_count,
        read.saved_count
    );
    assert_eq!(read.unread_count, 0);
    assert_eq!(read.saved_count, 2 * annotations);

    // No criteria: the walk every other folder already pays for its unread count.
    let start = std::time::Instant::now();
    let all = evaluate(dir, folder(None), false, None).await.unwrap();
    eprintln!(
        "Counted an unrestricted folder in {:?}: unread {}, Saved {}",
        start.elapsed(),
        all.unread_count,
        all.saved_count
    );
    assert_eq!(all.unread_count, entry_count / 2);
    assert_eq!(all.saved_count, saved_articles + annotations);
}

fn tag_criteria(ids: &[&str]) -> Criteria {
    Criteria {
        tag_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
        ..Criteria::default()
    }
}

async fn saved_tag_ids(dir: &Path) -> Vec<(String, Vec<String>)> {
    list(dir)
        .await
        .unwrap()
        .into_iter()
        .map(|folder| (folder.id, folder.criteria.tag_ids))
        .collect()
}

#[tokio::test]
async fn retiring_a_tag_removes_or_replaces_it_in_every_folder() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let mut ids = Vec::new();
    for name in ["Losing", "Survivor", "Other"] {
        ids.push(writer.create_tag(name.into()).await.unwrap().tag.id);
    }
    let [losing, survivor, other] = [&ids[0], &ids[1], &ids[2]];
    save(&writer, "first", tag_criteria(&[losing, other])).await;
    save(&writer, "second", tag_criteria(&[other, losing])).await;
    save(&writer, "both", tag_criteria(&[losing, survivor])).await;
    save(&writer, "unrelated", tag_criteria(&[other])).await;
    save(&writer, "empty", tag_criteria(&[])).await;
    let token = WriteToken::for_test();

    retire_tag(dir, losing, Some(survivor), token)
        .await
        .unwrap();
    assert_eq!(
        saved_tag_ids(dir).await,
        vec![
            ("first".into(), vec![survivor.clone(), other.clone()]),
            ("second".into(), vec![other.clone(), survivor.clone()]),
            ("both".into(), vec![survivor.clone()]),
            ("unrelated".into(), vec![other.clone()]),
            ("empty".into(), vec![]),
        ]
    );

    // Repeating the step, as after an interruption, changes nothing.
    let before = std::fs::read(library::smart_folders_path(dir)).unwrap();
    retire_tag(dir, losing, Some(survivor), token)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(library::smart_folders_path(dir)).unwrap(),
        before
    );

    retire_tag(dir, survivor, None, token).await.unwrap();
    assert_eq!(
        saved_tag_ids(dir).await,
        vec![
            ("first".into(), vec![other.clone()]),
            ("second".into(), vec![other.clone()]),
            ("both".into(), vec![]),
            ("unrelated".into(), vec![other.clone()]),
            ("empty".into(), vec![]),
        ]
    );
    writer.shutdown().await;
}

#[tokio::test]
async fn retiring_a_tag_keeps_the_other_criteria_and_finishes_a_recorded_creation() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let tag = writer.create_tag("Research".into()).await.unwrap().tag.id;
    let mut criteria = tag_criteria(&[&tag]);
    criteria.colors = vec!["red".into()];
    criteria.read_status = Some(ReadStatus::Unread);
    save(&writer, "kept", criteria).await;
    // A creation recorded before the interruption still references the Tag.
    write(
        &library::smart_folder_journal_path(dir),
        serde_json::to_vec(&Pending::Create {
            folder: SmartFolder {
                id: "recorded".into(),
                name: "Recorded".into(),
                criteria: tag_criteria(&[&tag]),
            },
        })
        .unwrap(),
    );

    retire_tag(dir, &tag, None, WriteToken::for_test())
        .await
        .unwrap();

    let folders = list(dir).await.unwrap();
    assert_eq!(folders.len(), 2);
    assert!(
        folders
            .iter()
            .all(|folder| folder.criteria.tag_ids.is_empty())
    );
    let kept = folders.iter().find(|folder| folder.id == "kept").unwrap();
    assert_eq!(kept.criteria.colors, vec!["red"]);
    assert!(matches!(
        kept.criteria.read_status,
        Some(ReadStatus::Unread)
    ));
    assert!(!library::smart_folder_journal_path(dir).exists());
    writer.shutdown().await;
}

#[tokio::test]
async fn saving_keeps_only_tags_the_registry_offers() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let kept = writer.create_tag("Kept".into()).await.unwrap().tag.id;
    let retired = writer.create_tag("Retired".into()).await.unwrap().tag.id;
    writer.delete_tag(retired.clone()).await.unwrap();
    let unknown = "00000000-0000-4000-8000-000000000000";

    // A dialog opened before the deletion still sends the retired ID.
    save(&writer, "new", tag_criteria(&[&kept, &retired, unknown])).await;
    assert_eq!(
        saved_tag_ids(dir).await,
        vec![("new".into(), vec![kept.clone()])]
    );
    save(&writer, "new", tag_criteria(&[&retired, &kept])).await;
    assert_eq!(saved_tag_ids(dir).await, vec![("new".into(), vec![kept])]);
    writer.shutdown().await;
}
