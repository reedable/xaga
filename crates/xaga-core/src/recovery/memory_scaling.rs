//! Peak memory of a fresh recovery, by phase, and how much of it each design would keep.
//!
//! One process builds the library and others measure it, so building it stays out of the
//! measured memory. Nothing drains the queue, as in the app: the service loop awaits
//! `recover_library` and receives no queued message before it returns.
//!
//! Steps, chosen with `XAGA_REINDEX_STEP`:
//! - `build` writes the library files to `XAGA_REINDEX_DIR`.
//! - `current` runs `recover_library`.
//! - `walk` runs the scan alone and drops each record: what the scan itself retains.
//! - `chunked` passes records through a bounded channel to a task that writes each batch
//!   and drops it. It models only the row stage of the bounded designs, not the vectors.
//!   `XAGA_REINDEX_BATCH` sets the rows in a batch and the size of the channel.
//! - `unchanged` fills the index with rows and vectors, then times a scan that finds
//!   nothing to correct, `XAGA_REINDEX_ROUNDS` times. It uses one thread, as the service does.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::dispatch::recover_library;
use super::embeddings::scan_library_at_startup;
use super::*;
use crate::embeddings::service::Senders;
use crate::embeddings::{
    EmbeddingEntry, EmbeddingsDb, IndexBuild, Message, RebuildProgress, RebuildReporter,
};
use crate::library_writer::LibraryWriter;

const MIB: f64 = 1024.0 * 1024.0;

fn setting(name: &str, default: usize) -> usize {
    std::env::var(name).map_or(default, |value| value.parse().unwrap())
}

/// The current and the peak physical footprint of this process, in bytes.
fn footprint() -> (u64, u64) {
    // `rusage_info_v4` is 296 bytes: a 16-byte UUID, then 35 `u64` fields.
    const RUSAGE_INFO_V4: i32 = 4;
    const PHYS_FOOTPRINT: usize = 2 + 7;
    const LIFETIME_MAX_PHYS_FOOTPRINT: usize = 2 + 28;
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    let mut info = [0u64; 37];
    let pid = std::process::id() as i32;
    // SAFETY: the buffer has the size and alignment of `rusage_info_v4`.
    let status = unsafe { proc_pid_rusage(pid, RUSAGE_INFO_V4, info.as_mut_ptr()) };
    assert_eq!(status, 0);
    (info[PHYS_FOOTPRINT], info[LIFETIME_MAX_PHYS_FOOTPRINT])
}

const PHASES: [&str; 3] = ["start", "scan", "rows"];

/// Samples the footprint until dropped, and ends the process if it passes the budget.
struct Sampler {
    phase: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<[u64; PHASES.len()]>>,
}

impl Sampler {
    fn start(budget: u64) -> Self {
        let phase = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (current, stopped) = (phase.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            let mut peaks = [0; PHASES.len()];
            while !stopped.load(Ordering::Relaxed) {
                let phase = current.load(Ordering::Relaxed);
                let (now, _) = footprint();
                peaks[phase] = peaks[phase].max(now);
                if now > budget {
                    println!(
                        "over_budget phase={} footprint_mib={:.0}",
                        PHASES[phase],
                        now as f64 / MIB
                    );
                    std::process::exit(3);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            peaks
        });
        Self {
            phase,
            stop,
            thread: Some(thread),
        }
    }

    fn finish(mut self) -> [u64; PHASES.len()] {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap()
    }
}

fn url(index: usize) -> String {
    format!("https://example.com/articles/2026/01/fixture-article-{index}")
}

fn article_id(index: usize) -> String {
    crate::util::url_hash12(&crate::util::normalize_url(&url(index)).unwrap())
}

/// Each article is in one Feed. A Topic has only a title.
fn build(dir: &Path, entries: usize, bytes: usize, feeds: usize, topics: usize) {
    for path in [
        crate::library::entry_path(dir, "x"),
        crate::library::feed_path(dir, "x"),
        crate::library::topic_path(dir, "x"),
    ] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    }
    let sentence = "The gardener planted early tomatoes beside the old stone wall. ";
    let body = sentence.repeat(bytes / sentence.len());
    for index in 0..entries {
        let id = article_id(index);
        // Without a saved ID, recovery would first write one to every file.
        let text = format!(
            "---\nid: \"{id}\"\nsource: {}\ntitle: Fixture article number {index}\n---\n\nPart {index}. {body}\n",
            url(index)
        );
        std::fs::write(crate::library::entry_path(dir, &id), text).unwrap();
    }
    for feed in 0..feeds {
        let id = format!("feed{feed:08}");
        let mut xml = format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom"><id>urn:{id}</id><xaga:id>{id}</xaga:id><title>Feed {feed}</title><updated>2026-01-01T00:00:00Z</updated><link rel="self" href="https://example.com/{id}"/>"#
        );
        for index in (feed..entries).step_by(feeds) {
            let link = url(index);
            write!(
                xml,
                r#"<entry><id>{link}</id><title>Fixture article number {index}</title><updated>2026-01-01T00:00:00Z</updated><link rel="alternate" href="{link}"/></entry>"#
            )
            .unwrap();
        }
        xml.push_str("</feed>");
        std::fs::write(crate::library::feed_path(dir, &id), xml).unwrap();
    }
    for topic in 0..topics {
        let id = format!("00000000-0000-4000-8000-{topic:012x}");
        let text = format!(
            "---\nid: \"{id}\"\ntitle: Topic {topic}\ncreated_at: \"2026-01-01T00:00:00Z\"\n---\n"
        );
        std::fs::write(crate::library::topic_path(dir, &id), text).unwrap();
    }
}

/// Counts records and drops them.
#[derive(Default)]
struct DropSink {
    records: usize,
}

impl CorrectionSink for DropSink {
    fn topic(&mut self, _: Topic) {
        self.records += 1;
    }
    fn entry(&mut self, _: Entry) {
        self.records += 1;
    }
    fn article(&mut self, _: Article, _: Vec<String>, _: crate::tags::AnnotationTagIds) {
        self.records += 1;
    }
}

/// Sends each row to a bounded channel and drops the record. The visitor is synchronous,
/// so it blocks its thread while the channel is full.
struct ChunkedSink {
    rows: flume::Sender<EmbeddingEntry>,
    records: usize,
    vector: Option<Vec<f32>>,
}

impl ChunkedSink {
    fn send(&mut self, row: EmbeddingEntry) {
        self.records += 1;
        tokio::task::block_in_place(|| self.rows.send(row).unwrap());
    }
}

impl CorrectionSink for ChunkedSink {
    fn topic(&mut self, topic: Topic) {
        self.send(EmbeddingEntry::from_topic(&topic, self.vector.clone()));
    }
    fn entry(&mut self, entry: Entry) {
        let tags = entry.tag_ids.as_deref().unwrap_or_default().to_vec();
        self.send(EmbeddingEntry::from_entry(
            &entry,
            "",
            self.vector.clone(),
            tags,
        ));
    }
    fn article(&mut self, article: Article, tags: Vec<String>, _: crate::tags::AnnotationTagIds) {
        self.send(EmbeddingEntry::from_article(
            &article,
            self.vector.clone(),
            tags,
        ));
    }
}

async fn write_rows(db: EmbeddingsDb, rows: flume::Receiver<EmbeddingEntry>, size: usize) {
    let mut batch = Vec::with_capacity(size);
    while let Ok(row) = rows.recv_async().await {
        batch.push(row);
        if batch.len() == size {
            db.create_batch(std::mem::take(&mut batch)).await.unwrap();
        }
    }
    if !batch.is_empty() {
        db.create_batch(batch).await.unwrap();
    }
}

fn time_unchanged_scans(dir: &Path, db: &EmbeddingsDb, writer: &LibraryWriter) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    for _ in 0..setting("XAGA_REINDEX_ROUNDS", 3) {
        let mut sink = DropSink::default();
        let started = Instant::now();
        let residue = runtime
            .block_on(scan_library_at_startup(dir, db, &mut sink, writer))
            .unwrap();
        println!("unchanged_s={:.2}", started.elapsed().as_secs_f64());
        assert!(residue.complete && residue.to_delete.is_empty());
        assert_eq!(sink.records, 0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "design-scale measurement; set XAGA_REINDEX_DIR and XAGA_REINDEX_STEP"]
async fn fresh_recovery_memory_at_design_scale() {
    let dir = PathBuf::from(std::env::var("XAGA_REINDEX_DIR").unwrap());
    let step = std::env::var("XAGA_REINDEX_STEP").unwrap();
    let entries = setting("XAGA_REINDEX_ENTRIES", 10_000);
    let bytes = setting("XAGA_REINDEX_BYTES", 1_700);
    let feeds = setting("XAGA_REINDEX_FEEDS", 100);
    let topics = setting("XAGA_REINDEX_TOPICS", 170);
    if step == "build" {
        build(&dir, entries, bytes, feeds, topics);
        return;
    }
    let budget = setting("XAGA_REINDEX_BUDGET_MIB", 2_048) as u64 * 1024 * 1024;
    let records = entries + feeds + topics;

    let writer = LibraryWriter::start(dir.clone(), crate::library::acquire_lock(&dir).unwrap());
    // Each run starts from an empty index.
    EmbeddingsDb::delete_index_directory(&dir, &writer.lock()).unwrap();
    let db = EmbeddingsDb::open_writer(&dir, &writer.lock())
        .await
        .unwrap();

    let sampler = Sampler::start(budget);
    let phase = sampler.phase.clone();
    std::thread::sleep(Duration::from_millis(50));
    let started = Instant::now();
    phase.store(1, Ordering::Relaxed);
    let mut scan = None;
    let mut queue = 0;
    let mut drained = None;
    match step.as_str() {
        "current" => {
            let (senders, queued) = Senders::for_maintenance_test();
            // Entries and Topics are counted as they are read; Feeds are read last.
            let (reporter, mut progress) = RebuildReporter::new(IndexBuild::new(entries + topics));
            let scanned = tokio::spawn({
                let phase = phase.clone();
                async move {
                    progress
                        .wait_for(|progress| {
                            !matches!(progress, RebuildProgress::Rows { done, total } if done < total)
                        })
                        .await
                        .unwrap();
                    phase.store(2, Ordering::Relaxed);
                    started.elapsed()
                }
            });
            recover_library(&dir, &db, &senders, &writer, None, Some(&reporter)).await;
            scan = Some(scanned.await.unwrap());
            queue = queued.len();
            let before = footprint().0;
            let embeds = queued
                .drain()
                .filter(|message| matches!(message, Message::UpdateVector(_)))
                .count();
            // Topics are queued on the Interactive tier, which this test discards.
            assert_eq!(embeds, entries + feeds);
            drained = Some((before, footprint().0));
        }
        "walk" => {
            let mut sink = DropSink::default();
            let residue = scan_library_at_startup(&dir, &db, &mut sink, &writer)
                .await
                .unwrap();
            assert!(residue.complete);
            assert_eq!(sink.records, entries + topics);
        }
        "chunked" | "unchanged" => {
            let batch = setting("XAGA_REINDEX_BATCH", 1_024);
            let (sender, receiver) = flume::bounded(batch);
            let rows = tokio::spawn(write_rows(db.clone(), receiver, batch));
            let mut sink = ChunkedSink {
                rows: sender,
                records: 0,
                vector: (step == "unchanged").then(|| vec![0.5; 384]),
            };
            let residue = scan_library_at_startup(&dir, &db, &mut sink, &writer)
                .await
                .unwrap();
            assert!(residue.complete);
            assert_eq!(sink.records, entries + topics);
            drop(sink);
            rows.await.unwrap();
            if step == "unchanged" {
                db.compact().await.unwrap();
                tokio::task::block_in_place(|| {
                    std::thread::scope(|scope| {
                        scope.spawn(|| time_unchanged_scans(&dir, &db, &writer));
                    });
                });
            }
        }
        _ => panic!("unknown step"),
    }
    let elapsed = started.elapsed();
    let peaks = sampler.finish();
    let mib = |bytes: u64| bytes as f64 / MIB;
    println!(
        "step={step} entries={entries} bytes={bytes} records={records} peak_mib={:.0} start_mib={:.0} scan_mib={:.0} rows_mib={:.0} queue={queue} scan_s={:.2} total_s={:.2} queue_full_mib={:.0} queue_dropped_mib={:.0}",
        mib(footprint().1),
        mib(peaks[0]),
        mib(peaks[1]),
        mib(peaks[2]),
        scan.unwrap_or(elapsed).as_secs_f64(),
        elapsed.as_secs_f64(),
        mib(drained.map_or(0, |(full, _)| full)),
        mib(drained.map_or(0, |(_, empty)| empty)),
    );
    if step != "walk" {
        let expected = if step == "current" {
            records
        } else {
            records - feeds
        };
        assert_eq!(db.count().await.unwrap(), expected);
    }
    writer.shutdown().await;
}
