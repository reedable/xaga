//! Runs each stage without a model, for the measurements in `recovery/memory_scaling.rs`.

use std::time::{Duration, Instant};

use super::*;

fn events() -> Events {
    Events {
        unread: flume::unbounded().0,
        bookmarked: flume::unbounded().0,
        annotation: flume::unbounded().0,
    }
}

/// Fills an empty index as the service loop does. Returns the longest time to write one batch.
pub(crate) async fn rows(
    library_dir: PathBuf,
    db: &EmbeddingsDb,
    writer: &LibraryWriter,
) -> Duration {
    let events = events();
    let index = Index {
        db,
        writer,
        events: &events,
    };
    let (senders, _queued) = Senders::for_maintenance_test();
    let stage = RowStage::start(library_dir, index, true, None, None);
    let mut longest = Duration::ZERO;
    while let Some(found) = stage.next().await {
        let started = Instant::now();
        assert!(stage.write(found, index).await);
        longest = longest.max(started.elapsed());
    }
    assert!(stage.finish(index, &senders, &mut false).await);
    longest
}

/// Writes `count` vectors that take no time to compute, and compacts as often as the service loop.
pub(crate) async fn vectors(db: &EmbeddingsDb, writer: &LibraryWriter, count: usize) {
    let events = events();
    let index = Index {
        db,
        writer,
        events: &events,
    };
    let mut stage = VectorStage::new(true);
    let mut compaction = CompactionInterval::new(100);
    let mut pages = Vec::new();
    let (mut reads, mut writes, mut compacting) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    let mut done = 0;
    while done < count {
        let is_page = stage.page.is_empty();
        let started = Instant::now();
        let next = stage.next(db).await.unwrap();
        if is_page {
            pages.push(started.elapsed());
        }
        let row = match next {
            Next::Row(row) => row,
            Next::Topics(_) => continue,
            Next::Ended => break,
        };
        let started = Instant::now();
        index.read_source(&row).await.unwrap();
        reads += started.elapsed();
        let started = Instant::now();
        let vector = async |_, _| Ok(vec![0.5; 384]);
        assert!(index.update_pending_vectors(&row, vector).await.unwrap());
        writes += started.elapsed();
        stage.record(row.kind, true);
        done += 1;
        let started = Instant::now();
        compaction.record_job(db, "vector").await;
        compacting += started.elapsed();
    }
    let each = |total: Duration| total.as_secs_f64() * 1000.0 / done as f64;
    println!(
        "vectors={done} first_page_ms={:.1} longest_page_ms={:.1} file_read_ms={:.3} read_and_write_ms={:.2} compaction_ms={:.2}",
        pages[0].as_secs_f64() * 1000.0,
        pages.iter().max().unwrap().as_secs_f64() * 1000.0,
        each(reads),
        each(writes),
        each(compacting),
    );
}
