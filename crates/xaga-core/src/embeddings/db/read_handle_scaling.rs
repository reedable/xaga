//! Reads through the embedding service's handle while the service writes, compacts and
//! prunes through it, beside the same reads through connections of their own.
//!
//! The measurement changes a copy of the fixture that `collection_counts_at_design_scale`
//! builds.

use crate::library::LibraryLocation;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::filter;
use super::schema::EMBEDDING_DIM;
use super::*;

/// Jobs between compactions, as in the embedding service's loop.
const COMPACT_INTERVAL: usize = 100;
/// Entries whose reading state one job changes, as Mark All Read sends them.
const STATE_BATCH: usize = 64;
/// Rows that the writer replaces and the readers look up.
const REPLACED: usize = 16;

fn row(i: usize) -> EmbeddingEntry {
    EmbeddingEntry {
        id: format!("row{i:09}"),
        kind: Kind::Entry,
        source: format!("https://example.com/{i}"),
        title: format!("Article {i}"),
        created_at: "2026-01-01T00:00:00Z".into(),
        published_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
        checksum: i.to_string(),
        reference: String::new(),
        color: String::new(),
        summary: "A sentence from the article. ".repeat(8),
        tags: vec![],
        topics: vec![],
        entities: vec![],
        feeds: vec![],
        feed_details: None,
        imported_at: String::new(),
        has_comment: false,
        is_unread: true,
        is_favorite: false,
        is_trashed: false,
        vector: Some(vec![0.1; EMBEDDING_DIM as usize]),
    }
}

async fn version(db: &EmbeddingsDb) -> u64 {
    db.table.version().await.unwrap()
}

/// A refresh moves every clone, never back, and leaves a started read at its version.
#[tokio::test]
async fn clones_share_one_version_and_a_started_read_keeps_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let service = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    service
        .create_batch((0..10).map(row).collect())
        .await
        .unwrap();
    let reader = service.clone();
    let other = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();

    let started = reader.table.query().execute().await.unwrap();
    other
        .create_batch((10..15).map(row).collect())
        .await
        .unwrap();
    assert_eq!(service.count().await.unwrap(), 10);
    reader.reload().await.unwrap();
    assert_eq!(version(&service).await, version(&other).await);
    assert_eq!(service.count().await.unwrap(), 15);

    service.create_batch(vec![row(15)]).await.unwrap();
    assert_eq!(reader.count().await.unwrap(), 16);

    let batches: Vec<RecordBatch> = started.try_collect().await.unwrap();
    assert_eq!(batches.iter().map(RecordBatch::num_rows).sum::<usize>(), 10);
}

async fn read_rows(
    started: lancedb::arrow::SendableRecordBatchStream,
) -> Result<usize, lancedb::Error> {
    let batches: Vec<RecordBatch> = started.try_collect().await?;
    Ok(batches.iter().map(RecordBatch::num_rows).sum())
}

async fn small_fragments(dir: &Path) -> EmbeddingsDb {
    let service = EmbeddingsDb::open(&LibraryLocation::local(dir))
        .await
        .unwrap();
    add_fragments(&service).await;
    service
}

/// Adds rows in several small files, which the next compaction replaces.
async fn add_fragments(service: &EmbeddingsDb) {
    let rows = service.count().await.unwrap();
    for start in (rows..rows + 400).step_by(100) {
        let batch = (start..start + 100).map(row).collect();
        service.create_batch(batch).await.unwrap();
    }
}

/// A started read finishes when one compaction runs during it, on the service's handle or
/// its own connection. The next compaction deletes the files that the read was using.
#[tokio::test]
async fn a_started_read_keeps_its_files_for_one_compaction() {
    let dir = tempfile::tempdir().unwrap();
    let service = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let other = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    for reader in [service.clone(), other] {
        add_fragments(&service).await;
        reader.reload().await.unwrap();
        let first = reader.table.query().execute().await.unwrap();
        let second = reader.table.query().execute().await.unwrap();
        let rows = service.count().await.unwrap();

        service.compact().await.unwrap();
        assert_eq!(read_rows(first).await.unwrap(), rows);

        service.create_batch(vec![row(rows)]).await.unwrap();
        service.compact().await.unwrap();
        let error = read_rows(second).await.unwrap_err();
        assert!(error.to_string().contains("ot found"), "{error}");
        assert_eq!(service.count().await.unwrap(), rows + 1);
    }
}

/// A read whose files a second compaction deletes runs again from the latest version, on
/// the service's handle or its own connection, and returns only what that version holds.
#[tokio::test]
async fn a_read_of_a_replaced_version_runs_once_more() {
    let dir = tempfile::tempdir().unwrap();
    let service = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let other = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    for reader in [service.clone(), other] {
        for repeat_fails in [false, true] {
            add_fragments(&service).await;
            let runs = AtomicUsize::new(0);
            let read = reader.read_latest(|db| async {
                let run = runs.fetch_add(1, Ordering::Relaxed);
                let started = db.table.query().execute().await?;
                if run == 0 || repeat_fails {
                    for _ in 0..2 {
                        let rows = service.count().await?;
                        service.create_batch(vec![row(rows)]).await?;
                        service.compact().await?;
                    }
                }
                Ok::<_, EmbeddingsError>(read_rows(started).await?)
            });
            let result = read.await;
            assert_eq!(runs.load(Ordering::Relaxed), 2);
            if repeat_fails {
                let error = result.unwrap_err().to_string();
                assert!(error.contains("ot found"), "{error}");
            } else {
                assert_eq!(result.unwrap(), service.count().await.unwrap());
            }
        }
    }
}

/// A read that fails on the latest version is not repeated, and keeps its error.
#[tokio::test]
async fn a_failed_read_of_the_latest_version_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let db = small_fragments(dir.path()).await;
    let runs = AtomicUsize::new(0);
    let read = db.read_latest(|_| async {
        runs.fetch_add(1, Ordering::Relaxed);
        Err::<(), _>(EmbeddingsError::Parse("damaged".into()))
    });
    assert!(matches!(read.await, Err(EmbeddingsError::Parse(_))));
    assert_eq!(runs.load(Ordering::Relaxed), 1);
}

/// The first compaction after opening deletes the versions that an earlier session left.
#[tokio::test]
async fn the_first_compaction_deletes_versions_from_before_the_index_was_opened() {
    let dir = tempfile::tempdir().unwrap();
    drop(small_fragments(dir.path()).await);
    let service = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let opened = version(&service).await;
    assert!(service.table.list_versions().await.unwrap().len() > 1);

    service.compact().await.unwrap();
    let compacted = version(&service).await;
    let kept = async || {
        let versions = service.table.list_versions().await.unwrap();
        versions.iter().map(|kept| kept.version).min().unwrap()
    };
    assert_eq!(kept().await, opened);

    service.create_batch(vec![row(400)]).await.unwrap();
    service.compact().await.unwrap();
    assert_eq!(kept().await, compacted);
}

/// The times of one operation in milliseconds.
#[derive(Default)]
struct Times(Vec<f64>);

impl Times {
    fn add(&mut self, started: Instant) {
        self.0.push(started.elapsed().as_secs_f64() * 1000.0);
    }

    fn report(&mut self, label: &str) {
        self.0.sort_by(f64::total_cmp);
        let at = |q: f64| self.0[((self.0.len() - 1) as f64 * q) as usize];
        if !self.0.is_empty() {
            println!(
                "{label:<22} n={:<6} median_ms={:<9.3} p95_ms={:<9.3} max_ms={:.3}",
                self.0.len(),
                at(0.5),
                at(0.95),
                at(1.0)
            );
        }
    }
}

#[derive(Default)]
struct Observed {
    times: BTreeMap<String, Times>,
    errors: BTreeMap<String, (usize, String)>,
    /// Handles behind the last finished commit, before and after the refresh.
    behind_before: usize,
    behind_after: usize,
    /// Lookups of a replaced row, and those that found no row.
    lookups: usize,
    missing: usize,
}

impl Observed {
    fn merge(&mut self, other: Self) {
        for (label, times) in other.times {
            self.times.entry(label).or_default().0.extend(times.0);
        }
        for (label, (count, message)) in other.errors {
            self.errors.entry(label).or_insert((0, message)).0 += count;
        }
        self.behind_before += other.behind_before;
        self.behind_after += other.behind_after;
        self.lookups += other.lookups;
        self.missing += other.missing;
    }
}

/// Lists the Saved rows, timing the wait for the query, for its rows, and for the Entries
/// made from them.
async fn read_in_stages(db: &EmbeddingsDb, seen: &mut Observed) -> Result<(), EmbeddingsError> {
    let started = Instant::now();
    let stream = db
        .table
        .query()
        .select(Select::columns(&EmbeddingsDb::SUMMARY_COLUMNS))
        .only_if_expr(db.visible(db.saved(None), None).into_expr())
        .execute()
        .await?;
    let planned = Instant::now();
    let batches: Vec<RecordBatch> = stream.try_collect().await?;
    let fetched = Instant::now();
    let entries = entries_from_batches(&batches);
    let stage = |from: Instant, to: Instant| (to - from).as_secs_f64() * 1000.0;
    for (label, ms) in [
        ("saved: plan", stage(started, planned)),
        ("saved: fetch rows", stage(planned, fetched)),
        ("saved: make entries", stage(fetched, Instant::now())),
    ] {
        seen.times.entry(label.into()).or_default().0.push(ms);
    }
    assert!(!entries.is_empty());
    Ok(())
}

async fn read_until(
    db: EmbeddingsDb,
    reader: usize,
    ids: Arc<Vec<String>>,
    committed: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
) -> Observed {
    let mut seen = Observed::default();
    for round in reader.. {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let last = committed.load(Ordering::SeqCst);
        seen.behind_before += usize::from(version(&db).await < last);
        let started = Instant::now();
        let refreshed = db.reload().await;
        seen.times.entry("refresh".into()).or_default().add(started);
        seen.behind_after += usize::from(version(&db).await < last);

        let at = (round * 7919) % (ids.len() - 200);
        let started = Instant::now();
        let (label, result) = match (refreshed, round % 6) {
            (Err(error), _) => ("refresh", Err(error)),
            (_, 0) => ("counts", db.all_entities_counts().await.map(drop)),
            (_, 1) => (
                "list 100 by id",
                db.list_entries_by_ids(&ids[at..at + 100]).await.map(drop),
            ),
            (_, 2) => (
                "related",
                db.search_related(&ids[at], Some(20), None, None, None)
                    .await
                    .map(drop),
            ),
            (_, 3) => ("unread ids", db.unread_ids().await.map(drop)),
            (_, 4) => ("saved list", read_in_stages(&db, &mut seen).await),
            _ => {
                let found = db.find_entry_by_id(&ids[round / 6 % REPLACED]).await;
                seen.lookups += 1;
                seen.missing += usize::from(matches!(found, Ok(None)));
                ("lookup", found.map(drop))
            }
        };
        match result {
            Ok(()) => seen.times.entry(label.into()).or_default().add(started),
            Err(error) => {
                let message = error.to_string();
                seen.errors.entry(label.into()).or_insert((0, message)).0 += 1;
            }
        }
    }
    seen
}

/// Alternates a reading-state batch and a row replacement, compacting as the service does.
async fn write_until(
    db: EmbeddingsDb,
    ids: Arc<Vec<String>>,
    committed: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
) -> Observed {
    let mut seen = Observed::default();
    for job in 1.. {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let started = Instant::now();
        let (label, result) = if job % 2 == 0 {
            let at = REPLACED + (job * STATE_BATCH) % (ids.len() - REPLACED - STATE_BATCH);
            let changed = &ids[at..at + STATE_BATCH];
            let unread = job % 4 == 0;
            (
                "write: state batch",
                db.update_unread_batch(changed, unread).await,
            )
        } else {
            let entry = db.find_entry_by_id(&ids[job / 2 % REPLACED]).await;
            let result = match entry {
                Ok(entry) => {
                    db.upsert(entry.expect("only this task replaces rows"))
                        .await
                }
                Err(error) => Err(error),
            };
            ("write: replace row", result)
        };
        match result {
            Ok(()) => seen.times.entry(label.into()).or_default().add(started),
            Err(error) => {
                let message = error.to_string();
                seen.errors.entry(label.into()).or_insert((0, message)).0 += 1;
            }
        }
        if job % COMPACT_INTERVAL == 0 {
            let started = Instant::now();
            match db.compact().await {
                Ok(()) => seen
                    .times
                    .entry("write: compact".into())
                    .or_default()
                    .add(started),
                Err(error) => {
                    let message = error.to_string();
                    let errors = seen.errors.entry("write: compact".into());
                    errors.or_insert((0, message)).0 += 1;
                }
            }
        }
        committed.store(version(&db).await, Ordering::SeqCst);
    }
    seen
}

/// The total size of the files under `dir`. A file deleted during the walk counts as empty.
fn disk_bytes(dir: &Path) -> u64 {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(metadata) if metadata.is_dir() => disk_bytes(&entry.path()),
            Ok(metadata) => metadata.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Runs the readers and the writer on `XAGA_READ_HANDLE_DIR` for `XAGA_READ_HANDLE_SECONDS`.
/// `XAGA_READ_HANDLE_READERS` sets the readers, `XAGA_READ_HANDLE_SEPARATE=1` gives each its
/// own connection, and `XAGA_READ_HANDLE_WRITES=0` leaves out the writer.
#[tokio::test(flavor = "multi_thread", worker_threads = 10)]
#[ignore = "design-scale measurement; changes the library in XAGA_READ_HANDLE_DIR"]
async fn read_handle_at_design_scale() {
    let setting = |name: &str, default: usize| {
        std::env::var(format!("XAGA_READ_HANDLE_{name}"))
            .map_or(default, |value| value.parse().unwrap())
    };
    let dir = std::env::var("XAGA_READ_HANDLE_DIR").expect("XAGA_READ_HANDLE_DIR");
    let dir = Path::new(&dir);
    let (readers, separate) = (setting("READERS", 4), setting("SEPARATE", 0) != 0);
    let (writes, seconds) = (setting("WRITES", 1) != 0, setting("SECONDS", 60));

    let service = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir))
        .await
        .unwrap();
    let batches: Vec<RecordBatch> = service
        .table
        .query()
        .select(Select::columns(&["id"]))
        .only_if_expr(
            filter::kind(Kind::Entry)
                .and(filter::has_vector())
                .into_expr(),
        )
        .limit(50_000)
        .execute()
        .await
        .unwrap()
        .try_collect()
        .await
        .unwrap();
    let ids = batches.iter().flat_map(|batch| {
        let ids = batch.column(0).as_any().downcast_ref::<StringArray>();
        ids.unwrap().iter().flatten().map(str::to_owned)
    });
    let ids = Arc::new(ids.collect::<Vec<_>>());
    let committed = Arc::new(AtomicU64::new(version(&service).await));
    let stop = Arc::new(AtomicBool::new(false));

    let mut tasks = Vec::new();
    for reader in 0..readers {
        let db = if separate {
            EmbeddingsDb::open_readonly(&LibraryLocation::local(dir))
                .await
                .unwrap()
        } else {
            service.clone()
        };
        let shared = (ids.clone(), committed.clone(), stop.clone());
        tasks.push(tokio::spawn(read_until(
            db, reader, shared.0, shared.1, shared.2,
        )));
    }
    if writes {
        let shared = (ids.clone(), committed.clone(), stop.clone());
        tasks.push(tokio::spawn(write_until(
            service.clone(),
            shared.0,
            shared.1,
            shared.2,
        )));
    }
    let started = Instant::now();
    let index = crate::library::index_path(&LibraryLocation::local(dir));
    let opened_bytes = disk_bytes(&index);
    let mut largest_bytes = opened_bytes;
    while started.elapsed() < Duration::from_secs(seconds as u64) {
        tokio::time::sleep(Duration::from_millis(500)).await;
        largest_bytes = largest_bytes.max(disk_bytes(&index));
    }
    stop.store(true, Ordering::Relaxed);
    let mut seen = Observed::default();
    for task in tasks {
        seen.merge(task.await.unwrap());
    }
    println!(
        "readers={readers} separate={separate} writes={writes} seconds={:.1}",
        started.elapsed().as_secs_f64()
    );
    let gib = |bytes: u64| bytes as f64 / f64::from(1 << 30);
    println!(
        "index_gib opened={:.2} largest={:.2} finished={:.2}",
        gib(opened_bytes),
        gib(largest_bytes),
        gib(disk_bytes(&index))
    );
    for (label, times) in &mut seen.times {
        times.report(label);
    }
    println!(
        "behind before refresh={} after refresh={} lookups={} missing={}",
        seen.behind_before, seen.behind_after, seen.lookups, seen.missing
    );
    for (label, (count, message)) in &seen.errors {
        println!("ERROR {label} count={count} first={message}");
    }
}

/// SPIKE: the reads of a launch, together, while the startup compaction runs, on clones of
/// the index in `XAGA_SPIKE_DIR`. Each case first replaces some rows, as a session would.
#[tokio::test(flavor = "multi_thread", worker_threads = 10)]
#[ignore = "spike reproduction"]
async fn spike_first_list_during_startup_compaction() {
    use crate::query::entities::list_all_entities;
    use crate::types::EntityFilter::All;
    let source = std::env::var("XAGA_SPIKE_DIR").unwrap();
    fn clone_dir(from: &Path) -> tempfile::TempDir {
        let to = tempfile::tempdir().unwrap();
        let status = std::process::Command::new("cp")
            .arg("-Rc")
            .arg(format!("{}/.", from.display()))
            .arg(to.path())
            .status();
        assert!(status.unwrap().success());
        to
    }
    for changed in [1usize, 20, 80] {
        let fixture = clone_dir(Path::new(&source));
        let db = EmbeddingsDb::open(&LibraryLocation::local(fixture.path()))
            .await
            .unwrap();
        let ids: Vec<String> = db.unread_ids().await.unwrap().into_iter().collect();
        for id in ids.iter().take(changed) {
            let entry = db.find_entry_by_id(id).await.unwrap().unwrap();
            db.upsert(entry).await.unwrap();
        }
        drop(db);
        let probe = clone_dir(fixture.path());
        let db = EmbeddingsDb::open(&LibraryLocation::local(probe.path()))
            .await
            .unwrap();
        let started = Instant::now();
        let rows = list_all_entities(&db, All).await.unwrap().len();
        let list_time = started.elapsed();
        let started = Instant::now();
        db.compact().await.unwrap();
        let compact_time = started.elapsed();
        drop(db);
        let (mut runs, mut list_failed, mut other_failed) = ([0; 12], [0; 12], [0; 12]);
        let mut second_launch_failed = 0;
        let mut message = String::new();
        let deadline = Instant::now() + Duration::from_secs(16);
        for attempt in 0.. {
            if Instant::now() > deadline {
                break;
            }
            let step = attempt % 12;
            let dir = clone_dir(fixture.path());
            for launch in 0..2 {
                let service = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
                    .await
                    .unwrap();
                let reader = service.clone();
                let compaction = tokio::spawn(async move { service.compact().await });
                tokio::time::sleep(compact_time * step as u32 / 10).await;
                let others: Vec<_> = (0..8)
                    .map(|i| {
                        let db = reader.clone();
                        tokio::spawn(async move {
                            db.reload().await?;
                            match i % 3 {
                                0 => db.all_entities_counts().await.map(drop),
                                1 => db.unread_ids().await.map(drop),
                                _ => db.saved_ids().await.map(drop),
                            }
                        })
                    })
                    .collect();
                let list = async {
                    reader.reload().await?;
                    list_all_entities(&reader, All)
                        .await
                        .map_err(|error| EmbeddingsError::LanceDb(error.to_string()))
                }
                .await;
                for other in others {
                    other_failed[step] += usize::from(other.await.unwrap().is_err());
                }
                compaction.await.unwrap().unwrap();
                if let Err(error) = list {
                    message = error.to_string();
                    if launch == 0 {
                        list_failed[step] += 1;
                    } else {
                        second_launch_failed += 1;
                    }
                    reader.reload().await.unwrap();
                    assert_eq!(list_all_entities(&reader, All).await.unwrap().len(), rows);
                }
            }
            runs[step] += 1;
        }
        println!(
            "SPIKE changed={changed} rows={rows} list={list_time:?} compact={compact_time:?} runs={runs:?} list_failed={list_failed:?} second_launch_failed={second_launch_failed} other_failed={other_failed:?} error={}",
            message.chars().take(400).collect::<String>()
        );
    }
}
