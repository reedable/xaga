//! The stages of a fresh recovery at the design target: reading and parsing the source
//! files at several read concurrencies, and writing pending rows in several batch sizes.
//!
//! One process writes the source files and others measure, so that building the fixture
//! stays out of the measured memory.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures::StreamExt;

use super::*;
use crate::embeddings::row::{article_embed_text, checksum};
use crate::types::Article;

fn setting(name: &str, default: usize) -> usize {
    std::env::var(name).map_or(default, |value| value.parse().unwrap())
}

fn seconds(time: Duration) -> f64 {
    time.as_secs_f64()
}

/// The value at `percent` of the sorted times, in milliseconds.
fn percentile(times: &mut [Duration], percent: usize) -> f64 {
    if times.is_empty() {
        return f64::NAN;
    }
    times.sort();
    seconds(times[(times.len() - 1) * percent / 100]) * 1000.0
}

fn article_id(index: usize) -> String {
    format!("{index:012x}")
}

/// An article file with about `bytes` of text.
fn article_file(index: usize, bytes: usize) -> String {
    let sentence = "The gardener planted early tomatoes beside the old stone wall. ";
    format!(
        "---\nid: \"{}\"\nsource: https://example.org/{index}\ntitle: Article {index}\n---\n\nPart {index}. {}\n",
        article_id(index),
        sentence.repeat(bytes / sentence.len())
    )
}

/// Parses a file as recovery does after its validated read.
fn parse(raw: &str, path: &Path) -> Article {
    let (fm, body) = crate::md::parse_indexed(raw, path).unwrap();
    crate::md::md_to_article(crate::md::Markdown {
        id: crate::util::entity_id(path),
        fm,
        body,
    })
}

/// The bytes a read produced, after the work recovery does on each article.
fn check(article: &Article) -> usize {
    std::hint::black_box(checksum(&article.meta.title, article_embed_text(article)));
    article.content.len()
}

/// Reads every source file with `concurrency` files in progress, and keeps their order.
/// `scan` lists the paths only. `raw` reads the text without parsing it. `loop` reads as
/// recovery does, and parses on the calling thread. `blocking` reads and parses each file
/// in one task on the blocking pool.
async fn read_files(library: &Path, way: &str, concurrency: usize) -> (usize, usize) {
    let paths = crate::library::scan_entry_documents(library).map(|path| path.unwrap().0);
    let mut files = 0;
    let mut bytes = 0;
    macro_rules! drain {
        ($read:expr) => {{
            let read = paths.map($read).buffered(concurrency);
            futures::pin_mut!(read);
            while let Some(size) = read.next().await {
                files += 1;
                bytes += size;
            }
        }};
    }
    match way {
        "scan" => drain!(|_| std::future::ready(0)),
        "raw" => {
            drain!(
                |path: PathBuf| async move { crate::fs::read_md_capped(&path).await.unwrap().len() }
            )
        }
        "loop" => drain!(|path: PathBuf| async move {
            let raw = crate::persistence::walk::read_entry(&path, None, "Measurement")
                .await
                .unwrap();
            check(&parse(&raw, &path))
        }),
        "blocking" => drain!(|path: PathBuf| async move {
            tokio::task::spawn_blocking(move || {
                let raw = std::fs::read_to_string(&path).unwrap();
                // `read_entry` parses once to validate, and recovery parses again.
                std::hint::black_box(crate::md::parse_indexed(&raw, &path).unwrap());
                check(&parse(&raw, &path))
            })
            .await
            .unwrap()
        }),
        other => panic!("unknown way to read {other}"),
    }
    (files, bytes)
}

/// Repeats two app reads until `stop` is set, each through a handle that shares the
/// writer's table state, and returns their times.
async fn probe_reads(db: EmbeddingsDb, stop: &AtomicBool) -> (Vec<Duration>, Vec<Duration>) {
    let (mut rows, mut counts) = (Vec::new(), Vec::new());
    while !stop.load(Ordering::Relaxed) {
        let started = Instant::now();
        db.get_entry(&article_id(0)).await.unwrap();
        rows.push(started.elapsed());
        let started = Instant::now();
        db.all_entities_counts().await.unwrap();
        counts.push(started.elapsed());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    (rows, counts)
}

/// Writes `total` pending rows in batches of `batch`, timing each stage, then compacts.
/// With `probe`, another thread reads the table meanwhile.
async fn write_rows(library: &Path, total: usize, batch: usize, bytes: usize, probe: bool) {
    let db = EmbeddingsDb::open(library).await.unwrap();
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let reader = probe.then(|| {
        let (db, stop) = (db.clone(), stop.clone());
        std::thread::spawn(move || {
            tokio::runtime::Runtime::new()
                .unwrap()
                .block_on(probe_reads(db, &stop))
        })
    });

    let path = |index| crate::library::entry_path(library, &article_id(index));
    let (mut build, mut convert) = (Duration::ZERO, Duration::ZERO);
    let mut commits = Vec::new();
    let writing = Instant::now();
    let mut fixture = Duration::ZERO;
    for start in (0..total).step_by(batch) {
        let started = Instant::now();
        let articles: Vec<_> = (start..total.min(start + batch))
            .map(|index| parse(&article_file(index, bytes), &path(index)))
            .collect();
        fixture += started.elapsed();

        let started = Instant::now();
        let rows: Vec<_> = articles
            .iter()
            .map(|article| EmbeddingEntry::from_article(article, None, vec![]))
            .collect();
        build += started.elapsed();

        // The two halves of `add_batch`.
        let started = Instant::now();
        let rows = entries_to_batch(rows, &db.schema).unwrap();
        convert += started.elapsed();
        let started = Instant::now();
        let reader: Box<dyn RecordBatchReader + Send> =
            Box::new(RecordBatchIterator::new([Ok(rows)], db.schema.clone()));
        db.table.add(reader).execute().await.unwrap();
        commits.push(started.elapsed());
    }
    let elapsed = writing.elapsed() - fixture;
    stop.store(true, Ordering::Relaxed);
    let commit: Duration = commits.iter().sum();
    let tenth = commits.len().div_ceil(10);
    let mean =
        |times: &[Duration]| seconds(times.iter().sum::<Duration>()) * 1000.0 / times.len() as f64;
    println!(
        "rows={total} batch={batch} write_s={:.2} row_us={:.1} build_s={:.2} convert_s={:.2} commit_s={:.2} commits={} first_tenth_ms={:.1} last_tenth_ms={:.1} commit_p50_ms={:.1} commit_max_ms={:.1}",
        seconds(elapsed),
        seconds(elapsed) * 1e6 / total as f64,
        seconds(build),
        seconds(convert),
        seconds(commit),
        commits.len(),
        mean(&commits[..tenth]),
        mean(&commits[commits.len() - tenth..]),
        percentile(&mut commits, 50),
        percentile(&mut commits, 100),
    );
    if let Some(reader) = reader {
        let (mut rows, mut counts) = reader.join().unwrap();
        println!(
            "batch={batch} probes={} row_p50_ms={:.1} row_p95_ms={:.1} row_max_ms={:.1} counts_p50_ms={:.1} counts_p95_ms={:.1} counts_max_ms={:.1}",
            rows.len(),
            percentile(&mut rows, 50),
            percentile(&mut rows, 95),
            percentile(&mut rows, 100),
            percentile(&mut counts, 50),
            percentile(&mut counts, 95),
            percentile(&mut counts, 100),
        );
    }

    assert_eq!(db.count().await.unwrap(), total);
    let started = Instant::now();
    db.all_entities_counts().await.unwrap();
    let before = started.elapsed();
    let started = Instant::now();
    db.compact().await.unwrap();
    let compact = started.elapsed();
    let started = Instant::now();
    db.all_entities_counts().await.unwrap();
    println!(
        "batch={batch} counts_before_compact_ms={:.1} compact_s={:.2} counts_after_compact_ms={:.1}",
        seconds(before) * 1000.0,
        seconds(compact),
        seconds(started.elapsed()) * 1000.0,
    );
}

/// Each way of reading gives the same files, in the order they were listed.
#[tokio::test]
async fn concurrent_reads_return_every_file() {
    let library = tempfile::tempdir().unwrap();
    write_files(library.path(), 40, 500);
    let expected = read_files(library.path(), "loop", 1).await;
    assert_eq!(expected.0, 40);
    for way in ["loop", "blocking"] {
        assert_eq!(read_files(library.path(), way, 8).await, expected);
    }
}

fn write_files(library: &Path, articles: usize, bytes: usize) {
    for index in 0..articles {
        let path = crate::library::entry_path(library, &article_id(index));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, article_file(index, bytes)).unwrap();
    }
}

/// One step, chosen by `XAGA_BULK_STEP`: `build` writes the source files to
/// `XAGA_BULK_DIR`, `read` reads them, and `write` writes rows to a new table there.
///
/// The runtime has one thread, as the embedding service's does.
#[tokio::test]
#[ignore = "design-scale measurement; run each step in its own process"]
async fn bulk_insert_at_design_scale() {
    let dir = PathBuf::from(std::env::var("XAGA_BULK_DIR").expect("XAGA_BULK_DIR"));
    let articles = setting("XAGA_BULK_ARTICLES", 100_000);
    let bytes = setting("XAGA_BULK_BYTES", 1_700);
    match std::env::var("XAGA_BULK_STEP")
        .expect("XAGA_BULK_STEP")
        .as_str()
    {
        "build" => write_files(&dir, articles, bytes),
        "read" => {
            let way = std::env::var("XAGA_BULK_READ").unwrap_or("loop".into());
            let concurrency = setting("XAGA_BULK_CONCURRENCY", 1);
            for _ in 0..setting("XAGA_BULK_ROUNDS", 1) {
                let started = Instant::now();
                let (files, read) = read_files(&dir, &way, concurrency).await;
                let elapsed = started.elapsed();
                println!(
                    "read={way} concurrency={concurrency} files={files} mb={} seconds={:.2} file_us={:.1}",
                    read / 1_000_000,
                    seconds(elapsed),
                    seconds(elapsed) * 1e6 / files as f64,
                );
            }
        }
        "write" => {
            let table = tempfile::tempdir_in(&dir).unwrap();
            let batch = setting("XAGA_BULK_BATCH", 1_024);
            let probe = setting("XAGA_BULK_PROBE", 0) != 0;
            write_rows(table.path(), articles, batch, bytes, probe).await;
        }
        other => panic!("unknown step {other}"),
    }
}
