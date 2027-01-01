//! Rebuilding the index with the installed model, and how long each stage takes.

use crate::library::LibraryLocation;
use std::path::Path;
use std::time::Instant;

use super::*;
use crate::library_writer::{LibraryWriter, Tier as WriteTier};

fn write(path: std::path::PathBuf, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn writer(library: &Path) -> LibraryWriter {
    LibraryWriter::start(
        LibraryLocation::local(library),
        crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
    )
}

async fn end(mut progress: tokio::sync::watch::Receiver<RebuildProgress>) -> RebuildProgress {
    *progress
        .wait_for(|progress| {
            matches!(
                progress,
                RebuildProgress::Finished | RebuildProgress::Incomplete
            )
        })
        .await
        .unwrap()
}

/// One library with each kind of record, including ones with little or no text.
async fn library(writer: &LibraryWriter) -> String {
    let dir = writer.library_dir();
    let url = "https://a.example/1";
    let xml = format!(
        r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>news</id><title>News</title><updated>2026-01-01T00:00:00Z</updated><entry><id>e</id><title>E</title><updated>2026-01-01T00:00:00Z</updated><link rel="alternate" href="{url}"/></entry></feed>"#
    );
    let listed = crate::atom::entry_ids(&crate::atom::parse_atom(&xml).unwrap()).remove(0);
    write(crate::library::feed_path(dir, "news"), xml);
    write(
        crate::library::entry_path(dir, &listed),
        format!("---\nsource: {url}\ntitle: Tomatoes\ntags: [Garden]\n---\nGrowing tomatoes"),
    );
    write(
        crate::library::entry_path(dir, "abcdef123456"),
        "---\nsource: https://a.example/2\ntitle: Untagged\n---\n",
    );
    write(
        crate::library::entry_path(&crate::library::trash_dir(dir), "abcdef123457"),
        "---\nsource: https://a.example/3\ntitle: Trashed\n---\nBody",
    );
    crate::persistence::pdfs::save(
        dir,
        "https://a.example/paper",
        Some(b"%PDF-fixture".to_vec()),
        crate::library_writer::WriteToken::for_test(),
    )
    .await
    .unwrap();
    writer
        .create_topic(WriteTier::Interactive, "Empty".into(), String::new(), None)
        .await
        .unwrap();
    listed
}

#[tokio::test]
#[ignore = "requires the installed embedding model"]
async fn a_rebuild_restores_the_index_with_changes_saved_meanwhile() {
    let dir = tempfile::tempdir().unwrap();
    let writer = writer(dir.path());
    let listed = library(&writer).await;
    let model = load_default_embedder().await.unwrap();
    let service = EmbeddingService::start_with_model(writer.clone(), model.clone())
        .await
        .unwrap();
    let progress = service.rebuild(dir.path().into(), 6);
    writer
        .set_entry_color(WriteTier::Interactive, listed.clone(), Some("blue".into()))
        .await
        .unwrap();
    service.enqueue(
        Tier::Interactive,
        Message::UpdateState {
            entity: EntityRef::new(&listed, Kind::Entry),
            state: StatePatch {
                color: Some(Some("blue".into())),
                ..Default::default()
            },
        },
    );
    assert_eq!(end(progress).await, RebuildProgress::Finished);

    let db = service.read_handle();
    let row = db.find_entry_by_id(&listed).await.unwrap().unwrap();
    assert_eq!(row.feeds, ["news"]);
    assert_eq!(row.tags.len(), 1);
    assert_eq!(row.color, "blue");
    assert!(row.vector.is_some());
    assert_eq!(db.count_pending_vectors().await.unwrap(), 0);

    // Quitting before the vectors are written: the next recovery completes the index.
    service.shutdown().await;
    EmbeddingsDb::delete_index_directory(&LibraryLocation::local(dir.path()), &writer.lock())
        .unwrap();
    let service = EmbeddingService::start_with_model(writer.clone(), model.clone())
        .await
        .unwrap();
    let mut progress = service.rebuild(dir.path().into(), 6);
    progress
        .wait_for(|progress| matches!(progress, RebuildProgress::Vectors { .. }))
        .await
        .unwrap();
    service.shutdown().await;
    assert!(progress.changed().await.is_err() || progress.changed().await.is_err());
    let service = EmbeddingService::start_with_model(writer.clone(), model.clone())
        .await
        .unwrap();
    // Then quitting again after rows were lost, as between two batches of them.
    let db = service.read_handle();
    for stage in [BuildStage::Vectors, BuildStage::Rows] {
        if stage == BuildStage::Rows {
            db.delete_by_ids(std::slice::from_ref(&listed))
                .await
                .unwrap();
            stage.save(writer.location());
        }
        let build = service
            .unfinished_build(&LibraryLocation::local(dir.path()))
            .await
            .unwrap();
        assert_eq!(build.stage(), stage);
        let recovery = service.enqueue_recovery(dir.path().into(), Some(build));
        let progress = recovery.progress.unwrap();
        assert_eq!(end(progress).await, RebuildProgress::Finished);
        assert_eq!(db.count_pending_vectors().await.unwrap(), 0);
        assert!(
            service
                .unfinished_build(&LibraryLocation::local(dir.path()))
                .await
                .is_none()
        );
    }
    assert_eq!(
        db.find_entry_by_id(&listed).await.unwrap().unwrap().feeds,
        ["news"]
    );
    service.shutdown().await;
    writer.shutdown().await;
}

#[tokio::test]
#[ignore = "requires the installed embedding model"]
async fn quitting_during_the_rows_resumes_the_build() {
    const ARTICLES: usize = 3 * crate::recovery::staged::ROW_BATCH;
    let dir = tempfile::tempdir().unwrap();
    for index in 0..ARTICLES {
        let id = format!("{index:012x}");
        write(
            crate::library::entry_path(dir.path(), &id),
            format!("---\nid: \"{id}\"\nsource: https://example.org/{index}\ntitle: A\n---\n\nB\n"),
        );
    }
    let writer = writer(dir.path());
    let model = load_default_embedder().await.unwrap();
    let start = async || {
        EmbeddingService::start_with_model(writer.clone(), model.clone())
            .await
            .unwrap()
    };
    let service = start().await;
    let db = service.read_handle();
    let _progress = service.rebuild(dir.path().into(), ARTICLES);
    while db.count().await.unwrap() == 0 {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    service.shutdown().await;
    let written = db.count().await.unwrap();
    assert!(
        written < ARTICLES,
        "the build ended before the service quit"
    );

    let service = start().await;
    let db = service.read_handle();
    let build = service
        .unfinished_build(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    assert_eq!(build.stage(), BuildStage::Rows);
    let recovery = service.enqueue_recovery(dir.path().into(), Some(build));
    assert!(recovery.reconciled().await);
    assert_eq!(db.count().await.unwrap(), ARTICLES);
    // Counts IDs, so a row that was added twice would make this smaller.
    assert_eq!(db.feed_memberships().await.unwrap().len(), ARTICLES);
    service.shutdown().await;
    assert_eq!(
        BuildStage::read(&LibraryLocation::local(dir.path())),
        Some(BuildStage::Vectors)
    );
    writer.shutdown().await;
}

/// Prints the time of each stage. `XAGA_REBUILD_ARTICLES` sets the size of the library,
/// and `XAGA_REBUILD_ROWS_ONLY` ends the measurement before the vectors. Also prints the
/// longest wait for the reply to an Interactive message in each stage, from messages sent
/// one after the other.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "design-scale measurement; needs an installed embedding model"]
async fn index_rebuild_at_design_scale() {
    let articles: usize =
        std::env::var("XAGA_REBUILD_ARTICLES").map_or(1_000, |value| value.parse().unwrap());
    let rows_only = std::env::var_os("XAGA_REBUILD_ROWS_ONLY").is_some();
    let dir = tempfile::tempdir().unwrap();
    // About 270 words, as in the model measurements in design_scale.md.
    let sentence = "The gardener planted early tomatoes beside the old stone wall. ";
    for index in 0..articles {
        let id = format!("{index:012x}");
        // Without a saved ID, recovery would first write one to every file.
        write(
            crate::library::entry_path(dir.path(), &id),
            format!(
                "---\nid: \"{id}\"\nsource: https://example.org/{index}\ntitle: Article {index}\n---\n\nPart {index}. {}\n",
                sentence.repeat(27)
            ),
        );
    }
    let writer = writer(dir.path());
    let service = EmbeddingService::start(writer.clone()).await.unwrap();
    let started = Instant::now();
    let mut progress = service.rebuild(dir.path().into(), articles);
    let sender = service.senders.clone();
    let stage = progress.clone();
    // Ends when the service stops, which drops the reply.
    let waits = tokio::spawn(async move {
        let mut longest = [std::time::Duration::ZERO; 2];
        let mut sent = [0_usize; 2];
        loop {
            let (response, reply) = tokio::sync::oneshot::channel();
            let index = usize::from(!matches!(*stage.borrow(), RebuildProgress::Rows { .. }));
            let asked = Instant::now();
            sender.enqueue(
                Tier::Interactive,
                Message::ReconcileBookmark {
                    id: format!("{:012x}", 0),
                    color: None,
                    response,
                },
            );
            if reply.await.is_err() {
                return (longest, sent);
            }
            longest[index] = longest[index].max(asked.elapsed());
            sent[index] += 1;
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    });
    let mut read = None;
    let rows = loop {
        match *progress.borrow_and_update() {
            RebuildProgress::Rows { done, total } if done == total => {
                read.get_or_insert_with(|| started.elapsed());
            }
            RebuildProgress::Rows { .. } => {}
            RebuildProgress::Incomplete => panic!("rebuild failed"),
            _ => break started.elapsed(),
        }
        progress.changed().await.unwrap();
    };
    println!(
        "articles={articles} files_read_s={:.2} rows_s={:.2} row_ms={:.3}",
        read.unwrap_or(rows).as_secs_f64(),
        rows.as_secs_f64(),
        rows.as_secs_f64() * 1000.0 / articles as f64,
    );
    if !rows_only {
        assert_eq!(end(progress).await, RebuildProgress::Finished);
        let vectors = started.elapsed() - rows;
        println!(
            "articles={articles} vectors_s={:.1} vector_ms={:.1}",
            vectors.as_secs_f64(),
            vectors.as_secs_f64() * 1000.0 / articles as f64,
        );
    }
    service.shutdown().await;
    let (longest, sent) = waits.await.unwrap();
    println!(
        "articles={articles} interactive_messages={sent:?} longest_wait_ms_rows={:.0} longest_wait_ms_vectors={:.0}",
        longest[0].as_secs_f64() * 1000.0,
        longest[1].as_secs_f64() * 1000.0,
    );
    writer.shutdown().await;
}
