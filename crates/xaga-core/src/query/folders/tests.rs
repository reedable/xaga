use super::*;
use crate::library::LibraryLocation;
use crate::{
    embeddings::EmbeddingEntry,
    library::{self, LibraryVersion},
    query::library_filter::{LibraryFilter, match_library},
};

const TAG: &str = "00000000-0000-4000-8000-000000000001";
const FOLDER: &str = "00000000-0000-4000-8000-000000000002";
const BROKEN: &str = "00000000-0000-4000-8000-000000000003";
const AS_OF: &str = "2026-06-01T00:00:00Z";

/// An unread article created on day `day` of May. A row that needs more sets it.
fn article(id: &str, day: u32) -> EmbeddingEntry {
    EmbeddingEntry {
        id: id.into(),
        kind: Kind::Entry,
        source: format!("https://other.example/{id}"),
        title: id.into(),
        created_at: format!("2026-05-{day:02}T00:00:00Z"),
        published_at: String::new(),
        updated_at: String::new(),
        checksum: String::new(),
        reference: String::new(),
        color: String::new(),
        summary: String::new(),
        tags: vec![],
        topics: vec![],
        entities: vec![],
        feeds: vec![],
        feed_details: None,
        imported_at: String::new(),
        is_unread: true,
        is_favorite: false,
        is_trashed: false,
        has_comment: false,
        vector: None,
    }
}

fn write(path: std::path::PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

async fn listed(library: &Path, db: &EmbeddingsDb, id: &str, filter: EntityFilter) -> Vec<String> {
    list_folder_entities(library, db, id, filter, AS_OF, None)
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.id)
        .collect()
}

/// The articles, unread articles, and Saved items of the folder `id`.
async fn counted(library: &Path, db: &EmbeddingsDb, id: &str) -> [usize; 3] {
    let counts = count_folders(library, db, AS_OF, None).await.unwrap();
    let folder = counts.iter().find(|folder| folder.id == id).unwrap();
    [folder.entry_count, folder.unread_count, folder.saved_count]
}

#[tokio::test]
async fn a_folder_lists_and_counts_what_every_favorite_in_it_lists_once() {
    let directory = tempfile::tempdir().unwrap();
    let library = directory.path();
    write(
        library::favorites_path(library),
        &format!(
            "favorites:
  - type: feed
    id: outside
  - type: group
    id: all
    title: All
    children:
      - {{ type: feed, id: news }}
      - {{ type: site, hostname: site.example }}
      - {{ type: entry, id: favorite }}
      - {{ type: feed, id: deleted }}
      - {{ type: tag, id: {BROKEN} }}
      - {{ type: smart-folder, id: {BROKEN} }}
      - {{ type: smart-folder, id: unknown }}
      - type: group
        id: nested
        title: Nested
        children:
          - {{ type: topic, id: films }}
          - {{ type: tag, id: {TAG} }}
          - {{ type: smart-folder, id: {FOLDER} }}
  - type: group
    id: empty
    title: Empty
    children: []
"
        ),
    );
    write(
        library::tags_path(library),
        &format!("tags:\n  - id: {TAG}\n    name: Tagged\n"),
    );
    write(
        library::smart_folders_path(library),
        &serde_json::json!([
            { "id": FOLDER, "name": "Red", "criteria": { "colors": ["red"] } },
            { "id": BROKEN, "name": "Broken", "criteria": { "tagIds": [BROKEN] } },
        ])
        .to_string(),
    );
    let db = EmbeddingsDb::open(&LibraryLocation::local(library))
        .await
        .unwrap();
    let mut everywhere = article("everywhere", 9);
    everywhere.source = "https://www.site.example/everywhere".into();
    everywhere.feeds = vec!["news".into(), "outside".into()];
    everywhere.topics = vec!["films".into()];
    everywhere.tags = vec![TAG.into()];
    everywhere.color = "red".into();
    let mut read = article("feed", 8);
    read.feeds = vec!["news".into()];
    read.is_unread = false;
    let mut site = article("site", 7);
    site.source = "https://site.example/a".into();
    let mut topic = article("topic", 6);
    topic.topics = vec!["films".into()];
    let mut note = article("note", 5);
    note.kind = Kind::Annotation;
    note.reference = "other".into();
    note.is_unread = false;
    note.tags = vec![TAG.into()];
    // An annotation has its article's address but does not belong to its Site.
    let mut site_note = article("site-note", 5);
    site_note.kind = Kind::Annotation;
    site_note.reference = "site".into();
    site_note.source = "https://site.example/a".into();
    let mut red = article("red", 4);
    red.color = "red".into();
    let mut trashed = article("trashed", 3);
    trashed.feeds = vec!["news".into()];
    trashed.is_trashed = true;
    let mut other = article("other", 1);
    other.feeds = vec!["outside".into()];
    db.create_batch(vec![
        other,
        trashed,
        article("favorite", 2),
        red,
        site_note,
        note,
        topic,
        site,
        read,
        everywhere,
    ])
    .await
    .unwrap();

    assert_eq!(
        listed(library, &db, "all", EntityFilter::All).await,
        [
            "everywhere",
            "feed",
            "site",
            "topic",
            "note",
            "red",
            "favorite"
        ]
    );
    assert_eq!(
        listed(library, &db, "all", EntityFilter::Unread).await,
        ["everywhere", "site", "topic", "red", "favorite"]
    );
    assert_eq!(
        listed(library, &db, "all", EntityFilter::Saved).await,
        ["everywhere", "note", "red"]
    );
    assert_eq!(counted(library, &db, "all").await, [6, 5, 3]);
    assert_eq!(
        listed(library, &db, "nested", EntityFilter::All).await,
        ["everywhere", "topic", "note", "red"]
    );
    assert_eq!(counted(library, &db, "nested").await, [3, 3, 3]);
    assert!(
        listed(library, &db, "empty", EntityFilter::All)
            .await
            .is_empty()
    );
    assert_eq!(counted(library, &db, "empty").await, [0, 0, 0]);
    assert!(
        listed(library, &db, "gone", EntityFilter::All)
            .await
            .is_empty()
    );

    // A library filter counts the matching items, annotations included, once each.
    let filter = LibraryFilter {
        tag_ids: vec![TAG.into()],
        text: String::new(),
    };
    for (state, expected) in [
        (EntityFilter::All, 2),
        (EntityFilter::Unread, 1),
        (EntityFilter::Saved, 2),
    ] {
        let matches = match_library(library, &db, &filter, state, vec![], AS_OF, None)
            .await
            .unwrap();
        let folder = |id: &str| matches.folders.iter().find(|f| f.id == id).unwrap().count;
        assert_eq!((folder("all"), folder("empty")), (expected, 0), "{state:?}");
    }
}

#[tokio::test]
async fn feed_files_decide_until_the_index_records_the_feeds() {
    let directory = tempfile::tempdir().unwrap();
    let library = directory.path();
    let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>news</id><title>News</title><updated>2026-01-01T00:00:00Z</updated><entry><id>e</id><title>E</title><updated>2026-01-01T00:00:00Z</updated><link rel="alternate" href="https://a.example/1"/></entry></feed>"#;
    let id = crate::atom::entry_ids(&crate::atom::parse_atom(xml).unwrap()).remove(0);
    write(library::feed_path(library, "news"), xml);
    write(
        library::favorites_path(library),
        "favorites:
  - type: group
    id: folder
    title: Folder
    children:
      - { type: feed, id: news }
",
    );
    let db = EmbeddingsDb::open(&LibraryLocation::local(library))
        .await
        .unwrap();
    db.create_batch(vec![article(&id, 1), article("other", 2)])
        .await
        .unwrap();
    db.drop_column("feeds").await;
    let db = EmbeddingsDb::open(&LibraryLocation::local(library))
        .await
        .unwrap();
    assert_eq!(
        listed(library, &db, "folder", EntityFilter::All).await,
        [id]
    );
    assert_eq!(counted(library, &db, "folder").await, [1, 1, 0]);
}

#[tokio::test]
async fn a_history_favorite_adds_visited_articles_while_history_is_on() {
    let directory = tempfile::tempdir().unwrap();
    let library = directory.path();
    let version = LibraryVersion::new(0, 32);
    let lock = library::open(&LibraryLocation::local(library), version)
        .unwrap()
        .unwrap();
    let writer = LibraryWriter::start(LibraryLocation::local(library), lock);
    writer.set_reading_history(version, true).await.unwrap();
    write(
        library::favorites_path(library),
        "favorites:
  - type: group
    id: folder
    title: Folder
    children:
      - { type: history, id: lastSevenDays }
      - { type: history, id: today }
",
    );
    let ids = ["a", "b", "c"]
        .map(|name| crate::util::url_hash12(&format!("https://other.example/{name}")));
    let [visited, trashed, unvisited] = &ids;
    for id in [visited, trashed] {
        write(
            library::entry_path(library, id),
            &format!("---\nsource: https://other.example/{id}\ntitle: Visited\n---\nBody\n"),
        );
        writer
            .record_history_visit(id.clone(), None, None)
            .await
            .unwrap();
    }
    let db = EmbeddingsDb::open(&LibraryLocation::local(library))
        .await
        .unwrap();
    let mut in_trash = article(trashed, 1);
    in_trash.is_trashed = true;
    db.create_batch(vec![article(visited, 1), in_trash, article(unvisited, 1)])
        .await
        .unwrap();
    let as_of = chrono::Utc::now().to_rfc3339();
    let list = async || {
        list_folder_entities(library, &db, "folder", EntityFilter::All, &as_of, None)
            .await
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect::<Vec<_>>()
    };
    let count = async || count_folders(library, &db, &as_of, None).await.unwrap()[0].entry_count;
    assert_eq!(list().await, [visited.clone()]);
    assert_eq!(count().await, 1);
    writer.set_reading_history(version, false).await.unwrap();
    assert!(list().await.is_empty());
    assert_eq!(count().await, 0);
    writer.shutdown().await;
}

/// The check in Rust and the query must select the same items.
#[tokio::test]
async fn criteria_match_the_rows_that_their_query_selects() {
    let directory = tempfile::tempdir().unwrap();
    let library = directory.path();
    let db = EmbeddingsDb::open(&LibraryLocation::local(library))
        .await
        .unwrap();
    let other_tag = "00000000-0000-4000-8000-000000000009";
    let mut rows = Vec::new();
    for index in 0..64u32 {
        let has = |bit: u32| index & (1 << bit) != 0;
        let mut row = article(&format!("item-{index}"), 1);
        row.is_unread = has(0);
        row.color = if has(1) { "red".into() } else { String::new() };
        row.tags.extend(has(2).then(|| TAG.to_owned()));
        row.tags.extend(has(3).then(|| other_tag.to_owned()));
        row.topics.extend(has(4).then(|| "one".to_owned()));
        row.topics.extend(has(5).then(|| "two".to_owned()));
        rows.push(row);
    }
    db.create_batch(rows).await.unwrap();
    for case in 0..32u32 {
        use crate::embeddings::TagMatch;
        let has = |bit: u32| case & (1 << bit) != 0;
        let matching = |any: bool| if any { TagMatch::Any } else { TagMatch::All };
        let criteria = EntityCriteria {
            tag_groups: if has(0) {
                vec![vec![TAG.into()], vec![other_tag.into()]]
            } else {
                vec![]
            },
            tag_match: matching(has(1)),
            topic_ids: if has(2) {
                vec!["one".into(), "two".into()]
            } else {
                vec![]
            },
            topic_match: matching(has(1)),
            is_unread: has(3).then_some(true),
            colors: if has(4) { vec!["red".into()] } else { vec![] },
            ..EntityCriteria::default()
        };
        let sorted = |items: Vec<ListEntity>| {
            let mut ids: Vec<_> = items.into_iter().map(|item| item.id).collect();
            ids.sort();
            ids
        };
        let checked = db
            .list_items(EntityFilter::All, |item| Some(criteria.matches(item)))
            .await
            .unwrap()
            .unwrap();
        let queried = db.list_matching(&criteria).await.unwrap();
        assert_eq!(sorted(checked), sorted(queried), "{criteria:?}");
    }
}
