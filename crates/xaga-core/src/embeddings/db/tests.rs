use super::filter;
use super::rows;
use super::schema::EMBEDDING_DIM;
use super::*;
use crate::library::LibraryLocation;

const TAG_A: &str = "46fa4a27-1ddf-448a-a5e6-95691a29c602";
const TAG_B: &str = "46fa4a27-1ddf-448a-a5e6-95691a29c603";

async fn tag_counts(
    db: &EmbeddingsDb,
    merged: &HashMap<String, String>,
) -> HashMap<String, (usize, usize)> {
    db.count_tags(merged)
        .await
        .unwrap()
        .into_iter()
        .map(|count| (count.id, (count.unread_count, count.saved_count)))
        .collect()
}

#[tokio::test]
async fn tag_browsing_intersects_direct_assignments_and_counts_each_entry_once() {
    use crate::types::EntityFilter;
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut both = sample("both", "entry", None);
    both.tags = vec![TAG_A.into(), TAG_B.into(), TAG_A.into()];
    both.is_unread = true;
    both.color = "blue".into();
    let mut one = sample("one", "entry", None);
    one.tags = vec![TAG_A.into()];
    one.is_unread = true;
    one.color.clear();
    let mut read = sample("read", "entry", None);
    read.tags = vec![TAG_A.into(), TAG_B.into()];
    read.is_unread = false;
    read.color.clear();
    let mut annotation = sample("annotation", "annotation", None);
    annotation.tags = vec![TAG_A.into(), TAG_B.into()];
    annotation.is_unread = true;
    let mut feed = sample("feed", "feed", None);
    feed.tags = vec![TAG_A.into(), TAG_B.into()];
    feed.is_unread = true;
    let mut empty = sample("empty", "entry", None);
    empty.tags.clear();
    empty.is_unread = false;
    let mut annotated = sample("annotated", "entry", None);
    annotated.color.clear();
    annotated.is_unread = false;
    annotated.entities = vec!["annotation".into()];
    db.create_batch(vec![both, one, read, annotation, feed, empty, annotated])
        .await
        .unwrap();
    db.create_missing_indexes().await.unwrap();
    db.create_missing_indexes().await.unwrap();
    let ids = vec![TAG_A.into(), TAG_B.into()];
    let list = db.list_tag_entities(&ids, EntityFilter::All).await.unwrap();
    assert_eq!(list.len(), 3);
    assert!(list.iter().any(|entry| entry.id == "both"));
    assert!(
        list.iter()
            .any(|entry| entry.id == "annotation" && entry.reference.is_some())
    );
    assert_eq!(db.count_tag_unread(&ids).await.unwrap(), 1);
    assert_eq!(
        db.list_tag_entities(&ids, EntityFilter::Unread)
            .await
            .unwrap()
            .len(),
        1
    );
    let saved = db
        .list_tag_entities(&ids, EntityFilter::Saved)
        .await
        .unwrap();
    assert_eq!(saved.len(), 3);
    assert!(saved.iter().any(|entity| entity.id == "read"));
    assert!(saved.iter().any(|entity| entity.id == "annotation"));
    let counts = tag_counts(&db, &HashMap::new()).await;
    for id in &ids {
        let tag = std::slice::from_ref(id);
        let unread = db
            .list_tag_entities(tag, EntityFilter::Unread)
            .await
            .unwrap();
        let saved = db
            .list_tag_entities(tag, EntityFilter::Saved)
            .await
            .unwrap();
        assert_eq!(counts[id], (unread.len(), saved.len()));
    }
    // Only articles count as entries; a tagged annotation or feed does not.
    let entries = |counts: Vec<crate::embeddings::TagCounts>| -> HashMap<String, usize> {
        counts
            .into_iter()
            .map(|count| (count.id, count.entry_count))
            .collect()
    };
    let by_tag = entries(db.count_tags(&HashMap::new()).await.unwrap());
    assert_eq!((by_tag[TAG_A], by_tag[TAG_B]), (3, 2));
    // While B merges into A, a row that carries both counts once.
    let merged = HashMap::from([(TAG_B.to_owned(), TAG_A.to_owned())]);
    assert_eq!(entries(db.count_tags(&merged).await.unwrap())[TAG_A], 3);
    let merging = tag_counts(&db, &merged).await;
    assert_eq!(merging.len(), 1);
    assert_eq!(merging[TAG_A], (2, 4));
    assert_eq!(
        db.list_tag_entities(&[], EntityFilter::All)
            .await
            .unwrap()
            .len(),
        6
    );
    assert_eq!(db.count_tag_unread(&[]).await.unwrap(), 2);
    let all_saved = db.filter_entities(EntityFilter::Saved).await.unwrap();
    let all_counts = db.all_entities_counts().await.unwrap();
    assert_eq!(all_counts.saved_count, all_saved.len());
    assert!(all_saved.iter().any(|entity| entity.id == "annotated"));
    assert!(all_saved.iter().any(|entity| entity.id == "annotation"));
    assert!(!all_saved.iter().any(|entity| entity.id == "empty"));
    for filter in [
        EntityFilter::All,
        EntityFilter::Unread,
        EntityFilter::Saved,
        EntityFilter::Bookmarked,
    ] {
        let mut tags: Vec<_> = db
            .list_tag_entities(&[], filter)
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.id)
            .collect();
        let mut all: Vec<_> = db
            .filter_entities(filter)
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.id)
            .collect();
        tags.sort();
        all.sort();
        assert_eq!(tags, all);
    }

    assert!(
        db.list_tag_entities(&[uuid::Uuid::new_v4().to_string()], EntityFilter::All)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        db.list_tag_entities(&["x') OR true --".into()], EntityFilter::All)
            .await
            .is_err()
    );
    let matching = db.tag_filter(&ids, EntityFilter::Unread).unwrap();
    let plan = db
        .table
        .query()
        .only_if_expr(matching.into_expr())
        .explain_plan(false)
        .await
        .unwrap();
    println!("tag intersection plan: {plan}");
    assert!(plan.contains("ScalarIndex"), "{plan}");
    assert!(plan.contains("LabelList"), "{plan}");
    crate::embeddings::pipeline::update_entry_tag(
        &db,
        &crate::tags::EntryTagChange {
            entry_id: "both".into(),
            tag_id: TAG_B.into(),
            assigned: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(db.count_tag_unread(&ids).await.unwrap(), 0);
    assert_eq!(
        db.list_tag_entities(&ids, EntityFilter::All)
            .await
            .unwrap()
            .len(),
        2
    );
    let readonly = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    assert_eq!(
        readonly
            .list_tag_entities(&[], EntityFilter::All)
            .await
            .unwrap()
            .len(),
        6
    );
}

#[tokio::test]
#[ignore = "explicit bounded tag-query scaling measurement"]
async fn tag_browsing_scaling_curve() {
    use crate::types::EntityFilter;
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut previous = 0;
    for total in [2000, 4000, 8000, 16000, 32000, 64000] {
        let rows = (previous..total)
            .map(|i| {
                let mut row = sample(&format!("scale-{i}"), "entry", None);
                row.tags = vec![TAG_A.into()];
                if i % 100 == 0 {
                    row.tags.push(TAG_B.into());
                }
                row.is_unread = i % 200 == 0;
                row
            })
            .collect();
        let build = Instant::now();
        db.create_batch(rows).await.unwrap();
        // Rebuild/optimize to compare fully indexed points, rather than tail scans.
        db.create_missing_indexes().await.unwrap();
        db.table
            .optimize(lancedb::table::optimize::OptimizeAction::Index(
                Default::default(),
            ))
            .await
            .unwrap();
        let index_ms = build.elapsed().as_millis();
        let ids = vec![TAG_A.into(), TAG_B.into()];
        let plan = db
            .table
            .query()
            .only_if_expr(
                db.tag_filter(&ids, EntityFilter::Unread)
                    .unwrap()
                    .into_expr(),
            )
            .explain_plan(false)
            .await
            .unwrap();
        assert!(plan.contains("LabelList"), "{plan}");
        let start = Instant::now();
        let count = db.count_tag_unread(&ids).await.unwrap();
        let count_us = start.elapsed().as_micros();
        let start = Instant::now();
        let sparse = db.list_tag_entities(&ids, EntityFilter::All).await.unwrap();
        let sparse_us = start.elapsed().as_micros();
        let start = Instant::now();
        let dense = db.list_tag_entities(&[], EntityFilter::All).await.unwrap();
        let dense_us = start.elapsed().as_micros();
        assert_eq!(count, total / 200);
        assert_eq!(sparse.len(), total / 100);
        assert_eq!(dense.len(), total);
        println!(
            "tag_scale rows={total} build_index_ms={index_ms} count_us={count_us} sparse_us={sparse_us} dense_us={dense_us}"
        );
        previous = total;
    }
}

#[tokio::test]
#[ignore = "explicit two-million-row annotation tagging measurement"]
async fn annotation_tag_scaling() {
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let writer = crate::library_writer::LibraryWriter::start(
        LibraryLocation::local(dir.path()),
        crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
    );
    let research = writer.create_tag("Research".into()).await.unwrap().tag;
    let work = writer.create_tag("Work".into()).await.unwrap().tag;
    let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
        .await
        .unwrap();
    let started = Instant::now();
    for base in (0..2_000_000).step_by(25_000) {
        let rows = (base..base + 25_000)
            .map(|i| {
                let annotation = i % 10 == 0;
                let mut row = sample(
                    &format!("{}-{i:07}", if annotation { "ann" } else { "entry" }),
                    if annotation { "annotation" } else { "entry" },
                    None,
                );
                if annotation {
                    row.reference = if i < 10_240 {
                        "shared-parent".into()
                    } else {
                        format!("parent-{i:07}")
                    };
                }
                if (!annotation && i % 100 == 1) || (annotation && i < 10_240) {
                    row.tags = vec![research.id.clone(), work.id.clone()];
                }
                row.is_unread = i % 200 == 1;
                row
            })
            .collect();
        db.create_batch(rows).await.unwrap();
    }
    db.create_missing_indexes().await.unwrap();
    db.table
        .optimize(lancedb::table::optimize::OptimizeAction::Index(
            Default::default(),
        ))
        .await
        .unwrap();
    let build_ms = started.elapsed().as_millis();
    let groups = vec![vec![research.id.clone()], vec![work.id.clone()]];
    let matching = db
        .tag_group_filter_for(
            &groups,
            TagMatch::All,
            crate::types::EntityFilter::All,
            None,
        )
        .unwrap();
    let plan = db
        .table
        .query()
        .select(Select::columns(&EmbeddingsDb::SUMMARY_COLUMNS))
        .only_if_expr(matching.into_expr())
        .explain_plan(false)
        .await
        .unwrap();
    assert!(plan.contains("LabelList"), "{plan}");
    let start = Instant::now();
    let results = db
        .list_tag_entity_groups(&groups, crate::types::EntityFilter::All)
        .await
        .unwrap();
    let list_ms = start.elapsed().as_millis();
    assert_eq!(results.len(), 21_024);
    let start = Instant::now();
    assert_eq!(db.count_tag_group_unread(&groups).await.unwrap(), 10_000);
    let count_ms = start.elapsed().as_millis();
    let start = Instant::now();
    assert_eq!(
        db.tag_entry_id_batch(&research.id, Some("entry-9999999"), 1024)
            .await
            .unwrap(),
        vec!["shared-parent"]
    );
    let candidates_ms = start.elapsed().as_millis();
    let start = Instant::now();
    let counts = tag_counts(&db, &HashMap::new()).await;
    let all_tags_ms = start.elapsed().as_millis();
    assert_eq!(counts.len(), 2);
    assert_eq!(counts[&research.id], (10_000, 21_024));
    let start = Instant::now();
    let all = db.all_entities_counts().await.unwrap();
    let all_items_ms = start.elapsed().as_millis();
    assert_eq!((all.unread_count, all.saved_count), (10_000, 220_000));
    println!("sidebar_counts all_tags_ms={all_tags_ms} all_items_ms={all_items_ms}");
    let path = crate::library::entry_path(dir.path(), "shared-parent");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let annotations = (0..1024).map(|i| format!("- id: ann-{:07}\n  text: [passage]\n  occurrence: [0]\n  color: blue\n  created_at: today\n  tags: [Research, Work]\n", i*10)).collect::<String>();
    std::fs::write(
        &path,
        format!(
            "---\nsource: https://example.org/a\nannotations:\n{annotations}---\n\nExact body\n"
        ),
    )
    .unwrap();
    let start = Instant::now();
    writer
        .patch_tag_labels(
            "shared-parent".into(),
            vec!["Research".into()],
            Some("Notes".into()),
        )
        .await
        .unwrap();
    let source_ms = start.elapsed().as_millis();
    let article = crate::persistence::articles::read_article(dir.path(), "shared-parent")
        .await
        .unwrap();
    assert_eq!(article.annotations.len(), 1024);
    assert!(
        article
            .annotations
            .iter()
            .all(|a| a.tags == vec!["Notes", "Work"])
    );
    let start = Instant::now();
    db.update_tag_batch(&research.id, Some(&work.id), &["shared-parent".into()])
        .await
        .unwrap();
    let cache_ms = start.elapsed().as_millis();
    assert_eq!(
        db.find_entry_by_id("ann-0000000")
            .await
            .unwrap()
            .unwrap()
            .tags,
        vec![work.id]
    );
    println!(
        "annotation_tag_scale rows=2000000 annotations=200000 shared_parent_annotations=1024 build_ms={build_ms} list_ms={list_ms} count_ms={count_ms} parent_candidates_ms={candidates_ms} source_patch_ms={source_ms} cache_patch_ms={cache_ms}\n{plan}"
    );
    writer.shutdown().await;
}

#[tokio::test]
async fn readonly_open_does_not_create_the_documents_table() {
    let dir = tempfile::tempdir().unwrap();

    assert!(
        EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
            .await
            .is_err()
    );
    assert!(!crate::library::index_path(&LibraryLocation::local(dir.path())).exists());

    let connection = lancedb::connect(
        crate::library::index_path(&LibraryLocation::local(dir.path()))
            .to_str()
            .expect("UTF-8 test path"),
    )
    .execute()
    .await
    .unwrap();
    assert!(
        !connection
            .table_names()
            .execute()
            .await
            .unwrap()
            .contains(&"documents".to_string())
    );
}

fn sample(id: &str, kind: &str, vector: Option<Vec<f32>>) -> EmbeddingEntry {
    EmbeddingEntry {
        id: id.to_string(),
        kind: kind.parse().expect("valid kind"),
        source: "https://example.com/a".to_string(),
        title: "Title".to_string(),
        created_at: "2026-01-01T00:00:00Z".to_string(),
        published_at: "2026-01-01T00:00:00Z".to_string(),
        updated_at: "2026-01-01T00:00:00Z".to_string(),
        checksum: "abc".to_string(),
        reference: String::new(),
        color: String::new(),
        summary: "a summary".to_string(),
        tags: vec![],
        topics: vec!["topic-1".to_string(), "topic-2".to_string()],
        entities: vec![],
        feeds: vec![],
        feed_details: None,
        imported_at: String::new(),
        has_comment: false,
        is_unread: true,
        is_favorite: true,
        is_trashed: false,
        vector,
    }
}

#[tokio::test]
async fn saved_rust_and_index_predicates_select_the_same_entities() {
    use crate::types::EntityFilter;
    use std::collections::BTreeSet;

    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut bookmarked = sample("bookmarked", "entry", None);
    bookmarked.color = "blue".into();
    let mut tagged = sample("tagged", "entry", None);
    tagged.tags = vec![TAG_A.into()];
    let mut annotated = sample("annotated", "entry", None);
    annotated.entities = vec!["annotation".into()];
    let mut annotation = sample("annotation", "annotation", None);
    annotation.reference = "annotated".into();
    let mut commented = sample("commented", "entry", None);
    commented.has_comment = true;
    let plain = sample("plain", "entry", None);
    db.create_batch(vec![
        bookmarked, tagged, annotated, annotation, commented, plain,
    ])
    .await
    .unwrap();

    let rust: BTreeSet<_> = db
        .filter_entities(EntityFilter::All)
        .await
        .unwrap()
        .into_iter()
        .filter(|entity| entity.is_saved)
        .map(|entity| entity.id)
        .collect();
    let index: BTreeSet<_> = db
        .filter_entities(EntityFilter::Saved)
        .await
        .unwrap()
        .into_iter()
        .map(|entity| entity.id)
        .collect();
    assert_eq!(
        rust,
        [
            "annotated",
            "annotation",
            "bookmarked",
            "commented",
            "tagged"
        ]
        .map(String::from)
        .into()
    );
    assert_eq!(index, rust);
}

/// The schema round-trips a row both with a vector and with a null vector,
/// preserving the new `kind`/state/`summary`/`topics` columns. This guards the
/// Arrow null-validity buffer and column ordering before the single DB reset.
#[tokio::test]
async fn schema_round_trips_with_and_without_vector() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    db.upsert(sample(
        "with-vec",
        "entry",
        Some(vec![0.5f32; EMBEDDING_DIM as usize]),
    ))
    .await
    .unwrap();

    db.upsert(sample("no-vec", "entry", None)).await.unwrap();
    assert_eq!(db.count().await.unwrap(), 2);

    let got = db
        .find_entry_by_id("with-vec")
        .await
        .unwrap()
        .expect("row present");

    assert_eq!(got.kind, Kind::Entry);
    assert_eq!(got.summary, "a summary");

    assert_eq!(
        got.topics,
        vec!["topic-1".to_string(), "topic-2".to_string()]
    );

    assert!(got.is_unread && got.is_favorite && got.color.is_empty());

    let v = got.vector.expect("vector present");

    assert_eq!(v.len(), EMBEDDING_DIM as usize);
    assert_eq!(v[0], 0.5);

    let pending = db
        .find_entry_by_id("no-vec")
        .await
        .unwrap()
        .expect("row present");

    assert!(
        pending.vector.is_none(),
        "null-vector row must read back as None"
    );

    assert_eq!(
        pending.topics,
        vec!["topic-1".to_string(), "topic-2".to_string()]
    );

    assert!(pending.is_favorite);
}

#[tokio::test]
async fn projected_point_reads_decode_lists_without_materializing_vectors() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut row = sample(
        "topic-x",
        "topic",
        Some(vec![0.5f32; EMBEDDING_DIM as usize]),
    );
    row.entities = vec!["entry-1".to_string(), "annotation-1".to_string()];
    db.upsert(row).await.unwrap();

    for column in ["topics", "items"] {
        let batch = db
            .find_batch_by_id("topic-x", &[column])
            .await
            .unwrap()
            .expect("row present");
        assert_eq!(batch.num_columns(), 1);
        assert!(batch.column_by_name(column).is_some());
        assert!(batch.column_by_name("vector").is_none());
    }
}

#[tokio::test]
async fn all_entities_counts_articles_not_annotations_and_unread_entries() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    let unread_entry = sample("unread-entry", "entry", None);
    let mut read_entry = sample("read-entry", "entry", None);
    read_entry.is_unread = false;
    let mut annotation = sample("annotation", "annotation", None);
    annotation.is_unread = false;
    let mut topic = sample("topic", "topic", None);
    topic.is_unread = false;

    for row in [unread_entry, read_entry, annotation, topic] {
        db.upsert(row).await.unwrap();
    }

    assert_eq!(
        db.all_entities_counts().await.unwrap(),
        AllEntitiesCounts {
            entry_count: 2,
            unread_count: 1,
            saved_count: 1,
        }
    );
}

/// The `items` column (the topic-membership reverse-index base) round-trips, and an
/// empty `items` reads back empty — guards the new column's Arrow building and ordering.
#[tokio::test]
async fn entities_column_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    let mut topic = sample("topic-x", "topic", None);

    topic.entities = vec!["m1".to_string(), "m2".to_string(), "m3".to_string()];
    db.upsert(topic).await.unwrap();
    db.upsert(sample("entry-x", "entry", None)).await.unwrap();

    let got = db
        .find_entry_by_id("topic-x")
        .await
        .unwrap()
        .expect("topic row present");

    assert_eq!(
        got.entities,
        vec!["m1".to_string(), "m2".to_string(), "m3".to_string()]
    );

    let entry = db
        .find_entry_by_id("entry-x")
        .await
        .unwrap()
        .expect("entry row present");

    assert!(
        entry.entities.is_empty(),
        "an entry with no members/annotations reads back empty"
    );
}

#[tokio::test]
async fn unread_summaries_and_update_events_use_the_boolean_without_tags() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut row = sample("entry-1", "entry", None);
    row.tags.clear();
    row.is_unread = true;
    db.upsert(row).await.unwrap();
    assert!(db.list_entries().await.unwrap()[0].is_unread);
    let article = crate::types::Article {
        comment: None,
        meta: db.list_entries().await.unwrap().remove(0),
        content: "Body".into(),
        annotations: vec![],
        favicon: None,
    };
    let mut initial = EmbeddingEntry::from_article(
        &article,
        Some(vec![0.1; EMBEDDING_DIM as usize]),
        Vec::new(),
    );
    initial.is_unread = false;
    db.upsert(initial).await.unwrap();
    let (unread_tx, unread_rx) = flume::unbounded();
    let (bookmark_tx, _) = flume::unbounded();
    let (annotation_tx, _) = flume::unbounded();
    crate::embeddings::reconcile_entry(&article, &db, &unread_tx, &bookmark_tx, &annotation_tx)
        .await
        .unwrap();
    assert_eq!(unread_rx.len(), 1);
    let row = db.find_entry_by_id("entry-1").await.unwrap().unwrap();
    assert!(row.is_unread);
    assert!(row.tags.is_empty());
    assert!(row.vector.is_some());
    crate::embeddings::reconcile_entry(&article, &db, &unread_tx, &bookmark_tx, &annotation_tx)
        .await
        .unwrap();
    assert_eq!(unread_rx.len(), 1);
    assert_eq!(db.all_entities_counts().await.unwrap().unread_count, 1);
    assert!(db.unread_ids().await.unwrap().contains("entry-1"));
}

/// `update_entry_state` write-through flips the boolean columns + tags from the carried values,
/// preserves the vector/topics, and emits a change event only for columns that changed.
#[tokio::test]
async fn update_entry_state_writes_through_and_dispatches() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    let mut e = sample(
        "entry-1",
        "entry",
        Some(vec![0.1f32; EMBEDDING_DIM as usize]),
    );

    e.tags = vec!["research".to_string()];
    e.is_unread = true;
    e.color.clear();
    e.topics = vec!["topic-1".to_string()];
    db.upsert(e).await.unwrap();

    let (unread_tx, unread_rx) = flume::unbounded();
    let (bm_tx, bm_rx) = flume::unbounded();

    // Mark read (is_unread -> false) and bookmark (-> true) in one patch.
    crate::embeddings::pipeline::update_entry_state(
        &db,
        "entry-1",
        Some(false),
        Some(Some("blue".into())),
        None,
        &unread_tx,
        &bm_tx,
    )
    .await
    .unwrap();

    let row = db.find_entry_by_id("entry-1").await.unwrap().unwrap();
    assert!(!row.is_unread && !row.color.is_empty());
    assert!(!row.tags.contains(&"unread".to_string()));
    assert!(!row.tags.contains(&"bookmark".to_string()));
    assert!(row.tags.contains(&"research".to_string()));
    assert!(row.vector.is_some(), "vector preserved");
    assert_eq!(row.topics, vec!["topic-1".to_string()], "topics preserved");
    assert_eq!(unread_rx.len(), 1, "is_unread changed → one event");
    assert_eq!(bm_rx.len(), 1, "color changed → one event");

    // A no-op patch (same value) emits nothing.
    crate::embeddings::pipeline::update_entry_state(
        &db,
        "entry-1",
        Some(false),
        None,
        None,
        &unread_tx,
        &bm_tx,
    )
    .await
    .unwrap();

    assert_eq!(unread_rx.len(), 1, "no event when unchanged");
}

#[tokio::test]
async fn color_events_include_recolor_and_removal_and_preserve_cached_data() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    db.upsert(sample("marked", "entry", Some(vec![0.1; 384])))
        .await
        .unwrap();
    let (unread, unread_events) = flume::unbounded();
    let (colors, color_events) = flume::unbounded();
    for color in [Some("blue"), Some("green"), None] {
        crate::embeddings::pipeline::update_entry_state(
            &db,
            "marked",
            None,
            Some(color.map(str::to_owned)),
            None,
            &unread,
            &colors,
        )
        .await
        .unwrap();
        assert_eq!(color_events.recv().unwrap().color.as_deref(), color);
        crate::embeddings::pipeline::update_entry_state(
            &db,
            "marked",
            None,
            Some(color.map(str::to_owned)),
            None,
            &unread,
            &colors,
        )
        .await
        .unwrap();
        assert!(color_events.is_empty());
        let row = db.find_entry_by_id("marked").await.unwrap().unwrap();
        assert_eq!(row.color, color.unwrap_or(""));
        assert_eq!(row.topics, ["topic-1", "topic-2"]);
        assert!(row.vector.is_some());
        assert_eq!(
            db.filter_bookmarked().await.unwrap().len(),
            usize::from(color.is_some())
        );
    }
    assert!(unread_events.is_empty());
    assert!(
        db.table
            .schema()
            .await
            .unwrap()
            .field_with_name("is_bookmarked")
            .is_err()
    );
}

#[tokio::test]
async fn saved_ids_are_the_entries_with_a_color_a_tag_or_an_annotation() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let row = |id: &str, kind: Kind| EmbeddingEntry {
        id: id.to_string(),
        kind,
        source: format!("https://example.org/{id}"),
        title: id.to_string(),
        created_at: id.to_string(),
        published_at: String::new(),
        updated_at: String::new(),
        reference: String::new(),
        color: String::new(),
        summary: String::new(),
        tags: vec![],
        feed_details: None,
        imported_at: String::new(),
        has_comment: false,
        is_unread: false,
        is_favorite: false,
        is_trashed: false,
        topics: vec![],
        entities: vec![],
        feeds: vec![],
        checksum: String::new(),
        vector: None,
    };
    let mut colored = row("colored", Kind::Entry);
    colored.color = "red".into();
    let mut tagged = row("tagged", Kind::Entry);
    tagged.tags = vec!["tag".into()];
    let mut annotated = row("annotated", Kind::Entry);
    annotated.entities = vec!["note".into()];
    let mut note = row("note", Kind::Annotation);
    note.reference = "annotated".into();
    for entry in [row("plain", Kind::Entry), colored, tagged, annotated, note] {
        db.upsert(entry).await.unwrap();
    }

    assert_eq!(
        db.saved_ids().await.unwrap(),
        HashSet::from(["colored".into(), "tagged".into(), "annotated".into()])
    );
}

#[tokio::test]
async fn color_queries_survive_cache_rebuild_and_index_creation() {
    let dir = tempfile::tempdir().unwrap();
    let writer = crate::library_writer::LibraryWriter::start(
        LibraryLocation::local(dir.path()),
        crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
    );
    writer
        .discover_tags(vec!["research".into(), "bookmark".into()])
        .await
        .unwrap();
    std::fs::create_dir_all(
        crate::library::entry_path(dir.path(), "fixture")
            .parent()
            .unwrap(),
    )
    .unwrap();
    for color in ["", "red", "orange", "yellow", "green", "blue", "violet"] {
        let id = if color.is_empty() { "unmarked" } else { color };
        let marking = if color.is_empty() {
            String::new()
        } else {
            format!("color: {color}\n")
        };
        let annotation = if color.is_empty() {
            "annotations:\n  - id: highlight\n    text: [selection]\n    occurrence: [0]\n    color: yellow\n    created_at: today\n"
        } else {
            ""
        };
        // An organizational label named bookmark must not restore marked state.
        std::fs::write(crate::library::entry_path(dir.path(), id), format!("---\nsource: https://example.org/{id}\ntitle: {id}\ntags: [research, bookmark]\n{marking}{annotation}---\n\nBody\n")).unwrap();
    }
    let mut db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let (events, _) = flume::unbounded();
    let (annotations, _) = flume::unbounded();
    for pass in 0..2 {
        if pass == 1 {
            db.replace_documents_table().await.unwrap();
        }
        for id in [
            "unmarked", "red", "orange", "yellow", "green", "blue", "violet",
        ] {
            let article = crate::persistence::articles::read_article(dir.path(), id)
                .await
                .unwrap();
            crate::embeddings::reconcile_entry(
                &article,
                &db,
                &events,
                &flume::unbounded().0,
                &annotations,
            )
            .await
            .unwrap();
        }
        db.create_missing_indexes().await.unwrap();
        assert_eq!(
            db.filter_entities(crate::types::EntityFilter::All)
                .await
                .unwrap()
                .len(),
            8
        );
        let marked = db
            .filter_entities(crate::types::EntityFilter::Bookmarked)
            .await
            .unwrap();
        assert_eq!(marked.len(), 6);
        assert!(
            marked
                .iter()
                .all(|entity| entity.color.is_some() && entity.reference.is_none())
        );
        assert_eq!(db.get_bookmarked_ids().await.unwrap().len(), 6);
        // All seven Entries carry tags, so all are Saved, including the one with an annotation.
        assert_eq!(db.saved_ids().await.unwrap().len(), 7);
        let saved = db
            .filter_entities(crate::types::EntityFilter::Saved)
            .await
            .unwrap();
        assert_eq!(saved.len(), 8);
        assert!(saved.iter().any(|entity| entity.id == "unmarked"));
        assert!(
            saved.iter().any(|entity| entity.id == "highlight"
                && entity.reference.as_deref() == Some("unmarked"))
        );
        assert!(
            db.list_entries()
                .await
                .unwrap()
                .iter()
                .find(|entry| entry.id == "unmarked")
                .unwrap()
                .color
                .is_none()
        );
    }
    writer.shutdown().await;
}

/// Explicit scale verification; isolated synthetic cache, no model download.
#[tokio::test]
#[ignore = "creates a two-million-row isolated cache for query-plan and mutation measurements"]
async fn color_queries_at_design_scale() {
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut blue = 0usize;
    let mut annotations = 0usize;
    let started = Instant::now();
    for start in (0..2_000_000).step_by(32_768) {
        let rows = (start..(start + 32_768).min(2_000_000))
            .map(|i| {
                let annotation = i % 10 == 0;
                let mut row = sample(
                    &format!("scale-{i}"),
                    if annotation { "annotation" } else { "entry" },
                    None,
                );
                row.is_favorite = false;
                row.topics.clear();
                row.color = if annotation {
                    annotations += 1;
                    "yellow".into()
                } else if i % 7 == 0 {
                    blue += 1;
                    "blue".into()
                } else {
                    String::new()
                };
                row
            })
            .collect();
        db.create_batch(rows).await.unwrap();
    }
    println!(
        "scale rows=2000000 load_ms={}",
        started.elapsed().as_millis()
    );
    let started = Instant::now();
    db.create_missing_indexes().await.unwrap();
    println!("index_ms={}", started.elapsed().as_millis());
    let (events, _) = flume::unbounded();
    for (stage, color, marked_delta, blue_delta) in [
        ("initial", None, 0usize, 0usize),
        ("assigned", Some(Some("green".to_string())), 1, 0),
        ("recolored", Some(Some("blue".to_string())), 1, 1),
        ("removed", Some(None), 0, 0),
    ] {
        if let Some(color) = color {
            let started = Instant::now();
            crate::embeddings::pipeline::update_entry_state(
                &db,
                "scale-1",
                None,
                Some(color),
                None,
                &events,
                &flume::unbounded().0,
            )
            .await
            .unwrap();
            println!("{stage} mutation_ms={}", started.elapsed().as_millis());
        }
        for (name, matching, expected) in [
            (
                "blue",
                filter::kind(Kind::Entry).and(filter::color_in(&["blue".into()])),
                blue + blue_delta,
            ),
            (
                "marked",
                filter::kind(Kind::Entry).and(filter::has_color()),
                blue + marked_delta,
            ),
            (
                "saved",
                filter::kind(Kind::Entry)
                    .and(filter::has_color())
                    .or(filter::kind(Kind::Annotation)),
                blue + marked_delta + annotations,
            ),
        ] {
            let query = db
                .table
                .query()
                .select(Select::columns(&EmbeddingsDb::SUMMARY_COLUMNS))
                .only_if_expr(matching.into_expr());
            let plan = query.explain_plan(false).await.unwrap();
            println!("{stage} {name} plan={plan}");
            assert!(plan.contains("ScalarIndex"), "missing scalar index: {plan}");
            let started = Instant::now();
            let batches: Vec<RecordBatch> =
                query.execute().await.unwrap().try_collect().await.unwrap();
            let count: usize = batches.iter().map(RecordBatch::num_rows).sum();
            println!(
                "{stage} {name} rows={count} query_ms={}",
                started.elapsed().as_millis()
            );
            assert_eq!(count, expected);
        }
    }
}

#[tokio::test]
async fn topic_vector_search_filters_before_ranking_and_limiting() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let vector = |first, second| {
        let mut vector = vec![0.0; EMBEDDING_DIM as usize];
        vector[0] = first;
        vector[1] = second;
        vector
    };
    for i in 0..6 {
        db.upsert(sample(
            &format!("entry-{i}"),
            "entry",
            Some(vector(1.0, 0.0)),
        ))
        .await
        .unwrap();
        db.upsert(sample(
            &format!("topic-{i}"),
            "topic",
            Some(vector(1.0, 0.1 + 0.1 * i as f32)),
        ))
        .await
        .unwrap();
    }
    db.upsert(sample("pending", "topic", None)).await.unwrap();
    db.upsert(sample("below-cutoff", "topic", Some(vector(0.0, 1.0))))
        .await
        .unwrap();

    for limit in [5, 10] {
        let results = db
            .search_by_vector(vector(1.0, 0.0), Some(limit), None, None, Some(Kind::Topic))
            .await
            .unwrap();
        let ids: Vec<_> = results.into_iter().map(|result| result.entry.id).collect();
        let expected: Vec<_> = (0..limit.min(6)).map(|i| format!("topic-{i}")).collect();
        assert_eq!(ids, expected);
    }
}

/// Null-vector rows must be excluded from both similarity paths: the `nearest_to`
/// ANN branch (via `vector IS NOT NULL`) and the full-scan branch (via `is_null`).
/// Also verifies lancedb 0.33 accepts `vector IS NOT NULL` on a FixedSizeList column.
#[tokio::test]
async fn null_vector_rows_excluded_from_similarity() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    db.upsert(sample(
        "embedded",
        "entry",
        Some(vec![1.0f32; EMBEDDING_DIM as usize]),
    ))
    .await
    .unwrap();
    db.upsert(sample("pending", "entry", None)).await.unwrap();

    // ANN path: nearest_to + `vector IS NOT NULL`.
    let ann = db
        .search_by_vector(vec![1.0f32; EMBEDDING_DIM as usize], None, None, None, None)
        .await
        .unwrap();
    let ann_ids: Vec<&str> = ann.iter().map(|e| e.entry.id.as_str()).collect();
    assert!(ann_ids.contains(&"embedded"), "embedded row should match");
    assert!(
        !ann_ids.contains(&"pending"),
        "null-vector row must be excluded from ANN search"
    );

    // Full-scan path: max_similarity set routes through search_scored.
    let scan = db
        .search_by_vector(
            vec![1.0f32; EMBEDDING_DIM as usize],
            None,
            Some(-1.0),
            Some(1.0),
            None,
        )
        .await
        .unwrap();
    let scan_ids: Vec<&str> = scan.iter().map(|e| e.entry.id.as_str()).collect();
    assert!(
        !scan_ids.contains(&"pending"),
        "null-vector row must be excluded from full scan"
    );
}

/// `create_missing_indexes` builds the scalar indexes, is safe to call twice, and leaves
/// id lookups and similarity queries working.
#[tokio::test]
async fn create_missing_indexes_idempotent_and_queryable() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    db.upsert(sample(
        "a",
        "entry",
        Some(vec![1.0f32; EMBEDDING_DIM as usize]),
    ))
    .await
    .unwrap();
    db.upsert(sample(
        "b",
        "entry",
        Some(vec![0.2f32; EMBEDDING_DIM as usize]),
    ))
    .await
    .unwrap();

    db.create_missing_indexes().await.unwrap();
    // Second call is a no-op (indexes already present).
    db.create_missing_indexes().await.unwrap();

    assert!(db.find_entry_by_id("a").await.unwrap().is_some());
    let related = db
        .search_by_vector(vec![1.0f32; EMBEDDING_DIM as usize], None, None, None, None)
        .await
        .unwrap();
    assert!(related.iter().any(|e| e.entry.id == "a"));
}

/// The list-read API returns only the right rows: list_entries excludes feed and
/// annotation rows, filter_bookmarked filters on state, list_entries_by_ids fetches a
/// set, and projected reads still carry summary + state.
#[tokio::test]
async fn read_api_filters_by_kind_and_state() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    let mut e1 = sample("e1", "entry", Some(vec![0.1f32; EMBEDDING_DIM as usize]));
    e1.color = "blue".into();
    e1.tags = vec!["bookmark".to_string()];
    e1.summary = "s1".to_string();
    let e2 = sample("e2", "entry", Some(vec![0.2f32; EMBEDDING_DIM as usize]));
    let feed = sample("feed1", "feed", Some(vec![0.3f32; EMBEDDING_DIM as usize]));
    let mut ann = sample(
        "ann1",
        "annotation",
        Some(vec![0.4f32; EMBEDDING_DIM as usize]),
    );
    ann.reference = "e1".to_string();

    db.upsert(e1).await.unwrap();
    db.upsert(e2).await.unwrap();
    db.upsert(feed).await.unwrap();
    db.upsert(ann).await.unwrap();

    let mut all: Vec<String> = db
        .list_entries()
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.id)
        .collect();
    all.sort();
    assert_eq!(all, vec!["e1".to_string(), "e2".to_string()]);

    let bm: Vec<String> = db
        .filter_bookmarked()
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(bm, vec!["e1".to_string()]);

    let by_id: Vec<String> = db
        .list_entries_by_ids(&["e2".to_string()])
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(by_id, vec!["e2".to_string()]);

    let e1_read = db.list_entries_by_ids(&["e1".to_string()]).await.unwrap();
    assert_eq!(e1_read[0].summary.as_deref(), Some("s1"));
    assert!(e1_read[0].color.is_some());
}

/// `get_embedding_status` counts per kind and distinguishes embedded from pending
/// (null-vector) rows; kinds with no rows are omitted.
#[tokio::test]
async fn embedding_status_counts_by_kind_and_vector() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    db.upsert(sample(
        "e1",
        "entry",
        Some(vec![0.1f32; EMBEDDING_DIM as usize]),
    ))
    .await
    .unwrap();
    db.upsert(sample("e2", "entry", None)).await.unwrap(); // pending
    db.upsert(sample(
        "f1",
        "feed",
        Some(vec![0.2f32; EMBEDDING_DIM as usize]),
    ))
    .await
    .unwrap();

    let status = db.get_embedding_status().await.unwrap();

    let entry = status
        .iter()
        .find(|s| s.kind == "entry")
        .expect("entry kind");
    assert_eq!(entry.total, 2);
    assert_eq!(entry.embedded, 1);

    let feed = status.iter().find(|s| s.kind == "feed").expect("feed kind");
    assert_eq!(feed.total, 1);
    assert_eq!(feed.embedded, 1);

    assert!(
        status
            .iter()
            .all(|s| s.kind != "annotation" && s.kind != "topic")
    );
}

/// `create_batch` inserts many rows in one call, round-tripping mixed Some/None
/// vectors, and the null-vector rows stay excluded from similarity.
#[tokio::test]
async fn add_batch_inserts_many_rows_with_mixed_vectors() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    db.create_batch(vec![
        sample("a", "entry", Some(vec![0.1f32; EMBEDDING_DIM as usize])),
        sample("b", "entry", None),
        sample("c", "topic", Some(vec![0.3f32; EMBEDDING_DIM as usize])),
    ])
    .await
    .unwrap();

    assert_eq!(db.count().await.unwrap(), 3);
    assert!(
        db.find_entry_by_id("a")
            .await
            .unwrap()
            .unwrap()
            .vector
            .is_some()
    );
    assert!(
        db.find_entry_by_id("b")
            .await
            .unwrap()
            .unwrap()
            .vector
            .is_none()
    );
    assert_eq!(
        db.find_entry_by_id("c").await.unwrap().unwrap().kind,
        Kind::Topic
    );

    let related = db
        .search_by_vector(vec![0.1f32; EMBEDDING_DIM as usize], None, None, None, None)
        .await
        .unwrap();
    assert!(related.iter().any(|e| e.entry.id == "a"));
    assert!(!related.iter().any(|e| e.entry.id == "b"));
}

/// A second handle is version-pinned and sees another handle's commits after `reload`.
#[tokio::test]
async fn read_handle_visibility_across_connections() {
    let dir = tempfile::tempdir().unwrap();
    let writer = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let reader = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    writer
        .create_batch(vec![sample("x", "entry", None)])
        .await
        .unwrap();

    let before = reader.count().await.unwrap();
    reader.reload().await.unwrap();
    let after = reader.count().await.unwrap();

    // After reload, the reader sees the writer's commit.
    assert_eq!(after, 1, "reader must see writer's commit after reload");
    // Before reload, the reader remains pinned to its open version.
    assert_eq!(
        before, 0,
        "handle is pinned to its open-version until reloaded"
    );
}

#[tokio::test]
async fn collection_rows_serialize_their_own_tag_ids() {
    use crate::types::EntityFilter;
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut parent = sample("parent", "entry", None);
    parent.tags = vec![TAG_A.into()];
    let mut annotation = sample("annotation", "annotation", None);
    annotation.reference = "parent".into();
    annotation.tags = vec![TAG_B.into()];
    let mut untagged = sample("untagged", "entry", None);
    untagged.tags.clear();
    db.create_batch(vec![parent, annotation, untagged])
        .await
        .unwrap();

    let rows = db.filter_entities(EntityFilter::All).await.unwrap();
    for (id, expected) in [
        ("parent", vec![TAG_A]),
        ("annotation", vec![TAG_B]),
        ("untagged", vec![]),
    ] {
        let row = rows.iter().find(|row| row.id == id).unwrap();
        assert_eq!(
            serde_json::to_value(row).unwrap()["tagIds"],
            serde_json::json!(expected)
        );
    }
}

#[tokio::test]
async fn listed_entities_are_dated_and_ordered_by_publisher_times() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    // Saved in the opposite order to publication.
    let mut older = sample("older", "entry", None);
    older.created_at = "2026-12-02T00:00:00Z".into();
    older.published_at = "2026-01-01T00:00:00Z".into();
    older.updated_at.clear();
    let mut newer = sample("newer", "entry", None);
    newer.created_at = "2026-12-01T00:00:00Z".into();
    newer.published_at = "2026-11-01T00:00:00Z".into();
    newer.updated_at.clear();
    // An annotation row carries a copy of its article's publisher times.
    let mut annotation = sample("annotation", "annotation", None);
    annotation.created_at = "2026-06-01T00:00:00Z".into();
    annotation.published_at = "2026-01-01T00:00:00Z".into();
    annotation.updated_at = "2026-12-03T00:00:00Z".into();
    db.create_batch(vec![older, newer, annotation])
        .await
        .unwrap();

    let mut listed = db
        .filter_entities(crate::types::EntityFilter::All)
        .await
        .unwrap();
    crate::query::filter::sort_entities(&mut listed);

    let dates: Vec<_> = listed
        .iter()
        .map(|entity| {
            let payload = serde_json::to_value(entity).unwrap();
            (entity.id.clone(), payload["effectiveAt"].clone())
        })
        .collect();
    assert_eq!(
        dates,
        [
            ("newer".into(), "2026-11-01T00:00:00Z".into()),
            ("annotation".into(), "2026-06-01T00:00:00Z".into()),
            ("older".into(), "2026-01-01T00:00:00Z".into()),
        ]
    );
}

/// Measures one Entry vector write at the design target without running the model.
#[tokio::test]
#[ignore = "loads an isolated two-million-row index"]
async fn entry_vector_write_at_design_scale() {
    use std::time::Instant;

    const ROWS: usize = 2_000_000;
    const SAMPLES: usize = 24;
    const VECTOR_SIZE: usize = EMBEDDING_DIM as usize;
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    for start in (0..ROWS).step_by(32_768) {
        let rows = (start..(start + 32_768).min(ROWS))
            .map(|i| {
                let mut row = sample(&format!("entry-{i}"), "entry", None);
                row.checksum = format!("content-{i}");
                row.color = "blue".into();
                row.tags.push(TAG_A.into());
                row.entities.push(format!("annotation-{i}"));
                row
            })
            .collect();
        db.create_batch(rows).await.unwrap();
    }

    if crate::embeddings::model::model_present() {
        let embedder = crate::embeddings::model::load_default_embedder()
            .await
            .unwrap();
        let body = "The archive carries a collection of articles and annotations. ".repeat(30);
        embedder.embed("Fixture Entry", &body).unwrap();
        let mut times = Vec::with_capacity(SAMPLES);
        for i in 0..SAMPLES {
            let title = format!("Fixture Entry {i}");
            let started = Instant::now();
            let embedding = embedder.embed(&title, &body).unwrap();
            times.push(started.elapsed());
            assert_eq!(embedding.len(), VECTOR_SIZE);
        }
        times.sort_unstable();
        println!(
            "model: median={:?} max={:?}",
            times[SAMPLES / 2],
            times.last().unwrap()
        );
    } else {
        println!("model: skipped; default model is absent");
    }

    for (mode, value) in [("pending", 0.125_f32), ("replacement", 0.25)] {
        if mode == "replacement" {
            db.create_missing_indexes().await.unwrap();
        }
        let vector = vec![value; VECTOR_SIZE];
        let mut reads = Vec::new();
        let mut writes = [Vec::new(), Vec::new()];
        for i in 0..SAMPLES * 2 {
            let id = format!("entry-{}", i * (ROWS / (SAMPLES * 2)));
            let read = Instant::now();
            let mut row = db.find_entry_by_id(&id).await.unwrap().unwrap();
            reads.push(read.elapsed());
            assert_eq!(row.vector.is_some(), mode == "replacement");
            let variant = (i + usize::from(mode == "replacement")) % 2;
            let started = Instant::now();
            match variant {
                0 => {
                    row.vector = Some(vector.clone());
                    db.upsert(row).await.unwrap();
                }
                _ => {
                    let predicate = format!(
                        "kind = 'entry' AND id = '{id}' AND checksum = '{}'",
                        row.checksum
                    );
                    let expression =
                        format!("[{}]", vec![value.to_string(); VECTOR_SIZE].join(", "));
                    let updated = db
                        .table
                        .update()
                        .only_if(predicate)
                        .column("vector", &expression)
                        .column("checksum", format!("'{}'", row.checksum))
                        .execute()
                        .await
                        .unwrap();
                    assert_eq!(updated.rows_updated, 1);
                    let elapsed = started.elapsed();
                    let after = db.find_entry_by_id(&id).await.unwrap().unwrap();
                    assert_eq!(after.vector.as_deref(), Some(vector.as_slice()));
                    assert_eq!(after.checksum, row.checksum);
                    assert_eq!(after.tags, row.tags);
                    assert_eq!(after.topics, row.topics);
                    assert_eq!(after.entities, row.entities);
                    assert_eq!(after.is_favorite, row.is_favorite);
                    assert_eq!(after.is_unread, row.is_unread);
                    assert_eq!(after.color, row.color);
                    writes[variant].push(elapsed);
                    continue;
                }
            }
            writes[variant].push(started.elapsed());
        }
        for (operation, times) in [("read", &mut reads), ("delete+insert", &mut writes[0])] {
            times.sort_unstable();
            println!(
                "{mode} {operation}: median={:?} max={:?}",
                times[times.len() / 2],
                times.last().unwrap()
            );
        }
        writes[1].sort_unstable();
        println!(
            "{mode} targeted: median={:?} max={:?}",
            writes[1][SAMPLES / 2],
            writes[1].last().unwrap()
        );
    }

    let expression = format!("[{}]", vec!["0.125"; VECTOR_SIZE].join(", "));
    let stale = db
        .table
        .update()
        .only_if("kind = 'entry' AND id = 'entry-0' AND checksum = 'stale'")
        .column("vector", &expression)
        .execute()
        .await
        .unwrap();
    assert_eq!(stale.rows_updated, 0);
    drop(db);
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let persisted = db.find_entry_by_id("entry-0").await.unwrap().unwrap();
    assert_eq!(persisted.vector, Some(vec![0.25; VECTOR_SIZE]));
    assert_eq!(persisted.checksum, "content-0");
    for (id, expected) in [("missing", 0), ("duplicate", 2)] {
        if expected > 0 {
            db.create_batch((0..expected).map(|_| sample(id, "entry", None)).collect())
                .await
                .unwrap();
        }
        let result = db
            .table
            .update()
            .only_if(format!("id = '{id}'"))
            .column("vector", &expression)
            .execute()
            .await
            .unwrap();
        assert_eq!(result.rows_updated, expected as u64);
    }
}

#[tokio::test]
async fn trash_keeps_vectors_and_tag_candidates_outside_normal_queries() {
    use crate::types::EntityFilter;
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut vector = vec![0.0; EMBEDDING_DIM as usize];
    vector[0] = 1.0;
    let mut article = sample("trashed", "entry", Some(vector.clone()));
    let mut annotation = sample("passage", "annotation", Some(vector.clone()));
    article.tags = vec![TAG_A.into()];
    annotation.tags = vec![TAG_A.into()];
    annotation.reference = article.id.clone();
    let live = sample("live", "entry", Some(vector.clone()));
    db.create_batch(vec![article, annotation, live])
        .await
        .unwrap();

    db.update_article_trash("trashed", true).await.unwrap();
    assert_eq!(db.all_entities_counts().await.unwrap().entry_count, 1);
    assert_eq!(
        db.filter_entities(EntityFilter::All).await.unwrap().len(),
        1
    );
    assert_eq!(db.count_tag_assignments(TAG_A).await.unwrap(), 0);
    assert_eq!(
        db.tag_entry_id_batch(TAG_A, None, 1024).await.unwrap(),
        vec!["trashed"]
    );
    for max_similarity in [None, Some(1.0)] {
        assert!(
            db.search_related("live", Some(12), None, max_similarity, None)
                .await
                .unwrap()
                .is_empty()
        );
        let ids: HashSet<_> = db
            .search_related("trashed", Some(12), None, max_similarity, None)
            .await
            .unwrap()
            .into_iter()
            .map(|result| result.entry.id)
            .collect();
        assert_eq!(ids, HashSet::from(["live".into(), "passage".into()]));
    }

    db.update_tag_batch(TAG_A, None, &["trashed".into()])
        .await
        .unwrap();
    db.update_article_trash("trashed", false).await.unwrap();
    for id in ["trashed", "passage"] {
        let row = db.find_entry_by_id(id).await.unwrap().unwrap();
        assert!(!row.is_trashed);
        assert_eq!(row.vector.as_ref(), Some(&vector));
        assert!(row.tags.is_empty());
    }
}

#[tokio::test]
async fn readonly_queries_accept_a_table_without_the_trash_column() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    db.upsert(sample("live", "entry", None)).await.unwrap();
    db.table.drop_columns(&["is_trashed"]).await.unwrap();
    let old = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    assert_eq!(old.all_entities_counts().await.unwrap().entry_count, 1);
    assert_eq!(old.list_entries().await.unwrap()[0].id, "live");
    assert!(
        old.table
            .schema()
            .await
            .unwrap()
            .field_with_name("is_trashed")
            .is_err()
    );
    let upgraded = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    assert_eq!(upgraded.all_entities_counts().await.unwrap().entry_count, 1);
}

/// Asserts that `is_saved` selects exactly the rows the expression it derives from selects.
async fn assert_saved_state_is_derived(db: &EmbeddingsDb) -> usize {
    let derived = filter::IS_SAVED_SQL;
    let count = |matching: String| db.table.count_rows(Some(matching));
    let saved = count("is_saved".into()).await.unwrap();
    assert_eq!(count(derived.into()).await.unwrap(), saved);
    assert_eq!(
        count(format!("is_saved AND {derived}")).await.unwrap(),
        saved
    );
    saved
}

#[tokio::test]
async fn a_comment_keeps_an_article_saved_when_its_color_and_tags_change() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    db.create_batch(vec![sample("commented", "entry", Some(vec![0.5; 384]))])
        .await
        .unwrap();
    let id = ["commented".to_owned()];
    db.update_comment_batch(&id, true).await.unwrap();
    db.update_color_batch(&id, "blue").await.unwrap();
    db.update_entry_tag_ids("commented", &[TAG_A.into()])
        .await
        .unwrap();
    db.update_color_batch(&id, "").await.unwrap();
    db.update_entry_tag_ids("commented", &[]).await.unwrap();
    assert_eq!(assert_saved_state_is_derived(&db).await, 1);
    assert_eq!(db.commented_ids().await.unwrap(), HashSet::from(id.clone()));

    db.update_comment_batch(&id, false).await.unwrap();
    assert_eq!(assert_saved_state_is_derived(&db).await, 0);
    let row = db.find_entry_by_id("commented").await.unwrap().unwrap();
    assert!(row.vector.is_some());
}

#[tokio::test]
async fn a_table_without_the_record_of_comments_can_be_read_and_upgraded() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut colored = sample("colored", "entry", None);
    colored.color = "red".into();
    colored.imported_at = "2026-01-01T00:00:00Z".into();
    db.create_batch(vec![sample("plain", "entry", None), colored])
        .await
        .unwrap();
    db.drop_column("has_comment").await;

    let saved = crate::types::EntityFilter::Saved;
    let old = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    assert_eq!(old.filter_entities(saved).await.unwrap().len(), 1);
    let criteria = EntityCriteria::default();
    let matching = old.list_embedded_matching(&criteria).await.unwrap();
    assert_eq!(matching.len(), 2);
    assert_eq!(old.list_imported_entries(saved).await.unwrap().len(), 1);

    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    assert!(db.commented_ids().await.unwrap().is_empty());
    assert_eq!(assert_saved_state_is_derived(&db).await, 1);
    db.update_comment_batch(&["plain".into()], true)
        .await
        .unwrap();
    assert_eq!(assert_saved_state_is_derived(&db).await, 2);
}

#[tokio::test]
async fn saved_state_is_derived_at_startup_and_by_color_and_tag_writes() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut colored = sample("colored", "entry", None);
    colored.color = "red".into();
    let mut tagged = sample("tagged", "entry", None);
    tagged.tags = vec![TAG_A.into()];
    let mut annotated = sample("annotated", "entry", None);
    annotated.entities = vec!["note".into()];
    let mut note = sample("note", "annotation", None);
    note.reference = "annotated".into();
    let rows = vec![
        sample("plain", "entry", None),
        colored,
        tagged,
        annotated,
        note,
    ];
    db.create_batch(rows).await.unwrap();
    db.table.drop_columns(&["is_saved"]).await.unwrap();
    let saved = HashSet::from(["colored".into(), "tagged".into(), "annotated".into()]);

    let old = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    assert_eq!(old.saved_ids().await.unwrap(), saved);
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    db.create_missing_indexes().await.unwrap();
    assert_eq!(db.saved_ids().await.unwrap(), saved);
    assert_eq!(assert_saved_state_is_derived(&db).await, 4);

    db.update_color_batch(&["plain".into()], "blue")
        .await
        .unwrap();
    db.update_color_batch(&["colored".into()], "")
        .await
        .unwrap();
    assert_eq!(assert_saved_state_is_derived(&db).await, 4);
    db.update_entry_tag_ids("colored", &[TAG_B.into()])
        .await
        .unwrap();
    db.update_entry_tag_ids("tagged", &[]).await.unwrap();
    assert_eq!(assert_saved_state_is_derived(&db).await, 4);
    db.update_entry_tag_ids("tagged", &[TAG_A.into()])
        .await
        .unwrap();
    db.update_tag_batch(TAG_A, Some(TAG_B), &["tagged".into()])
        .await
        .unwrap();
    db.update_tag_batch(TAG_B, None, &["colored".into()])
        .await
        .unwrap();
    assert_eq!(assert_saved_state_is_derived(&db).await, 4);
    assert_eq!(
        db.saved_ids().await.unwrap(),
        HashSet::from(["plain".into(), "tagged".into(), "annotated".into()])
    );
}

#[tokio::test]
async fn titles_are_listed_as_text_or_as_saved_when_the_table_lacks_the_text() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let rows = ["entry", "feed", "annotation", "topic"].map(|kind| {
        let mut row = sample(kind, kind, None);
        row.title = "Using &lt;canvas&gt;".into();
        row
    });
    db.create_batch(rows.into()).await.unwrap();
    let titles = async |db: &EmbeddingsDb| -> HashMap<String, String> {
        let listed = db.list().await.unwrap();
        listed.into_iter().map(|row| (row.id, row.title)).collect()
    };
    let listed = titles(&db).await;
    assert_eq!(listed["entry"], "Using <canvas>");
    assert_eq!(listed["feed"], "Using <canvas>");
    assert_eq!(listed["annotation"], "Using <canvas>");
    assert_eq!(listed["topic"], "Using <canvas>");

    db.table
        .drop_columns(&["title_text", "summary_text"])
        .await
        .unwrap();
    let old = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    assert_eq!(titles(&old).await["entry"], "Using &lt;canvas&gt;");
    // Only articles and annotations match these criteria.
    for (text, found) in [("&lt;canvas", 2), ("<canvas>", 0)] {
        let criteria = EntityCriteria {
            text: text.into(),
            ..Default::default()
        };
        let matching = old.list_embedded_matching(&criteria).await.unwrap();
        assert_eq!(matching.len(), found, "{text}");
    }
}

#[tokio::test]
async fn hostile_values_match_only_themselves_in_queries_counts_updates_and_deletes() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let hostile = filter::tests::HOSTILE;
    let ids: Vec<String> = hostile
        .iter()
        .map(|id| (*id).to_owned())
        .chain(["plain".to_owned(), "x".to_owned(), "a".to_owned()])
        .collect();
    let mut rows = Vec::new();
    for id in &ids {
        let mut row = sample(id, "entry", None);
        row.is_unread = true;
        rows.push(row);
        let mut note = sample(&format!("note-{id}"), "annotation", None);
        note.reference = id.clone();
        rows.push(note);
    }
    db.create_batch(rows).await.unwrap();
    db.create_missing_indexes().await.unwrap();
    let total = ids.len() * 2;

    for value in hostile {
        let matching = filter::id(value);
        assert_eq!(db.find_entry_by_id(value).await.unwrap().unwrap().id, value);
        assert_eq!(
            rows::count(&db.table, Some(matching)).await.unwrap(),
            1,
            "{value}"
        );
        assert_eq!(
            db.filter_annotation_meta_by_article(value)
                .await
                .unwrap()
                .into_keys()
                .collect::<Vec<_>>(),
            [format!("note-{value}")]
        );
        let expected = HashSet::from([value.to_owned(), "plain".to_owned()]);
        assert_eq!(
            db.list_entries_by_ids(&[value.to_owned(), "plain".to_owned()])
                .await
                .unwrap()
                .into_iter()
                .map(|entry| entry.id)
                .collect::<HashSet<_>>(),
            expected
        );
    }

    // An update changes only the named row.
    for value in hostile {
        db.update_unread_batch(&[value.to_owned()], false)
            .await
            .unwrap();
    }
    let unread = db.unread_ids().await.unwrap();
    assert_eq!(
        unread,
        HashSet::from(["plain".to_owned(), "x".to_owned(), "a".to_owned()])
    );
    db.update_article_trash(hostile[2], true).await.unwrap();
    assert_eq!(
        db.trashed_ids().await.unwrap(),
        HashSet::from([hostile[2].to_owned(), format!("note-{}", hostile[2])])
    );

    // A delete removes only the named row.
    for value in hostile {
        db.delete_by_id(value).await.unwrap();
    }
    assert_eq!(db.count().await.unwrap(), total - hostile.len());
    db.delete_by_ids(
        &hostile
            .iter()
            .map(|id| format!("note-{id}"))
            .collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    assert_eq!(db.count().await.unwrap(), total - 2 * hostile.len());
    for id in ["plain", "x", "a"] {
        assert!(db.find_entry_by_id(id).await.unwrap().is_some(), "{id}");
    }
}

async fn memberships(db: &EmbeddingsDb) -> HashMap<String, Option<Vec<String>>> {
    db.feed_memberships().await.unwrap()
}

fn feeds(ids: &[&str]) -> Option<Vec<String>> {
    Some(ids.iter().map(ToString::to_string).collect())
}

#[tokio::test]
async fn feed_membership_follows_each_feed_and_survives_other_writes() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut note = sample("note", "annotation", None);
    note.reference = "a".into();
    db.create_batch(vec![
        sample("a", "entry", None),
        sample("b", "entry", None),
        sample("c", "entry", None),
        note,
    ])
    .await
    .unwrap();
    let ids = |ids: &[&str]| ids.iter().map(ToString::to_string).collect::<Vec<_>>();

    // An article without a row and an annotation are not given the Feed.
    db.update_feed_members("f1", &ids(&["a", "b", "missing", "note"]))
        .await
        .unwrap();
    db.update_feed_members("f2", &ids(&["b", "c"]))
        .await
        .unwrap();
    let rows = memberships(&db).await;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows["a"], feeds(&["f1"]));
    assert_eq!(rows["b"], feeds(&["f1", "f2"]));
    assert_eq!(rows["c"], feeds(&["f2"]));
    assert!(
        db.find_entry_by_id("note")
            .await
            .unwrap()
            .unwrap()
            .feeds
            .is_empty()
    );

    // Other column updates and rewrites of a read row keep the Feeds.
    db.update_unread_batch(&["b".to_string()], false)
        .await
        .unwrap();
    let row = db.find_entry_by_id("b").await.unwrap().unwrap();
    assert!(!row.is_unread);
    db.upsert(row).await.unwrap();
    assert_eq!(memberships(&db).await["b"], feeds(&["f1", "f2"]));

    // An article that leaves a Feed loses only that Feed.
    db.update_feed_members("f1", &ids(&["b"])).await.unwrap();
    let rows = memberships(&db).await;
    assert_eq!(rows["a"], feeds(&[]));
    assert_eq!(rows["b"], feeds(&["f1", "f2"]));

    // A deleted Feed leaves every row.
    db.update_feed_members("f2", &[]).await.unwrap();
    let rows = memberships(&db).await;
    assert_eq!(rows["b"], feeds(&["f1"]));
    assert_eq!(rows["c"], feeds(&[]));
}

#[tokio::test]
async fn feed_membership_is_added_to_an_older_table_and_filled_by_reconciling() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    db.create_batch(vec![sample("a", "entry", None), sample("b", "entry", None)])
        .await
        .unwrap();
    db.table.drop_columns(&["feeds"]).await.unwrap();

    // A read-only handle on the older table reads no Feeds.
    let old = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let matching = old
        .list_embedded_matching(&EntityCriteria::default())
        .await
        .unwrap();
    assert_eq!(matching.len(), 2);
    assert!(matching.iter().all(|row| row.feed_ids.is_none()));

    // Opening it for writing adds the column, empty until recovery fills it.
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let rows = memberships(&db).await;
    assert_eq!(rows["a"], None);
    assert_eq!(rows["b"], None);
    let matching = db
        .list_embedded_matching(&EntityCriteria::default())
        .await
        .unwrap();
    assert!(matching.iter().all(|row| row.feed_ids.is_none()));

    let expected = HashMap::from([("a".to_string(), vec!["f1".to_string(), "f2".to_string()])]);
    assert_eq!(db.reconcile_feed_members(&expected).await.unwrap(), 2);
    let rows = memberships(&db).await;
    assert_eq!(rows["a"], feeds(&["f1", "f2"]));
    assert_eq!(rows["b"], feeds(&[]));
    let matching = db
        .list_embedded_matching(&EntityCriteria::default())
        .await
        .unwrap();
    assert!(matching.iter().all(|row| row.feed_ids.is_some()));

    // Rows that agree are left alone; a row whose Feeds drifted is corrected.
    assert_eq!(db.reconcile_feed_members(&expected).await.unwrap(), 0);
    db.update_feed_members("f3", &["b".to_string()])
        .await
        .unwrap();
    assert_eq!(db.reconcile_feed_members(&expected).await.unwrap(), 1);
    assert_eq!(memberships(&db).await["b"], feeds(&[]));
    db.create_missing_indexes().await.unwrap();
}

fn axis(x: f32, y: f32) -> Vec<f32> {
    let mut vector = vec![0.0; EMBEDDING_DIM as usize];
    vector[0] = x;
    vector[1] = y;
    vector
}

async fn topics_of(db: &EmbeddingsDb, id: &str) -> Vec<String> {
    db.find_entry_by_id(id).await.unwrap().unwrap().topics
}

#[tokio::test]
async fn topic_membership_is_scored_when_rows_and_topics_change() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    // Until the Topics load, a row keeps what it carries, as from before
    // membership was saved.
    db.upsert(sample("legacy", "entry", Some(axis(1.0, 0.0))))
        .await
        .unwrap();
    db.upsert(sample("east", "topic", Some(axis(1.0, 0.0))))
        .await
        .unwrap();
    db.upsert(sample("north", "topic", Some(axis(0.0, 1.0))))
        .await
        .unwrap();
    assert_eq!(topics_of(&db, "legacy").await, ["topic-1", "topic-2"]);

    db.load_topics(&HashMap::from([
        ("east".to_string(), 0.9),
        ("north".to_string(), 0.9),
    ]))
    .await
    .unwrap();
    // A written row is scored; a row without a vector belongs to no Topic.
    db.upsert(sample("eastern", "entry", Some(axis(1.0, 0.1))))
        .await
        .unwrap();
    let mut note = sample("note", "annotation", Some(axis(0.1, 1.0)));
    note.reference = "eastern".into();
    db.upsert(note).await.unwrap();
    db.upsert(sample("pending", "entry", None)).await.unwrap();
    assert_eq!(topics_of(&db, "eastern").await, ["east"]);
    assert_eq!(topics_of(&db, "note").await, ["north"]);
    assert!(topics_of(&db, "pending").await.is_empty());

    // Recovery corrects the row written before, and then finds nothing to do.
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 1);
    assert_eq!(topics_of(&db, "legacy").await, ["east"]);
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 0);

    // A lower threshold admits the rows that now reach it, the exact value included.
    assert!(db.set_topic("north", 0.0).await.unwrap());
    assert_eq!(db.rescore_topic("north").await.unwrap(), 2);
    assert_eq!(topics_of(&db, "eastern").await, ["east", "north"]);
    assert_eq!(topics_of(&db, "legacy").await, ["east", "north"]);
    assert!(!db.set_topic("north", 0.0).await.unwrap(), "unchanged");

    // A Topic lists the rows that record it, most similar first.
    let members: Vec<String> = db
        .topic_members("north", None)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.entry.id)
        .collect();
    assert_eq!(members, ["note", "eastern", "legacy"]);

    // A deleted Topic leaves every row.
    assert!(db.forget_topic("north"));
    assert_eq!(db.rescore_topic("north").await.unwrap(), 3);
    assert_eq!(topics_of(&db, "eastern").await, ["east"]);
    assert!(topics_of(&db, "note").await.is_empty());
    assert!(db.topic_members("north", None).await.unwrap().is_empty());
}

/// Opens the index as a new start of the app does, with the Topic files' thresholds.
async fn start_with_topics(dir: &std::path::Path, thresholds: &[(&str, f32)]) -> EmbeddingsDb {
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir))
        .await
        .unwrap();
    let thresholds = thresholds
        .iter()
        .map(|(id, threshold)| (id.to_string(), *threshold))
        .collect();
    db.load_topics(&thresholds).await.unwrap();
    db
}

/// An index whose rows are all scored against the Topics `east` and `north` at 0.9.
async fn index_with_scored_topics(dir: &std::path::Path) -> EmbeddingsDb {
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir))
        .await
        .unwrap();
    db.create_batch(vec![
        sample("east", "topic", Some(axis(1.0, 0.0))),
        sample("north", "topic", Some(axis(0.0, 1.0))),
        sample("eastern", "entry", Some(axis(1.0, 0.1))),
        sample("between", "entry", Some(axis(1.0, 1.0))),
    ])
    .await
    .unwrap();
    let db = start_with_topics(dir, &[("east", 0.9), ("north", 0.9)]).await;
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 2);
    assert_eq!(topics_of(&db, "eastern").await, ["east"]);
    assert!(topics_of(&db, "between").await.is_empty());
    db
}

/// Saves Topics for a row without scoring it, which only a comparison can notice.
async fn save_topics_unscored(db: &EmbeddingsDb, id: &str, topics: &[&str]) {
    let change = |_: &str, _: &[String]| topics.iter().map(|id| id.to_string()).collect();
    let update = rows::RowUpdate {
        topics: Some(&change),
        ..Default::default()
    };
    rows::update(&db.table, filter::id(id), &update, 1, &|| Ok(()))
        .await
        .unwrap();
}

#[tokio::test]
async fn recovery_scores_rows_only_against_topics_that_changed() {
    let dir = tempfile::tempdir().unwrap();
    let db = index_with_scored_topics(dir.path()).await;
    save_topics_unscored(&db, "eastern", &["north"]).await;

    // Nothing changed, so no row is compared and the planted value stays.
    let db = start_with_topics(dir.path(), &[("east", 0.9), ("north", 0.9)]).await;
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 0);
    assert_eq!(topics_of(&db, "eastern").await, ["north"]);

    // The file of `north` changed while the app was closed. Only `north` is compared.
    let db = start_with_topics(dir.path(), &[("east", 0.9), ("north", 0.5)]).await;
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 2);
    assert!(
        topics_of(&db, "eastern").await.is_empty(),
        "`east` is not compared"
    );
    assert_eq!(topics_of(&db, "between").await, ["north"]);
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 0);
}

#[tokio::test]
async fn a_scored_topic_change_leaves_nothing_for_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let db = index_with_scored_topics(dir.path()).await;
    assert!(db.set_topic("north", 0.5).await.unwrap());
    assert_eq!(db.rescore_topic("north").await.unwrap(), 1);
    save_topics_unscored(&db, "between", &[]).await;

    let db = start_with_topics(dir.path(), &[("east", 0.9), ("north", 0.5)]).await;
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 0);
    assert!(topics_of(&db, "between").await.is_empty(), "not compared");
}

#[tokio::test]
async fn recovery_finishes_an_interrupted_topic_change_that_was_then_undone() {
    // The app stops after a row is scored against the new threshold, before the other
    // rows are. The threshold is then the original one again at the next start.
    for loaded_at_start in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut db = index_with_scored_topics(dir.path()).await;
        if loaded_at_start {
            db = start_with_topics(dir.path(), &[("east", 0.9), ("north", 0.5)]).await;
        } else {
            assert!(db.set_topic("north", 0.5).await.unwrap());
        }
        db.upsert(sample("between", "entry", Some(axis(1.0, 1.0))))
            .await
            .unwrap();
        assert_eq!(topics_of(&db, "between").await, ["north"]);

        let db = start_with_topics(dir.path(), &[("east", 0.9), ("north", 0.9)]).await;
        assert_eq!(db.reconcile_topic_members().await.unwrap(), 1);
        assert!(topics_of(&db, "between").await.is_empty());
    }
}

#[tokio::test]
async fn recovery_removes_a_topic_whose_deletion_was_interrupted() {
    let dir = tempfile::tempdir().unwrap();
    let db = index_with_scored_topics(dir.path()).await;
    db.delete_by_id("east").await.unwrap();

    let db = start_with_topics(dir.path(), &[("north", 0.9)]).await;
    assert_eq!(topics_of(&db, "eastern").await, ["east"]);
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 1);
    assert!(topics_of(&db, "eastern").await.is_empty());
}

#[tokio::test]
async fn recovery_scores_a_topic_restored_after_its_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let db = index_with_scored_topics(dir.path()).await;
    db.delete_by_id("east").await.unwrap();
    assert!(db.forget_topic("east"));
    assert_eq!(db.rescore_topic("east").await.unwrap(), 1);
    // The app stops after the restored row is written, before the rows are scored.
    db.upsert(sample("east", "topic", Some(axis(1.0, 0.0))))
        .await
        .unwrap();

    let db = start_with_topics(dir.path(), &[("east", 0.9), ("north", 0.9)]).await;
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 1);
    assert_eq!(topics_of(&db, "eastern").await, ["east"]);
}

#[tokio::test]
async fn recovery_scores_every_topic_when_the_records_are_lost() {
    let dir = tempfile::tempdir().unwrap();
    let path = crate::library::topic_records_path(&LibraryLocation::local(dir.path()));
    for damaged in [false, true] {
        let db = index_with_scored_topics(dir.path()).await;
        save_topics_unscored(&db, "eastern", &["north"]).await;
        if damaged {
            std::fs::write(&path, "{").unwrap();
        } else {
            std::fs::remove_file(&path).unwrap();
        }

        let db = start_with_topics(dir.path(), &[("east", 0.9), ("north", 0.9)]).await;
        assert_eq!(db.reconcile_topic_members().await.unwrap(), 1);
        assert_eq!(topics_of(&db, "eastern").await, ["east"]);
        db.delete_by_ids(&["east", "north", "eastern", "between"].map(String::from))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn recovery_scores_a_row_written_before_the_topics_loaded() {
    let dir = tempfile::tempdir().unwrap();
    index_with_scored_topics(dir.path()).await;
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let mut missed = sample("missed", "entry", Some(axis(0.1, 1.0)));
    missed.topics.clear();
    db.upsert(missed).await.unwrap();

    let db = start_with_topics(dir.path(), &[("east", 0.9), ("north", 0.9)]).await;
    assert_eq!(db.reconcile_topic_members().await.unwrap(), 1);
    assert_eq!(topics_of(&db, "missed").await, ["north"]);
}

#[tokio::test]
async fn related_kinds_exclude_topics_and_feeds_before_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let at = |angle: f32| {
        let mut vector = vec![0.0; EMBEDDING_DIM as usize];
        vector[0] = angle.cos();
        vector[1] = angle.sin();
        Some(vector)
    };
    let mut rows = vec![
        sample("query", "entry", at(0.0)),
        sample("topic", "topic", at(0.001)),
        sample("feed", "feed", at(0.002)),
    ];
    for i in 0..13 {
        let kind = if i % 2 == 0 { "entry" } else { "annotation" };
        rows.push(sample(
            &format!("match-{i:02}"),
            kind,
            at(0.01 + i as f32 * 0.01),
        ));
    }
    db.create_batch(rows).await.unwrap();

    let kinds = [Kind::Entry, Kind::Annotation, Kind::Note];
    for max_similarity in [None, Some(1.0)] {
        let ids: Vec<_> = db
            .search_related("query", Some(12), Some(0.5), max_similarity, Some(&kinds))
            .await
            .unwrap()
            .into_iter()
            .map(|result| result.entry.id)
            .collect();
        let expected: Vec<_> = (0..12).map(|i| format!("match-{i:02}")).collect();
        assert_eq!(ids, expected);
    }

    let unrestricted: Vec<_> = db
        .search_related("query", Some(12), Some(0.5), None, None)
        .await
        .unwrap()
        .into_iter()
        .map(|result| result.entry.id)
        .collect();
    assert_eq!(&unrestricted[..2], ["topic", "feed"]);
}

#[tokio::test]
async fn delete_index_directory_covers_healthy_damaged_and_missing_indexes_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let lock = crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
    let index = crate::library::index_path(&LibraryLocation::local(dir.path()));
    let retired = crate::library::retired_index_path(&LibraryLocation::local(dir.path()));
    let kept = index.parent().unwrap().join("tags.yaml");
    std::fs::write(&kept, "kept").unwrap();

    let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &lock)
        .await
        .unwrap();
    db.create_batch(vec![sample("a", "entry", None)])
        .await
        .unwrap();
    drop(db);
    EmbeddingsDb::delete_index_directory(&LibraryLocation::local(dir.path()), &lock).unwrap();
    assert!(!index.exists());
    assert!(!retired.exists());
    EmbeddingsDb::delete_index_directory(&LibraryLocation::local(dir.path()), &lock).unwrap();

    // Damaged: the table is present and cannot be opened.
    let table = index.join("documents.lance");
    std::fs::create_dir_all(table.join("_versions")).unwrap();
    std::fs::write(table.join("_versions/1.manifest"), "damaged").unwrap();
    assert!(
        EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &lock)
            .await
            .is_err()
    );
    assert!(table.exists(), "a failed open keeps the index");
    EmbeddingsDb::delete_index_directory(&LibraryLocation::local(dir.path()), &lock).unwrap();
    std::fs::write(&index, "a file in place of the index").unwrap();
    EmbeddingsDb::delete_index_directory(&LibraryLocation::local(dir.path()), &lock).unwrap();

    // Files left by an interrupted deletion are removed by the next open.
    std::fs::create_dir_all(retired.join("documents.lance")).unwrap();
    let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &lock)
        .await
        .unwrap();
    assert_eq!(db.count().await.unwrap(), 0);
    assert!(!retired.exists());
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "kept");
}

#[tokio::test]
async fn topic_counts_cover_entries_and_annotations_with_and_without_the_saved_column() {
    use crate::query::topics::{TopicCounts, topic_counts};

    let row = |id: &str, kind: &str, topics: &[&str]| {
        let mut row = sample(id, kind, None);
        row.is_unread = false;
        row.topics = topics.iter().map(|&id| id.into()).collect();
        row
    };
    let mut unread = row("unread", "entry", &["one", "two"]);
    unread.is_unread = true;
    let mut colored = row("colored", "entry", &["one"]);
    colored.color = "red".into();
    let mut tagged = row("tagged", "entry", &["one"]);
    tagged.tags = vec![TAG_A.into()];
    let mut annotated = row("annotated", "entry", &["one"]);
    annotated.entities = vec!["note".into()];
    // An annotation is never unread, whatever its row records.
    let mut note = row("note", "annotation", &["one", "two"]);
    note.reference = "annotated".into();
    note.is_unread = true;
    let mut trashed = row("trashed", "entry", &["one", "trash-only"]);
    trashed.is_unread = true;
    trashed.color = "red".into();
    trashed.is_trashed = true;
    let rows = vec![
        unread,
        colored,
        tagged,
        annotated,
        note,
        trashed,
        row("no-topic", "entry", &[]),
        row("topic", "topic", &["one"]),
    ];
    let counts = |entry_count, unread_count, saved_count| TopicCounts {
        entry_count,
        unread_count,
        saved_count,
    };
    let expected = HashMap::from([
        ("one".to_owned(), counts(5, 1, 4)),
        ("two".to_owned(), counts(2, 1, 1)),
    ]);

    let dir = tempfile::tempdir().unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    db.create_batch(rows).await.unwrap();
    assert_eq!(topic_counts(&db).await.unwrap(), expected);

    db.table.drop_columns(&["is_saved"]).await.unwrap();
    let old = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    assert!(!old.has_saved_column);
    assert_eq!(topic_counts(&old).await.unwrap(), expected);
}
