use super::*;
use crate::library_writer::{LibraryWriter, Tier as WriteTier};

struct Fixture {
    dir: tempfile::TempDir,
    writer: LibraryWriter,
    db: EmbeddingsDb,
    events: Events,
    unread: flume::Receiver<Vec<Entry>>,
    bookmarked: flume::Receiver<Entry>,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let writer = LibraryWriter::start(
        dir.path().into(),
        crate::library::acquire_lock(dir.path()).unwrap(),
    );
    let db = EmbeddingsDb::open_writer(dir.path(), &writer.lock())
        .await
        .unwrap();
    let (unread_tx, unread) = flume::unbounded();
    let (bookmarked_tx, bookmarked) = flume::unbounded();
    Fixture {
        dir,
        writer,
        db,
        events: Events {
            unread: unread_tx,
            bookmarked: bookmarked_tx,
            annotation: flume::unbounded().0,
        },
        unread,
        bookmarked,
    }
}

impl Fixture {
    async fn saved(&self, id: &str, is_unread: bool) -> Article {
        let path = crate::library::entry_path(self.dir.path(), id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            format!(
                "---\nsource: https://example.org/{id}\ntitle: {id}\nis_unread: {is_unread}\n---\n\nBody\n"
            ),
        )
        .unwrap();
        crate::persistence::articles::read_article(self.dir.path(), id)
            .await
            .unwrap()
    }

    async fn indexed(&self, id: &str) -> crate::embeddings::EmbeddingEntry {
        self.db.get_entry(id).await.unwrap().unwrap()
    }
}

fn upsert(article: Article) -> EntryUpsert {
    EntryUpsert {
        article,
        tag_ids: Vec::new(),
        annotation_tag_ids: Default::default(),
    }
}

fn changed_ids(events: &flume::Receiver<Vec<Entry>>) -> Vec<(String, bool)> {
    let mut ids: Vec<_> = events
        .try_iter()
        .flatten()
        .map(|entry| (entry.id, entry.is_unread))
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn state_batch_copies_saved_values_without_replacing_other_columns() {
    let f = fixture().await;
    let mut rows = Vec::new();
    for id in ["a", "b", "c"] {
        let article = f.saved(id, true).await;
        let mut row = crate::embeddings::EmbeddingEntry::from_article(&article, None, vec![]);
        row.vector = Some(vec![0.5; 384]);
        row.topics = vec!["topic".into()];
        rows.push(row);
    }
    f.db.add_batch(rows).await.unwrap();
    for id in ["a", "b", "c"] {
        f.writer
            .set_entry_unread(WriteTier::Interactive, id.into(), false)
            .await
            .unwrap();
    }
    // A later change to `b` is saved before the batch runs. Its own job may
    // already have been applied, so the batch must not restore the older value.
    f.writer
        .set_entry_unread(WriteTier::Interactive, "b".into(), true)
        .await
        .unwrap();
    f.saved("unindexed", false).await;
    let ids = ["a", "missing", "b", "unindexed", "c"].map(String::from);

    sync_saved_states(f.dir.path(), &f.db, &f.events, &ids)
        .await
        .unwrap();

    for (id, is_unread) in [("a", false), ("b", true), ("c", false)] {
        let row = f.indexed(id).await;
        assert_eq!(row.is_unread, is_unread);
        assert!(row.vector.is_some());
        assert_eq!(row.topics, ["topic"]);
    }
    assert!(f.db.get_entry("unindexed").await.unwrap().is_none());
    assert_eq!(f.unread.len(), 1);
    assert_eq!(
        changed_ids(&f.unread),
        [("a".into(), false), ("c".into(), false)]
    );
    assert!(f.bookmarked.is_empty());
    f.writer.shutdown().await;
}

#[tokio::test]
async fn state_batch_copies_colors() {
    let f = fixture().await;
    let mut rows = Vec::new();
    for id in ["a", "b"] {
        let article = f.saved(id, false).await;
        rows.push(crate::embeddings::EmbeddingEntry::from_article(
            &article,
            None,
            vec![],
        ));
    }
    f.db.add_batch(rows).await.unwrap();
    for (id, color) in [("a", "blue"), ("b", "red")] {
        f.writer
            .set_entry_color(WriteTier::Interactive, id.into(), Some(color.into()))
            .await
            .unwrap();
    }

    sync_saved_states(f.dir.path(), &f.db, &f.events, &["a".into(), "b".into()])
        .await
        .unwrap();

    assert_eq!(f.indexed("a").await.color, "blue");
    assert_eq!(f.indexed("b").await.color, "red");
    assert_eq!(f.bookmarked.len(), 2);
    assert!(f.unread.is_empty());
    f.writer.shutdown().await;
}

#[tokio::test]
async fn upsert_batch_keeps_events_embeds_and_the_latest_change() {
    let f = fixture().await;
    let existing = f.saved("existing", false).await;
    f.db.add_batch(vec![crate::embeddings::EmbeddingEntry::from_article(
        &existing,
        None,
        vec![],
    )])
    .await
    .unwrap();
    let new = f.saved("new", true).await;
    let existing = f.saved("existing", true).await;
    let older = f.saved("repeated", true).await;
    let newer = f.saved("repeated", false).await;
    let mut gone = f.saved("gone", true).await;
    gone.meta.id = "missing".into();
    let (control, _control) = flume::unbounded();
    let (interactive, _interactive) = flume::unbounded();
    let (regular, embeds) = flume::unbounded();
    let (maintenance, _maintenance) = flume::unbounded();
    let senders = Senders {
        control,
        interactive,
        regular,
        maintenance,
    };
    let mut failed = false;

    upsert_entries(
        vec![
            upsert(new),
            upsert(older),
            upsert(gone),
            upsert(existing),
            upsert(newer),
        ],
        Tier::Interactive,
        &f.writer,
        &f.db,
        &senders,
        &f.events,
        &Default::default(),
        &Default::default(),
        &Default::default(),
        &mut failed,
    )
    .await;

    assert!(!failed);
    assert!(f.indexed("new").await.is_unread);
    assert!(f.indexed("existing").await.is_unread);
    assert!(!f.indexed("repeated").await.is_unread);
    assert!(f.db.get_entry("missing").await.unwrap().is_none());
    assert_eq!(
        changed_ids(&f.unread),
        [("existing".into(), true), ("new".into(), true)]
    );
    assert!(
        embeds
            .try_iter()
            .all(|job| matches!(job, Job::EmbedEntry { .. }))
    );
    let ids = ["new", "existing", "repeated"].map(String::from);
    assert_eq!(f.db.list_entries_by_ids(&ids).await.unwrap().len(), 3);
    f.writer.shutdown().await;
}
