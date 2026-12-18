use super::*;
use crate::embeddings::db::EmbeddingEntry;
use crate::tags::{Progress, Tag, Transition};
use std::collections::BTreeSet;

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
    db: &EmbeddingsDb,
) -> Result<Evaluation, SmartFolderError> {
    evaluate(dir, read(dir, id).await?, include_entities, None, db).await
}

fn vector(x: f32, y: f32) -> Vec<f32> {
    let mut vector = vec![0.0; 384];
    vector[0] = x;
    vector[1] = y;
    vector
}

/// Writes the saved Entry's rows as indexing does, with `vector` on each of them.
async fn index_entry(dir: &Path, db: &EmbeddingsDb, id: &str, vector: Vec<f32>) {
    let mut article = crate::persistence::articles::read_article(dir, id)
        .await
        .unwrap();
    crate::tags::CachedResolver::new(dir)
        .project_entity_tags(&mut article.meta, &mut article.annotations)
        .await;
    crate::embeddings::sync_entry_row(
        &article,
        db,
        &flume::unbounded().0,
        &flume::unbounded().0,
        &flume::unbounded().0,
    )
    .await
    .unwrap();
    let rows = std::iter::once(id.to_owned())
        .chain(article.annotations.iter().map(|note| note.id.clone()));
    for row_id in rows {
        let mut row = db.get_entry(&row_id).await.unwrap().unwrap();
        row.vector = Some(vector.clone());
        db.upsert(row).await.unwrap();
    }
}

async fn index_topic(dir: &Path, db: &EmbeddingsDb, id: &str, vector: Vec<f32>) {
    let topic = crate::persistence::topics::read_topic(dir, id)
        .await
        .unwrap();
    db.upsert(EmbeddingEntry::from_topic(&topic, Some(vector)))
        .await
        .unwrap();
}

type Members = BTreeSet<(Option<String>, String)>;

/// The criteria applied in Rust to every saved Entry file, with Topic membership
/// from the Topic query. LanceDB evaluation must select the same items.
async fn evaluate_files(
    dir: &Path,
    db: &EmbeddingsDb,
    criteria: &Criteria,
) -> (Members, usize, usize) {
    let mut topic_members: Option<HashSet<(String, String)>> = None;
    for id in &criteria.topic_ids {
        let threshold = topic_threshold(dir, id, None).await.unwrap();
        let rows: HashSet<_> = topic_matches(db, id, threshold, None)
            .await
            .unwrap()
            .into_iter()
            .map(|row| (row.reference, row.entry.id))
            .collect();
        topic_members = Some(match topic_members {
            None => rows,
            Some(members) => members.intersection(&rows).cloned().collect(),
        });
    }
    let in_topics = |reference: &str, id: &str| {
        topic_members
            .as_ref()
            .is_none_or(|members| members.contains(&(reference.to_owned(), id.to_owned())))
    };
    let resolver = Tags::read(dir).await.unwrap().resolver();
    let status = criteria.read_status;
    let reads = |unread: bool| status.is_none_or(|s| unread == matches!(s, ReadStatus::Unread));
    let colored = |color: Option<&str>| {
        criteria.colors.is_empty()
            || color.is_some_and(|color| criteria.colors.iter().any(|c| c == color))
    };
    let (mut members, mut unread, mut saved) = (Members::new(), 0, 0);
    crate::persistence::walk::for_each_entry(
        dir,
        |(entry, annotations)| {
            if reads(entry.is_unread)
                && colored(entry.color.as_deref())
                && in_topics("", &entry.id)
                && resolver
                    .matches_all(entry.tags.as_deref().unwrap_or_default(), &criteria.tag_ids)
            {
                unread += usize::from(entry.is_unread);
                saved += usize::from(crate::saved::entry_is_saved(&entry));
                members.insert((None, entry.id.clone()));
            }
            for note in annotations {
                if reads(false)
                    && colored(Some(&note.color))
                    && in_topics(&entry.id, &note.id)
                    && resolver.matches_all(&note.tags, &criteria.tag_ids)
                {
                    saved += 1;
                    members.insert((Some(entry.id.clone()), note.id));
                }
            }
        },
        None,
    )
    .await;
    (members, unread, saved)
}

fn members(found: &Evaluation) -> Members {
    found
        .entities
        .iter()
        .map(|row| (row.reference.clone(), row.id.clone()))
        .collect()
}

#[tokio::test]
async fn evaluation_in_lancedb_selects_the_items_the_saved_files_match() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let research = writer.create_tag("Research".into()).await.unwrap().tag;
    let work = writer.create_tag("Work".into()).await.unwrap().tag;
    for id in ["across", "down"] {
        write(
            &library::topic_path(dir, id),
            format!("---\nid: {id}\ntitle: Topic {id}\nthreshold: 0.6\n---\n"),
        );
    }
    let db = EmbeddingsDb::open_writer(dir, &writer.lock())
        .await
        .unwrap();
    index_topic(dir, &db, "across", vector(1.0, 0.0)).await;
    index_topic(dir, &db, "down", vector(0.0, 1.0)).await;
    // (id, frontmatter, vector): "across" matches x, "down" matches y, and both match
    // the diagonal.
    let articles = [
        ("plain", "is_unread: true\n", vector(1.0, 0.0)),
        ("red", "color: red\n", vector(0.0, 1.0)),
        (
            "tagged",
            "is_unread: true\ncolor: blue\ntags: [Research, Work]\n",
            vector(1.0, 1.0),
        ),
        (
            "noted",
            "is_unread: true\ntags: [Work]\nannotations:\n  - id: note\n    text: [Passage]\n    occurrence: [0]\n    color: red\n    created_at: '2026-01-02'\n    tags: [Research]\n  - id: other\n    text: [Other]\n    occurrence: [0]\n    color: yellow\n    created_at: '2026-01-03'\n",
            vector(1.0, 1.0),
        ),
    ];
    for (id, extra, vector) in articles {
        write(
            &library::entry_path(dir, id),
            format!(
                "---\nid: {id}\nsource: https://example.org/{id}\ntitle: Article {id}\ncreated: 2026-01-01\n{extra}---\nBody\n"
            ),
        );
        index_entry(dir, &db, id, vector).await;
    }

    let topics: [&[&str]; 4] = [&[], &["across"], &["down"], &["across", "down"]];
    let tags = [
        vec![],
        vec![research.id.clone()],
        vec![research.id.clone(), work.id.clone()],
    ];
    let statuses = [None, Some(ReadStatus::Read), Some(ReadStatus::Unread)];
    let colors: [&[&str]; 3] = [&[], &["red"], &["red", "yellow"]];
    let mut nonempty = 0;
    for topic_ids in topics {
        for tag_ids in &tags {
            for read_status in statuses {
                for colors in colors {
                    let criteria = Criteria {
                        topic_ids: topic_ids.iter().map(|id| (*id).into()).collect(),
                        tag_ids: tag_ids.clone(),
                        read_status,
                        colors: colors.iter().map(|color| (*color).into()).collect(),
                        ..Criteria::default()
                    };
                    let expected = evaluate_files(dir, &db, &criteria).await;
                    let folder = SmartFolder {
                        id: "folder".into(),
                        name: "Folder".into(),
                        criteria: criteria.clone(),
                    };
                    let found = evaluate(dir, folder.clone(), true, None, &db)
                        .await
                        .unwrap();
                    let counted = evaluate(dir, folder, false, None, &db).await.unwrap();
                    assert_eq!(
                        (members(&found), found.unread_count, found.saved_count),
                        expected,
                        "{criteria:?}"
                    );
                    assert_eq!(
                        (counted.unread_count, counted.saved_count),
                        (expected.1, expected.2),
                        "{criteria:?}"
                    );
                    assert!(counted.entities.is_empty());
                    nonempty += usize::from(!expected.0.is_empty());
                }
            }
        }
    }
    // The fixture exercises matches as well as empty results.
    assert!(nonempty > 20, "{nonempty}");
    writer.shutdown().await;
}

#[tokio::test]
async fn evaluation_resolves_names_and_reports_unavailable_criteria() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let tag = writer.create_tag("Research".into()).await.unwrap().tag;
    for id in ["first", "second"] {
        write(
            &library::topic_path(dir, id),
            format!("---\nid: {id}\ntitle: Original Topic\n---\n"),
        );
    }
    write(
        &library::entry_path(dir, "article"),
        "---\nid: article\nsource: https://example.org/article\ntitle: Paper\ncreated: 2026-01-01\nis_unread: true\ncolor: red\ntags: [Research]\nannotations:\n  - id: note\n    text: [Passage]\n    occurrence: [0]\n    color: red\n    created_at: '2026-03-01'\n    tags: [Research]\n---\nBody\n",
    );
    let db = EmbeddingsDb::open_writer(dir, &writer.lock())
        .await
        .unwrap();
    for id in ["first", "second"] {
        index_topic(dir, &db, id, vector(1.0, 0.0)).await;
    }
    index_entry(dir, &db, "article", vector(1.0, 0.0)).await;
    save(
        &writer,
        "folder",
        Criteria {
            topic_ids: vec!["first".into(), "second".into()],
            tag_ids: vec![tag.id.clone()],
            colors: vec!["red".into(), "violet".into()],
            ..Criteria::default()
        },
    )
    .await;
    let found = evaluate_saved(dir, "folder", true, &db).await.unwrap();
    assert_eq!((found.unread_count, found.saved_count), (1, 2));
    assert_eq!(
        found
            .entities
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        ["note", "article"]
    );
    assert_eq!(found.topic_names["second"], "Original Topic");
    assert_eq!(found.tag_names[&tag.id], "Research");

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
    let count = evaluate_saved(dir, "folder", false, &db).await.unwrap();
    assert_eq!((count.unread_count, count.saved_count), (1, 2));
    assert!(count.entities.is_empty());
    assert_eq!(count.topic_names["second"], "Renamed Topic");
    assert_eq!(count.tag_names[&tag.id], "Renamed Tag");

    let path = library::smart_folders_path(dir);
    let before = std::fs::read(&path).unwrap();
    std::fs::remove_file(library::topic_path(dir, "second")).unwrap();
    assert!(matches!(
        evaluate_saved(dir, "folder", true, &db).await,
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
    let db = EmbeddingsDb::open_writer(dir, &writer.lock())
        .await
        .unwrap();
    for (id, extra) in [
        ("plain", ""),
        ("colored", "color: red\n"),
        (
            "annotated",
            "annotations:\n  - id: note\n    text: [Passage]\n    occurrence: [0]\n    color: blue\n    created_at: '2026-01-02'\n",
        ),
    ] {
        write(
            &library::entry_path(dir, id),
            format!(
                "---\nid: {id}\nsource: https://example.org/{id}\ntitle: Article\ncreated: 2026-01-01\n{extra}---\nBody\n"
            ),
        );
        index_entry(dir, &db, id, vector(1.0, 0.0)).await;
    }
    for status in [None, Some(ReadStatus::Read)] {
        save(
            &writer,
            "folder",
            Criteria {
                read_status: status,
                ..Criteria::default()
            },
        )
        .await;
        let count = evaluate_saved(dir, "folder", false, &db).await.unwrap();
        let listed = evaluate_saved(dir, "folder", true, &db).await.unwrap();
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
    let db = EmbeddingsDb::open_writer(dir, &writer.lock())
        .await
        .unwrap();
    // The row still carries the losing ID while the merge is committed.
    index_entry(dir, &db, "article", vector(1.0, 0.0)).await;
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
    let resolved = evaluate_saved(dir, winner, false, &db).await.unwrap();
    assert_eq!(resolved.tag_names[winner], "Current name");
    assert_eq!(resolved.unread_count, 1);
    assert!(matches!(
        evaluate_saved(dir, loser, false, &db).await,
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

#[tokio::test]
async fn retired_criteria_are_read_ignored_and_left_out_of_the_next_write() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    write(
        &library::entry_path(dir, "article"),
        "---\nid: article\nsource: https://example.org/\ntitle: Article\ncreated: 2026-01-01\nis_unread: true\n---\n",
    );
    let db = EmbeddingsDb::open_writer(dir, &writer.lock())
        .await
        .unwrap();
    index_entry(dir, &db, "article", vector(1.0, 0.0)).await;
    let path = library::smart_folders_path(dir);
    write(
        &path,
        r#"[{"id":"dated","name":"Dated","criteria":{"readStatus":"unread","documentType":"pdf","dateRange":{"type":"absolute","first":"2020-01-01","last":"2020-01-02"}}},{"id":"recent","name":"Recent","criteria":{"documentType":null,"dateRange":{"type":"lastSevenDays"}}}]"#,
    );
    let found = evaluate_saved(dir, "dated", true, &db).await.unwrap();
    assert_eq!(found.unread_count, 1);
    assert_eq!(found.entities[0].id, "article");
    assert_eq!(list(dir).await.unwrap().len(), 2);

    save(&writer, "recent", Criteria::default()).await;
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for folder in saved.as_array().unwrap() {
        let criteria = folder["criteria"].as_object().unwrap();
        assert!(!criteria.contains_key("documentType"), "{folder}");
        assert!(!criteria.contains_key("dateRange"), "{folder}");
    }
    assert_eq!(saved[0]["criteria"]["readStatus"], "unread");
    writer.shutdown().await;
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
            crate::domain::effective_at(&entry),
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

/// Explicit scale verification of Smart Folder counts in LanceDB: two million rows,
/// 1.8 million articles and 200,000 annotations. Half of the articles are unread, a
/// quarter are red, every hundredth carries a Tag and every ninth has one annotation.
/// Vectors are null, so Topic criteria are not measured.
#[tokio::test]
#[ignore = "creates two million LanceDB rows"]
async fn saved_count_at_design_scale() {
    use std::time::Instant;
    let rows: usize = std::env::var("XAGA_SMART_FOLDER_ENTRIES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2_000_000);
    assert_eq!(rows % 20, 0);
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let writer = LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap());
    let tag = writer.create_tag("Research".into()).await.unwrap().tag;
    let db = EmbeddingsDb::open_writer(dir, &writer.lock())
        .await
        .unwrap();
    let row = |id: String, kind: Kind| EmbeddingEntry {
        id,
        kind,
        source: "https://example.com/".into(),
        title: "Title".into(),
        created_at: "2026-01-01T00:00:00Z".into(),
        published_at: String::new(),
        updated_at: String::new(),
        checksum: String::new(),
        reference: String::new(),
        color: String::new(),
        summary: String::new(),
        tags: vec![],
        topics: vec![],
        entities: vec![],
        is_unread: false,
        is_pinned: false,
        is_trashed: false,
        vector: None,
    };
    let articles = rows / 10 * 9;
    let (mut unread, mut red, mut tagged, mut saved, mut read_saved) = (0, 0, 0, 0, 0);
    let started = Instant::now();
    let mut batch = Vec::new();
    for index in 0..articles {
        let mut article = row(format!("entry-{index:07}"), Kind::Entry);
        article.is_unread = index % 2 == 0;
        if index % 4 == 0 {
            article.color = "red".into();
        }
        if index % 100 == 1 {
            article.tags = vec![tag.id.clone()];
        }
        if index % 9 == 0 {
            let mut note = row(format!("note-{index:07}"), Kind::Annotation);
            note.reference = article.id.clone();
            note.color = "yellow".into();
            article.entities = vec![note.id.clone()];
            batch.push(note);
            // An annotation is read and Saved.
            saved += 1;
            read_saved += 1;
        }
        unread += usize::from(article.is_unread);
        red += usize::from(index % 4 == 0);
        tagged += usize::from(index % 100 == 1);
        let article_saved =
            !article.color.is_empty() || !article.tags.is_empty() || !article.entities.is_empty();
        saved += usize::from(article_saved);
        read_saved += usize::from(article_saved && !article.is_unread);
        batch.push(article);
        if batch.len() >= 25_000 {
            db.add_batch(std::mem::take(&mut batch)).await.unwrap();
        }
    }
    db.add_batch(batch).await.unwrap();
    db.ensure_indexes().await.unwrap();
    eprintln!(
        "Loaded {} rows and indexes in {:?}",
        db.count().await.unwrap(),
        started.elapsed()
    );
    // Writable startup derives is_saved once for a table created before it.
    let connection = lancedb::connect(library::index_path(dir).to_str().unwrap())
        .execute()
        .await
        .unwrap();
    let table = connection.open_table("documents").execute().await.unwrap();
    for index in table.list_indices().await.unwrap() {
        if index.columns.iter().any(|column| column == "is_saved") {
            table.drop_index(&index.name).await.unwrap();
        }
    }
    table.drop_columns(&["is_saved"]).await.unwrap();
    drop(db);
    let started = Instant::now();
    let db = EmbeddingsDb::open_writer(dir, &writer.lock())
        .await
        .unwrap();
    let derived = started.elapsed();
    db.ensure_indexes().await.unwrap();
    eprintln!(
        "Derived is_saved in {derived:?}, indexed after {:?}",
        started.elapsed()
    );

    let folder = |criteria: Criteria| SmartFolder {
        id: "benchmark".into(),
        name: "Benchmark".into(),
        criteria,
    };
    for (name, criteria, expected) in [
        ("no criteria", Criteria::default(), (unread, saved)),
        (
            "Read status Read",
            Criteria {
                read_status: Some(ReadStatus::Read),
                ..Criteria::default()
            },
            (0, read_saved),
        ),
        (
            "Color red",
            Criteria {
                colors: vec!["red".into()],
                ..Criteria::default()
            },
            (red, red),
        ),
        (
            "Tag",
            Criteria {
                tag_ids: vec![tag.id.clone()],
                ..Criteria::default()
            },
            (0, tagged),
        ),
    ] {
        let start = Instant::now();
        let found = evaluate(dir, folder(criteria), false, None, &db)
            .await
            .unwrap();
        eprintln!(
            "Counted {name} in {:?}: unread {}, Saved {}",
            start.elapsed(),
            found.unread_count,
            found.saved_count
        );
        assert_eq!((found.unread_count, found.saved_count), expected, "{name}");
    }
    writer.shutdown().await;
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
