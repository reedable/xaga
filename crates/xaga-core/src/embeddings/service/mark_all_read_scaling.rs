//! Mark All Read at the design target: one `UpdateState` job per Entry against
//! `UpdateStateBatch` jobs, with single status changes made during each.

use crate::library::LibraryLocation;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;
use crate::embeddings::EmbeddingEntry;
use crate::library_writer::{LibraryWriter, Tier as WriteTier};

pub(super) const PROBES: usize = 2_000;
/// Matches the writes the command keeps in flight.
const WRITES: usize = 8;

pub(super) type Seen = Arc<Mutex<HashMap<String, Instant>>>;

pub(super) async fn save(dir: &std::path::Path, id: &str) -> Article {
    let path = crate::library::entry_path(dir, id);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text = format!(
        "---\nsource: https://example.org/{id}\ntitle: {id}\nis_unread: true\n---\n\nSynthetic article.\n"
    );
    std::fs::write(&path, text).unwrap();
    crate::persistence::articles::read_article(dir, id)
        .await
        .unwrap()
}

fn sync_state(id: &str, is_unread: bool) -> Message {
    Message::UpdateState {
        entity: EntityRef::new(id, Kind::Entry),
        state: StatePatch {
            is_unread: Some(is_unread),
            ..Default::default()
        },
    }
}

async fn mark(writer: &LibraryWriter, id: &str, is_unread: bool) {
    writer
        .set_entry_unread(WriteTier::Interactive, id.to_owned(), is_unread)
        .await
        .unwrap();
}

pub(super) async fn wait_for(seen: &Seen, id: &str) -> Instant {
    loop {
        if let Some(at) = seen.lock().unwrap().get(id) {
            return *at;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// The pre-batching path: the UI invoked one command per Entry at once.
async fn per_entry(service: &Arc<EmbeddingService>, writer: &LibraryWriter, ids: &[String]) {
    let mut commands = tokio::task::JoinSet::new();
    for id in ids {
        let (writer, service, id) = (writer.clone(), service.clone(), id.clone());
        commands.spawn(async move {
            mark(&writer, &id, false).await;
            service.enqueue(Tier::Interactive, sync_state(&id, false));
        });
    }
    commands.join_all().await;
}

/// The `mark_entries_read` command's save and index steps.
async fn batched(
    service: &Arc<EmbeddingService>,
    writer: &LibraryWriter,
    ids: &[String],
    size: usize,
) {
    let (batches, saved) = flume::unbounded::<Vec<String>>();
    let write = async move {
        let mut remaining = ids.iter().cloned();
        let mut writes = tokio::task::JoinSet::new();
        let mut batch = Vec::new();
        loop {
            while writes.len() < WRITES {
                let Some(id) = remaining.next() else { break };
                let writer = writer.clone();
                writes.spawn(async move {
                    mark(&writer, &id, false).await;
                    id
                });
            }
            let Some(id) = writes.join_next().await else {
                break;
            };
            batch.push(id.unwrap());
            if batch.len() == size {
                batches.send(std::mem::take(&mut batch)).unwrap();
            }
        }
        if !batch.is_empty() {
            batches.send(batch).unwrap();
        }
    };
    let index = async {
        while let Ok(ids) = saved.recv_async().await {
            let (response, done) = tokio::sync::oneshot::channel();
            service.enqueue(
                Tier::Interactive,
                Message::UpdateStateBatch {
                    ids,
                    response: Some(response),
                },
            );
            done.await.unwrap();
        }
    };
    tokio::join!(write, index);
}

/// Time to save one read status, and then until the index announces it.
pub(super) async fn single_change(
    service: &EmbeddingService,
    writer: &LibraryWriter,
    seen: &Seen,
    id: &str,
) -> (Duration, Duration) {
    let asked = Instant::now();
    mark(writer, id, false).await;
    let saved = Instant::now();
    service.enqueue(Tier::Interactive, sync_state(id, false));
    (saved - asked, wait_for(seen, id).await - asked)
}

pub(super) fn report(label: &str, samples: Vec<(Duration, Duration)>) {
    let summary = |mut values: Vec<Duration>| {
        values.sort();
        (
            values[values.len() / 2].as_secs_f64() * 1000.0,
            values[values.len() - 1].as_secs_f64() * 1000.0,
        )
    };
    let (save, save_max) = summary(samples.iter().map(|sample| sample.0).collect());
    let (total, total_max) = summary(samples.iter().map(|sample| sample.1).collect());
    println!(
        "{label} single_change samples={} save_median_ms={save:.0} save_max_ms={save_max:.0} visible_median_ms={total:.0} visible_max_ms={total_max:.0}",
        samples.len()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "design-scale measurement; needs an installed embedding model"]
async fn mark_all_read_at_design_scale() {
    let setting = |name: &str, default: usize| {
        std::env::var(name).map_or(default, |value| value.parse().unwrap())
    };
    let row_count = setting("XAGA_MARK_ROWS", 2_000_000);
    let marked = setting("XAGA_MARK_ENTRIES", 2_000);
    let dir = tempfile::tempdir().unwrap();
    let writer = LibraryWriter::start(
        LibraryLocation::local(dir.path()),
        crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
    );
    let started = Instant::now();
    let mut articles = Vec::with_capacity(marked + PROBES);
    for i in 0..marked + PROBES {
        articles.push(save(dir.path(), &format!("mark-{i}")).await);
    }
    let seed = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
        .await
        .unwrap();
    for offset in (0..row_count).step_by(25_000) {
        let rows = (offset..(offset + 25_000).min(row_count))
            .map(|i| match articles.get(i) {
                Some(article) => EmbeddingEntry::from_article(article, None, vec![]),
                None => EmbeddingEntry {
                    id: format!("mark-{i}"),
                    ..EmbeddingEntry::from_article(&articles[0], None, vec![])
                },
            })
            .collect();
        seed.create_batch(rows).await.unwrap();
    }
    seed.create_missing_indexes().await.unwrap();
    seed.compact().await.unwrap();
    drop(seed);
    println!(
        "setup rows={row_count} entries={marked} elapsed_s={:.1}",
        started.elapsed().as_secs_f64()
    );

    let service = Arc::new(EmbeddingService::start(writer.clone()).await.unwrap());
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

    let ids: Vec<String> = (0..marked).map(|i| format!("mark-{i}")).collect();
    let mut probe = marked;
    let mut idle = Vec::new();
    for _ in 0..20 {
        let id = format!("mark-{probe}");
        probe += 1;
        idle.push(single_change(&service, &writer, &seen, &id).await);
    }
    report("idle", idle);
    for size in [0, 64, 256, 1024] {
        let label = if size == 0 {
            "per-entry".to_owned()
        } else {
            format!("batch-{size}")
        };
        seen.lock().unwrap().clear();
        let started = Instant::now();
        let operation = {
            let (service, writer, ids) = (service.clone(), writer.clone(), ids.clone());
            tokio::spawn(async move {
                if size == 0 {
                    per_entry(&service, &writer, &ids).await;
                } else {
                    batched(&service, &writer, &ids, size).await;
                }
            })
        };
        let finished = async {
            let mut first = None;
            let mut last = started;
            for id in &ids {
                let at = wait_for(&seen, id).await;
                first = Some(first.map_or(at, |first: Instant| first.min(at)));
                last = last.max(at);
            }
            (first.unwrap() - started, last - started)
        };
        tokio::pin!(finished);
        let mut delays = Vec::new();
        let (first, total) = loop {
            let id = format!("mark-{probe}");
            probe += 1;
            let change = async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                single_change(&service, &writer, &seen, &id).await
            };
            tokio::pin!(change);
            tokio::select! {
                result = &mut finished => {
                    delays.push(change.await);
                    break result;
                }
                delay = &mut change => delays.push(delay),
            }
        };
        operation.await.unwrap();
        println!(
            "{label} total_s={:.2} first_update_s={:.2}",
            total.as_secs_f64(),
            first.as_secs_f64(),
        );
        report(&label, delays);

        // Restore the unread state and compact before the next measurement.
        for id in &ids {
            mark(&writer, id, true).await;
        }
        let (response, done) = tokio::sync::oneshot::channel();
        service.enqueue(
            Tier::Interactive,
            Message::UpdateStateBatch {
                ids: ids.clone(),
                response: Some(response),
            },
        );
        done.await.unwrap();
        service.enqueue(Tier::Interactive, Message::Compact);
        let (response, done) = tokio::sync::oneshot::channel();
        service.enqueue(
            Tier::Interactive,
            Message::UpdateStateBatch {
                ids: Vec::new(),
                response: Some(response),
            },
        );
        done.await.unwrap();
    }
    Arc::into_inner(service).unwrap().shutdown().await;
    writer.shutdown().await;
}
