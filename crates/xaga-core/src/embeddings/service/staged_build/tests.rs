use crate::library::LibraryLocation;
use std::cell::RefCell;
use std::path::Path;
use std::time::Duration;

use super::*;
use crate::library_writer::WriteToken;

const URL: &str = "https://example.org/";

struct Fixture {
    dir: tempfile::TempDir,
    writer: LibraryWriter,
    db: EmbeddingsDb,
    events: Events,
    senders: Senders,
    queued: flume::Receiver<Message>,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let writer = LibraryWriter::start(
        LibraryLocation::local(dir.path()),
        crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
    );
    let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
        .await
        .unwrap();
    let (senders, queued) = Senders::for_maintenance_test();
    Fixture {
        dir,
        writer,
        db,
        events: Events {
            unread: flume::unbounded().0,
            bookmarked: flume::unbounded().0,
            annotation: flume::unbounded().0,
        },
        senders,
        queued,
    }
}

fn write(path: std::path::PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn write_article(dir: &Path, id: &str, title: &str) {
    let text = format!("---\nid: \"{id}\"\nsource: {URL}{id}\ntitle: {title}\n---\n\nBody\n");
    write(crate::library::entry_path(dir, id), &text);
}

fn write_topic(dir: &Path, id: &str, title: &str) {
    let date = "2026-01-01T00:00:00Z";
    let text = format!("---\nid: \"{id}\"\ntitle: {title}\ncreated_at: \"{date}\"\n---\n");
    write(crate::library::topic_path(dir, id), &text);
}

/// Writes a Feed that lists one address, and returns the ID of its article.
fn write_feed(dir: &Path, id: &str, title: &str, link: &str) -> String {
    let date = "2026-01-01T00:00:00Z";
    let xml = format!(
        r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>{id}</id><title>{title}</title><updated>{date}</updated><entry><id>e</id><title>E</title><updated>{date}</updated><link rel="alternate" href="{URL}{link}"/></entry></feed>"#
    );
    write(crate::library::feed_path(dir, id), &xml);
    crate::atom::entry_ids(&crate::atom::parse_atom(&xml).unwrap()).remove(0)
}

impl Fixture {
    fn library(&self) -> &Path {
        self.dir.path()
    }

    fn index(&self) -> Index<'_> {
        Index {
            db: &self.db,
            writer: &self.writer,
            events: &self.events,
        }
    }

    fn stage(&self, fresh: bool, batch: usize) -> RowStage {
        let (db, writer) = (self.db.clone(), self.writer.clone());
        let scan = Scan::start(self.library().into(), db, writer, None, batch);
        RowStage::receive(scan, fresh, None)
    }

    /// Writes the rest of the stage. Returns whether every row was written.
    async fn complete(&self, stage: RowStage) -> bool {
        let mut written = true;
        while let Some(found) = stage.next().await {
            written &= stage.write(found, self.index()).await;
        }
        let mut failed = !written;
        assert!(stage.finish(self.index(), &self.senders, &mut failed).await);
        !failed
    }

    async fn annotate(&self, article: &str, text: &str) -> String {
        let annotation = crate::types::Annotation {
            tag_ids: Default::default(),
            tags: vec![],
            id: uuid::Uuid::new_v4().to_string(),
            title: "highlighted".to_string(),
            reference: "article-1".to_string(),
            text: vec![text.into()],
            occurrence: vec![0],
            color: "yellow".into(),
            comment: Some("a comment".to_string()),
            created_at: "2026-01-01T00:00:00Z".to_string(),
        };
        let id = annotation.id.clone();
        crate::persistence::articles::add_annotation(
            self.library(),
            article,
            annotation,
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        id
    }

    /// Every ID in the index, sorted, including one that has two rows.
    async fn rows(&self) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        for row in self.db.pending_rows(1_000, 0).await.unwrap() {
            ids.push(row.id);
        }
        assert_eq!(ids.len(), self.db.count().await.unwrap());
        ids.sort();
        ids
    }

    async fn title(&self, id: &str) -> String {
        self.db.find_entry_by_id(id).await.unwrap().unwrap().title
    }

    /// Runs the vector stage. `embed` receives each title.
    async fn embed(
        &self,
        embed: impl Fn(&str) -> Result<Vec<f32>, EmbeddingsError>,
    ) -> (Vec<PendingRow>, HashSet<String>) {
        let mut visited = Vec::new();
        let mut topics = HashSet::new();
        let mut stage = VectorStage::new(true);
        // Rows that fail then stay in front of the next page.
        stage.page_size = 3;
        loop {
            let row = match stage.next(&self.db).await.unwrap() {
                Next::Row(row) => row,
                Next::Topics(ids) => {
                    topics.extend(ids);
                    continue;
                }
                Next::Ended => break,
            };
            let done = self
                .index()
                .update_pending_vectors(&row, async |title: String, _| embed(&title))
                .await
                .unwrap_or(false);
            stage.record(row.kind, done);
            visited.push(row);
        }
        (visited, topics)
    }
}

fn vector() -> Vec<f32> {
    let mut vector = vec![0.0; 384];
    vector[0] = 1.0;
    vector
}

#[tokio::test]
async fn records_changed_during_the_scan_end_with_one_row_that_matches_the_file() {
    let f = fixture().await;
    let dir = f.library();
    for id in ["edited", "deleted", "kept", "noted"] {
        write_article(dir, id, "Before");
    }
    let removed = f.annotate("noted", "removed").await;
    for id in ["edited-topic", "deleted-topic"] {
        write_topic(dir, id, "Before");
    }
    write_feed(dir, "edited-feed", "Before", "none");
    write_feed(dir, "deleted-feed", "Before", "none");

    // The whole library fits in one batch, which holds what the scan read.
    let mut stage = f.stage(true, 100);
    let found = stage.next().await.unwrap();
    assert!(matches!(&found, Found::Missing(rows) if rows.len() == 9));

    write_article(dir, "edited", "After");
    write_article(dir, "added", "After");
    write_topic(dir, "edited-topic", "After");
    write_feed(dir, "edited-feed", "After", "none");
    write_article(dir, "noted", "Before");
    let saved = f.annotate("noted", "saved").await;
    std::fs::remove_file(crate::library::entry_path(dir, "deleted")).unwrap();
    std::fs::remove_file(crate::library::topic_path(dir, "deleted-topic")).unwrap();
    std::fs::remove_file(crate::library::feed_path(dir, "deleted-feed")).unwrap();

    let ids = ["edited", "added", "noted"];
    for id in ids {
        let message = Message::UpsertSavedEntry { id: id.into() };
        assert!(stage.admit(Tier::Interactive, message).is_some());
        // What the service does with the message, which here comes before the batch.
        assert!(f.index().correct(Kind::Entry, id).await);
    }
    for (id, kind) in [
        ("edited-topic", Kind::Topic),
        ("edited-feed", Kind::Feed),
        ("deleted", Kind::Entry),
        ("deleted-topic", Kind::Topic),
        ("deleted-feed", Kind::Feed),
    ] {
        let state = StatePatch::default();
        let entity = EntityRef::new(id, kind);
        let message = if id.starts_with("deleted") {
            Message::Delete { entity }
        } else {
            Message::UpdateState { entity, state }
        };
        assert!(stage.admit(Tier::Interactive, message).is_some());
    }
    assert!(stage.write(found, f.index()).await);
    assert!(f.complete(stage).await);

    let mut expected = vec![
        "added".to_owned(),
        "edited".into(),
        "edited-feed".into(),
        "edited-topic".into(),
        "kept".into(),
        "noted".into(),
        saved.clone(),
    ];
    expected.sort();
    assert_eq!(f.rows().await, expected);
    assert!(f.db.find_entry_by_id(&removed).await.unwrap().is_none());
    for id in ["added", "edited", "edited-feed", "edited-topic"] {
        assert_eq!(f.title(id).await, "After");
    }
    let row = f.db.find_entry_by_id("noted").await.unwrap().unwrap();
    assert_eq!(row.entities, [saved]);
    f.writer.shutdown().await;
}

#[tokio::test]
async fn rows_have_their_feeds_and_keep_a_feed_change_saved_during_the_scan() {
    let f = fixture().await;
    let dir = f.library();
    let left = write_feed(dir, "changed", "Changed", "left");
    assert_eq!(write_feed(dir, "same", "Same", "left"), left);
    let joined = write_feed(dir, "other", "Other", "joined");
    write_article(dir, &left, "Left");
    write_article(dir, &joined, "Joined");

    for fresh in [true, false] {
        if !fresh {
            // As after a failed batch: the index has some rows, without their Feeds.
            f.db.delete_by_ids(std::slice::from_ref(&joined))
                .await
                .unwrap();
            f.db.update_feed_members("same", &[]).await.unwrap();
        }
        let mut stage = f.stage(fresh, 1);
        let first = stage.next().await.unwrap();
        let members = vec![joined.clone()];
        let id = "changed".to_owned();
        f.db.update_feed_members(&id, &members).await.unwrap();
        let message = Message::UpdateFeedMembers { id, members };
        assert!(stage.admit(Tier::Interactive, message).is_some());
        assert!(stage.write(first, f.index()).await);
        assert!(f.complete(stage).await);
        let feeds = async |id: &str| f.db.find_entry_by_id(id).await.unwrap().unwrap().feeds;
        assert_eq!(feeds(&left).await, ["same"]);
        assert_eq!(feeds(&joined).await, ["changed", "other"]);
    }
    f.writer.shutdown().await;
}

#[tokio::test]
async fn a_build_that_quit_during_the_rows_adds_only_the_missing_ones() {
    let f = fixture().await;
    let dir = f.library();
    for index in 0..9 {
        write_article(dir, &format!("article{index}"), "Title");
    }
    let stage = f.stage(true, 2);
    let found = stage.next().await.unwrap();
    assert!(stage.write(found, f.index()).await);
    // The scan waits here, because nothing receives its next batches.
    tokio::time::sleep(Duration::from_millis(200)).await;
    tokio::time::timeout(Duration::from_secs(20), stage.stop())
        .await
        .unwrap();
    assert_eq!(f.db.count().await.unwrap(), 2);

    let mut done = f.db.pending_rows(1, 0).await.unwrap();
    let done = done.remove(0).id;
    let mut row = f.db.find_entry_by_id(&done).await.unwrap().unwrap();
    row.vector = Some(vector());
    f.db.upsert(row).await.unwrap();
    f.db.upsert(EmbeddingEntry {
        id: "gone".into(),
        ..f.db.find_entry_by_id(&done).await.unwrap().unwrap()
    })
    .await
    .unwrap();

    assert!(f.complete(f.stage(false, 2)).await);
    let messages: Vec<_> = f.queued.drain().collect();
    let [
        Message::DeleteBatch { ids },
        Message::StartVectors { complete: true },
    ] = messages.as_slice()
    else {
        panic!("a resumed build queues no message for each article");
    };
    assert_eq!(ids, &["gone"]);
    f.db.delete_by_ids(ids).await.unwrap();
    assert_eq!(f.db.count().await.unwrap(), 9);

    // The finished vector is not computed again.
    let (visited, _) = f.embed(|_| Ok(vector())).await;
    assert_eq!(visited.len(), 8);
    assert!(visited.iter().all(|row| row.id != done));
    assert_eq!(f.db.count_pending_vectors().await.unwrap(), 0);
    f.writer.shutdown().await;
}

#[tokio::test]
async fn a_resumed_build_corrects_rows_that_differ_from_their_files() {
    let f = fixture().await;
    let dir = f.library();
    write_article(dir, "article", "Before");
    write_topic(dir, "topic", "Before");
    write_feed(dir, "feed", "Before", "none");
    let note = f.annotate("article", "note").await;
    assert!(f.complete(f.stage(true, 100)).await);
    write_topic(dir, "topic", "After");
    write_feed(dir, "feed", "After", "none");
    let path = crate::library::entry_path(dir, "article");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("Before", "After")).unwrap();

    assert!(f.complete(f.stage(false, 100)).await);
    assert_eq!(f.db.count().await.unwrap(), 4);
    for id in ["article", "topic", "feed"] {
        assert_eq!(f.title(id).await, "After");
    }
    assert!(f.db.find_entry_by_id(&note).await.unwrap().is_some());
    f.writer.shutdown().await;
}

#[tokio::test]
async fn a_failed_batch_or_an_unreadable_file_is_reported() {
    let f = fixture().await;
    let dir = f.library();
    write_topic(dir, "gone", "Title");
    assert!(f.complete(f.stage(true, 100)).await);
    std::fs::remove_file(crate::library::topic_path(dir, "gone")).unwrap();
    write_article(dir, "article", "Title");
    write(
        crate::library::entry_path(dir, "broken"),
        "---\nid: other\n---\n",
    );
    f.queued.drain();

    let mut stage = f.stage(false, 100);
    let (response, _reconciled) = oneshot::channel();
    stage.reconciled = Some(response);
    let found = stage.next().await.unwrap();
    f.db.drop_column("summary").await;
    assert!(!stage.write(found, f.index()).await);
    assert!(stage.finish(f.index(), &f.senders, &mut true).await);
    let messages: Vec<_> = f.queued.drain().collect();
    assert!(matches!(
        messages.as_slice(),
        [
            Message::DeleteBatch { ids },
            Message::ConfirmRecovery { complete: false, .. },
            Message::StartVectors { complete: false },
        ] if ids.is_empty()
    ));
    f.writer.shutdown().await;
}

#[tokio::test]
async fn tag_changes_wait_for_a_complete_index() {
    let f = fixture().await;
    let tag = f.writer.create_tag("Old".into()).await.unwrap().tag.id;
    let path = crate::library::entry_path(f.library(), "article");
    write(
        path,
        &format!("---\nid: article\nsource: {URL}a\ntitle: A\ntags: [Old]\n---\n\nBody\n"),
    );
    let mut stage = f.stage(true, 100);
    let found = stage.next().await.unwrap();
    f.writer.delete_tag(tag.clone()).await.unwrap();
    let (response, _preview) = oneshot::channel();
    for message in [
        Message::DeleteTag { id: tag.clone() },
        Message::PreviewTagMerge {
            source: "a".into(),
            destination: "b".into(),
            response,
        },
    ] {
        assert!(stage.admit(Tier::Maintenance, message).is_none());
    }
    assert!(stage.write(found, f.index()).await);
    assert!(f.complete(stage).await);
    let messages: Vec<_> = f.queued.drain().collect();
    assert!(matches!(
        messages.as_slice(),
        [
            Message::PreviewTagMerge { .. },
            Message::ContinueTagConversion { id },
            Message::DeleteBatch { .. },
            Message::StartVectors { .. },
        ] if *id == tag
    ));
    while crate::tags::conversion::step(&f.writer, &f.db, &tag)
        .await
        .unwrap()
    {}
    let names = crate::persistence::entries::read_entry_tags(f.library(), "article")
        .await
        .unwrap();
    assert!(names.is_empty());
    f.writer.shutdown().await;
}

#[tokio::test]
async fn vectors_use_the_file_as_it_is_and_pass_over_rows_that_fail() {
    let f = fixture().await;
    let dir = f.library();
    for index in 0..6 {
        write_article(dir, &format!("a{index}"), &format!("Title {index}"));
    }
    for id in ["changed", "missing", "unreadable", "failing"] {
        write_article(dir, id, id);
    }
    let removed = f.annotate("changed", "removed").await;
    let kept = f.annotate("a0", "kept").await;
    write_feed(dir, "feed", "Feed", "none");
    for id in ["topic1", "topic2", "topic3", "topic4"] {
        write_topic(dir, id, "Topic");
    }
    assert!(f.complete(f.stage(true, 100)).await);
    write_article(dir, "changed", "After");
    std::fs::remove_file(crate::library::entry_path(dir, "missing")).unwrap();
    write(
        crate::library::entry_path(dir, "unreadable"),
        "---\nid: other\n---\n",
    );

    let titles = RefCell::new(Vec::new());
    let (visited, topics) = f
        .embed(|title| {
            titles.borrow_mut().push(title.to_owned());
            if title == "failing" {
                return Err(EmbeddingsError::Model("injected".into()));
            }
            Ok(vector())
        })
        .await;

    let mut waiting: Vec<_> = f.db.pending_rows(10, 0).await.unwrap();
    waiting.retain(|row| row.kind != Kind::Topic);
    waiting.sort_by(|a, b| a.id.cmp(&b.id));
    let waiting: Vec<_> = waiting.into_iter().map(|row| row.id).collect();
    assert_eq!(waiting, ["failing", "missing", "unreadable"]);
    // They are left to the Interactive tier.
    assert_eq!(topics.len(), 4);
    assert!(f.db.find_entry_by_id(&removed).await.unwrap().is_none());
    assert_eq!(f.title("changed").await, "After");
    for id in ["changed", "feed", kept.as_str()] {
        assert!(
            f.db.find_entry_by_id(id)
                .await
                .unwrap()
                .unwrap()
                .vector
                .is_some()
        );
    }
    let titles = titles.into_inner();
    assert!(!titles.iter().any(|title| title == "changed"));
    // One more pass visits the rows that failed, and then the stage ends.
    assert_eq!(titles.iter().filter(|title| *title == "failing").count(), 2);
    assert!(visited.len() <= 6 + 4 + 3 + 3);
    f.writer.shutdown().await;
}
