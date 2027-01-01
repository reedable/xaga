use crate::library::LibraryLocation;
use std::time::{Duration, Instant};

use super::*;
use crate::embeddings::EmbeddingEntry;
use crate::library_writer::{LibraryWriter, Tier as WriteTier};
use crate::types::EntityFilter;

const BURST: usize = 360;
const PROBES: usize = 12;
const EMBEDS: usize = 24;
const LIST_TAG: &str = "46fa4a27-1ddf-448a-a5e6-95691a29c602";
const TIMEOUT: Duration = Duration::from_secs(120);

struct BenchmarkLogger;

impl log::Log for BenchmarkLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("{} {}: {}", record.level(), record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

async fn save_article(writer: &LibraryWriter, i: usize) -> Article {
    let id = format!("burst-{i}");
    let mut article = writer
        .save_article(
            WriteTier::Interactive,
            id.clone(),
            format!("https://example.org/{id}"),
            format!("Synthetic article {i}"),
            None,
            None,
            Some("Synthetic article for the Interactive workload.".into()),
            None,
            "The test uses a temporary library and synthetic articles.".into(),
            Default::default(),
        )
        .await
        .unwrap();
    article.meta = writer
        .set_entry_unread(WriteTier::Interactive, id, true)
        .await
        .unwrap();
    article
}

async fn mark_read(writer: &LibraryWriter, id: &str) -> Message {
    let saved = writer
        .set_entry_unread(WriteTier::Interactive, id.to_owned(), false)
        .await
        .unwrap();
    assert!(!saved.is_unread);
    Message::UpdateState {
        entity: EntityRef::new(id, Kind::Entry),
        state: StatePatch {
            is_unread: Some(saved.is_unread),
            ..Default::default()
        },
    }
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

async fn probe(
    stage: &str,
    id: &str,
    writer: &LibraryWriter,
    service: &EmbeddingService,
    events: &flume::Receiver<Vec<Entry>>,
) {
    let started = Instant::now();
    let job = mark_read(writer, id).await;
    let saved = started.elapsed();
    let pending = service.senders.interactive.len();
    let enqueued_at = burst_timestamp_ms();
    service.enqueue(Tier::Interactive, job);
    let received = tokio::time::timeout(TIMEOUT, async {
        loop {
            let entries = events.recv_async().await.unwrap();
            if let Some(entry) = entries.into_iter().find(|entry| entry.id == id) {
                return entry;
            }
        }
    })
    .await;
    let received_at = burst_timestamp_ms();
    let visible = started.elapsed();
    println!(
        "probe stage={stage} id={id} pending={pending} enqueue_at_ms={enqueued_at:.3} received_at_ms={received_at:.3} save_ms={:.3} visible_ms={:.3} timeout={}",
        milliseconds(saved),
        milliseconds(visible),
        received.is_err()
    );
    assert!(!received.expect("read-state notification timeout").is_unread);
    // Match the database portion of the All Entities counts command.
    let db = service.read_handle();
    let count_started = Instant::now();
    let counts = tokio::time::timeout(TIMEOUT, async {
        db.reload().await?;
        db.all_entities_counts().await
    })
    .await
    .expect("All Entities count timeout")
    .unwrap();
    println!(
        "counts stage={stage} id={id} elapsed_ms={:.3} unread={}",
        milliseconds(count_started.elapsed()),
        counts.unread_count
    );

    let rows = db.list_entries_by_ids(&[id.to_owned()]).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].is_unread);
}

async fn sample_list(
    stage: &str,
    db: &EmbeddingsDb,
    interactive: &flume::Sender<Message>,
    regular: &flume::Sender<Message>,
    stop: &AtomicBool,
    list_count: usize,
) {
    while !stop.load(Ordering::Relaxed) {
        let pending = interactive.len();
        let embedding_pending = regular.len();
        let started = Instant::now();
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            db.reload().await?;
            db.list_tag_entities(&[LIST_TAG.to_owned()], EntityFilter::All)
                .await
        })
        .await;
        let outcome = match result {
            Ok(Ok(rows)) if rows.len() == list_count => "ok",
            Ok(Ok(rows)) => {
                println!(
                    "list_count_changed stage={stage} expected={list_count} actual={}",
                    rows.len()
                );
                "count_changed"
            }
            Ok(Err(error)) => {
                println!("list_error stage={stage} error={error}");
                "error"
            }
            Err(_) => "timeout",
        };
        println!(
            "list stage={stage} pending={pending} embedding_pending={embedding_pending} elapsed_ms={:.3} outcome={outcome}",
            milliseconds(started.elapsed())
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

fn enqueue_embeddings(service: &EmbeddingService, articles: &[Article]) {
    for article in articles {
        service.enqueue(
            Tier::Regular,
            Message::UpdateVector(Payload::Article(article.clone())),
        );
    }
}

async fn observe_embeddings(stage: &str, db: &EmbeddingsDb, expected: usize, started: Instant) {
    tokio::time::timeout(TIMEOUT, async {
        loop {
            match db.get_embedding_status().await {
                Ok(statuses) if statuses.iter().any(|status| status.embedded == expected) => break,
                Ok(_) => {}
                Err(error) => println!("embedding_status_error stage={stage} error={error}"),
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("queued embeddings did not finish");
    println!(
        "embeddings_finished stage={stage} total={expected} elapsed_ms={:.3}",
        milliseconds(started.elapsed())
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "manual benchmark with an installed embedding model and a disposable synthetic library"]
async fn interactive_burst_responsiveness() {
    log::set_logger(&BenchmarkLogger).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    let started = Instant::now();
    let row_count = std::env::var("XAGA_BURST_ROWS")
        .expect("set XAGA_BURST_ROWS to the number of synthetic cache rows")
        .parse::<usize>()
        .unwrap();
    assert!(row_count >= BURST + PROBES + 2 * EMBEDS);
    let dir = tempfile::tempdir().unwrap();
    let writer = LibraryWriter::start(
        LibraryLocation::local(dir.path()),
        crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
    );
    let seed = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
        .await
        .unwrap();
    let mut articles = Vec::new();
    for i in 0..BURST + PROBES + 2 * EMBEDS {
        articles.push(save_article(&writer, i).await);
    }

    let mut list_count = 0;
    for offset in (0..row_count).step_by(25_000) {
        let rows = (offset..(offset + 25_000).min(row_count))
            .map(|i| {
                let mut row = match articles.get(i) {
                    Some(article) => EmbeddingEntry::from_article(article, None, vec![]),
                    None => EmbeddingEntry {
                        id: format!("burst-{i}"),
                        ..EmbeddingEntry::from_article(&articles[0], None, vec![])
                    },
                };
                // Keep list output size comparable across corpus sizes.
                if i < 1_000 {
                    row.tags.push(LIST_TAG.to_owned());
                    list_count += 1;
                }
                row
            })
            .collect();
        seed.create_batch(rows).await.unwrap();
    }
    seed.create_missing_indexes().await.unwrap();
    seed.compact().await.unwrap();
    drop(seed);

    let service = EmbeddingService::start(writer.clone()).await.unwrap();
    let events = service.subscribe_to_unread_changed();
    let db = service.read_handle();
    let interactive = &service.senders.interactive;
    let regular = &service.senders.regular;
    println!(
        "setup rows={row_count} elapsed_ms={:.3}",
        milliseconds(started.elapsed())
    );

    let baseline = async |stage, range: std::ops::Range<usize>| {
        let stop = AtomicBool::new(false);
        tokio::join!(
            sample_list(stage, &db, interactive, regular, &stop, list_count),
            async {
                for i in range {
                    probe(stage, &articles[i].meta.id, &writer, &service, &events).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                stop.store(true, Ordering::Relaxed);
            }
        );
    };

    baseline("idle", BURST + 7..BURST + PROBES).await;

    let embed_start = BURST + PROBES;
    let baseline_started = Instant::now();
    enqueue_embeddings(&service, &articles[embed_start..embed_start + EMBEDS]);
    tokio::join!(
        baseline("indexing", BURST..BURST + 5),
        observe_embeddings("indexing", &db, EMBEDS, baseline_started)
    );

    // Persist the source changes first to model a burst of already-saved
    // commands arriving at the indexing consumer. Individual probes still
    // save through the real writer while the queue is occupied.
    let mut jobs = Vec::new();
    for article in &articles[..BURST] {
        jobs.push(mark_read(&writer, &article.meta.id).await);
    }

    let burst_started = Instant::now();
    for job in jobs {
        service.enqueue(Tier::Interactive, job);
    }
    let pending = interactive.len();
    println!("burst_start pending={pending}");
    assert!(pending >= BURST - 1);
    enqueue_embeddings(&service, &articles[embed_start + EMBEDS..]);

    let stop = AtomicBool::new(false);
    let early = probe(
        "burst_early",
        &articles[BURST + 5].meta.id,
        &writer,
        &service,
        &events,
    );
    let late = async {
        tokio::time::timeout(TIMEOUT, async {
            while interactive.len() > BURST / 3 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("Interactive queue did not reach its final third");
        // A separate flume clone would compete for the same notifications.
        // Observe this probe via the shared list read handle instead.
        let id = &articles[BURST + 6].meta.id;
        let started = Instant::now();
        let job = mark_read(&writer, id).await;
        let saved = started.elapsed();
        let pending = interactive.len();
        assert!(pending > 0);
        service.enqueue(Tier::Interactive, job);
        let visible = tokio::time::timeout(TIMEOUT, async {
            loop {
                match db.list_entries_by_ids(std::slice::from_ref(id)).await {
                    Ok(rows) if rows.len() == 1 && !rows[0].is_unread => break,
                    Ok(_) => {}
                    Err(error) => println!("probe_read_error id={id} error={error}"),
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await;
        println!(
            "probe stage=burst_late id={id} pending={pending} save_ms={:.3} visible_ms={:.3} timeout={}",
            milliseconds(saved),
            milliseconds(started.elapsed()),
            visible.is_err()
        );
        visible.expect("read-state list visibility timeout");
    };
    let observe = async {
        tokio::join!(early, late);
        println!(
            "burst_drained pending={} elapsed_ms={:.3}",
            interactive.len(),
            milliseconds(burst_started.elapsed())
        );
        assert!(interactive.is_empty());
        observe_embeddings("burst", &db, 2 * EMBEDS, burst_started).await;
        stop.store(true, Ordering::Relaxed);
    };
    tokio::join!(
        sample_list("burst", &db, interactive, regular, &stop, list_count),
        observe
    );

    for batch in articles[..BURST].chunks(100) {
        let ids: Vec<_> = batch
            .iter()
            .map(|article| article.meta.id.clone())
            .collect();
        let entries = db.list_entries_by_ids(&ids).await.unwrap();
        assert_eq!(entries.len(), ids.len());
        assert!(entries.iter().all(|entry| !entry.is_unread));
    }
    println!(
        "completed elapsed_ms={:.3}",
        milliseconds(started.elapsed())
    );
    service.shutdown().await;
    writer.shutdown().await;
}
