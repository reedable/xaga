//! Adding a large feed at the design target: one `UpsertEntry` job per new article
//! against `UpsertEntryBatch` jobs, with single status changes made during each.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::mark_all_read_scaling::{PROBES, Seen, report, save, single_change, wait_for};
use super::*;
use crate::embeddings::EmbeddingEntry;
use crate::library_writer::LibraryWriter;

fn upsert(article: Article) -> EntryUpsert {
    EntryUpsert {
        article,
        tag_ids: Vec::new(),
        annotation_tag_ids: Default::default(),
    }
}

/// The pre-batching path: one Interactive job for every new article.
fn per_article(service: &EmbeddingService, articles: &[Article]) {
    for article in articles {
        let EntryUpsert {
            article,
            tag_ids,
            annotation_tag_ids,
        } = upsert(article.clone());
        service.enqueue(
            Tier::Interactive,
            Job::UpsertEntry {
                article,
                tag_ids,
                annotation_tag_ids,
            },
        );
    }
}

/// The batch jobs `AppState::enqueue_entries` queues.
fn batched(service: &EmbeddingService, articles: &[Article]) {
    for chunk in articles.chunks(INDEX_BATCH_SIZE) {
        service.enqueue(
            Tier::Interactive,
            Job::UpsertEntryBatch {
                upserts: chunk.iter().cloned().map(upsert).collect(),
            },
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "design-scale measurement; needs an installed embedding model"]
async fn add_feed_at_design_scale() {
    let setting = |name: &str, default: usize| {
        std::env::var(name).map_or(default, |value| value.parse().unwrap())
    };
    let row_count = setting("XAGA_ADD_ROWS", 2_000_000);
    let added = setting("XAGA_ADD_ENTRIES", 2_000);
    let dir = tempfile::tempdir().unwrap();
    let writer = LibraryWriter::start(
        dir.path().into(),
        crate::library::acquire_lock(dir.path()).unwrap(),
    );
    let started = Instant::now();
    let mut probes = Vec::with_capacity(PROBES);
    for i in 0..PROBES {
        probes.push(save(dir.path(), &format!("probe-{i}")).await);
    }
    // Each path adds its own articles, saved but not yet indexed, as a feed's are.
    let mut new_articles: Vec<Vec<Article>> = Vec::new();
    for path in 0..2 {
        let mut articles = Vec::with_capacity(added);
        for i in 0..added {
            articles.push(save(dir.path(), &format!("new-{path}-{i}")).await);
        }
        new_articles.push(articles);
    }
    let seed = EmbeddingsDb::open_writer(dir.path(), &writer.lock())
        .await
        .unwrap();
    for offset in (0..row_count).step_by(25_000) {
        let rows = (offset..(offset + 25_000).min(row_count))
            .map(|i| match probes.get(i) {
                Some(article) => EmbeddingEntry::from_article(article, None, vec![]),
                None => EmbeddingEntry {
                    id: format!("row-{i}"),
                    ..EmbeddingEntry::from_article(&probes[0], None, vec![])
                },
            })
            .collect();
        seed.add_batch(rows).await.unwrap();
    }
    seed.ensure_indexes().await.unwrap();
    seed.compact().await.unwrap();
    drop(seed);
    println!(
        "setup rows={row_count} added={added} elapsed_s={:.1}",
        started.elapsed().as_secs_f64()
    );

    let service = Arc::new(
        EmbeddingService::start(dir.path().into(), writer.clone())
            .await
            .unwrap(),
    );
    let seen: Seen = Default::default();
    let events = service.subscribe_to_unread_changed();
    let observed = seen.clone();
    tokio::spawn(async move {
        while let Ok(entries) = events.recv_async().await {
            let received = Instant::now();
            observed
                .lock()
                .unwrap()
                .extend(entries.into_iter().map(|entry| (entry.id, received)));
        }
    });
    let background = service.subscribe_to_background_drained();

    let mut probe = 0;
    let mut idle = Vec::new();
    for _ in 0..20 {
        let id = format!("probe-{probe}");
        probe += 1;
        idle.push(single_change(&service, &writer, &seen, &id).await);
    }
    report("idle", idle);

    for (path, label) in ["per-article", "batch"].into_iter().enumerate() {
        let articles = new_articles[path].clone();
        let ids: Vec<String> = articles.iter().map(|a| a.meta.id.clone()).collect();
        background.drain().for_each(drop);
        let started = Instant::now();
        if path == 0 {
            per_article(&service, &articles);
        } else {
            batched(&service, &articles);
        }
        let indexed = Mutex::new(None);
        let finished = async {
            let mut first: Option<Instant> = None;
            let mut last = started;
            for id in &ids {
                let at = wait_for(&seen, id).await;
                first = Some(first.map_or(at, |first| first.min(at)));
                last = last.max(at);
            }
            *indexed.lock().unwrap() = Some((first.unwrap() - started, last - started));
        };
        tokio::pin!(finished);
        let mut delays = Vec::new();
        loop {
            let id = format!("probe-{probe}");
            probe += 1;
            let change = async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                single_change(&service, &writer, &seen, &id).await
            };
            tokio::pin!(change);
            tokio::select! {
                () = &mut finished => {
                    delays.push(change.await);
                    break;
                }
                delay = &mut change => delays.push(delay),
            }
        }
        let (first, total) = indexed.lock().unwrap().unwrap();
        println!(
            "{label} total_s={:.2} first_update_s={:.2}",
            total.as_secs_f64(),
            first.as_secs_f64(),
        );
        report(label, delays);
        // The articles' embeddings run at Regular priority; let them finish
        // before the next measurement.
        tokio::time::timeout(Duration::from_secs(900), background.recv_async())
            .await
            .expect("embeddings did not finish")
            .unwrap();
    }
    Arc::into_inner(service).unwrap().shutdown().await;
    writer.shutdown().await;
}
