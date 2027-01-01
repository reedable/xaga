//! Recovery's metadata read at the design target: `list_entries_meta`, which finds the
//! rows without a vector in a query of their own, against single queries for the same map.
//!
//! The fixture is built by one process and measured by others, so its cost stays out
//! of the measured memory.

use crate::library::LibraryLocation;
use std::hash::{DefaultHasher, Hash, Hasher};

use super::queries::EntryMeta;
use super::schema::EMBEDDING_DIM;
use super::*;

const TAG_A: &str = "46fa4a27-1ddf-448a-a5e6-95691a29c602";
const TAG_B: &str = "46fa4a27-1ddf-448a-a5e6-95691a29c603";

const META_COLUMNS: [&str; 8] = [
    "id",
    "checksum",
    "reference",
    "kind",
    "items",
    "is_unread",
    "color",
    "tags",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Read {
    /// No projection: the result holds every column, vectors included.
    AllColumns,
    /// The columns the map needs, with vector presence computed by the query.
    Projected,
    /// The same columns without vector presence, to show what computing it costs.
    /// It cannot give the map: recovery needs to find rows without a vector.
    WithoutPresence,
}

impl Read {
    fn select(self) -> Select {
        let mut columns: Vec<_> = META_COLUMNS.iter().map(|name| (*name, *name)).collect();
        match self {
            Read::AllColumns => return Select::All,
            Read::Projected => columns.push(("has_vector", "vector IS NOT NULL")),
            Read::WithoutPresence => {}
        }
        Select::dynamic(&columns)
    }

    async fn collect(self, db: &EmbeddingsDb) -> Vec<RecordBatch> {
        db.table
            .query()
            .select(self.select())
            .execute()
            .await
            .unwrap()
            .try_collect()
            .await
            .unwrap()
    }
}

fn column<'a, T: 'static>(batch: &'a RecordBatch, name: &str) -> &'a T {
    batch
        .column_by_name(name)
        .and_then(|column| column.as_any().downcast_ref())
        .unwrap_or_else(|| panic!("column {name}"))
}

fn strings(lists: &ListArray, row: usize) -> Vec<String> {
    if lists.is_null(row) {
        return Vec::new();
    }
    let values = lists.value(row);
    let values = values.as_any().downcast_ref::<StringArray>().unwrap();
    (0..values.len())
        .map(|i| values.value(i).to_owned())
        .collect()
}

/// Builds the map as `list_entries_meta` does, from a single query's batches.
fn build_map(batches: &[RecordBatch]) -> HashMap<String, EntryMeta> {
    let mut map = HashMap::new();
    for batch in batches {
        let text = |name| column::<StringArray>(batch, name);
        let (ids, checksums, references) = (text("id"), text("checksum"), text("reference"));
        let (kinds, colors) = (text("kind"), text("color"));
        let unread = column::<BooleanArray>(batch, "is_unread");
        let items = column::<ListArray>(batch, "items");
        let tags = column::<ListArray>(batch, "tags");
        let vectors = batch.column_by_name("vector");
        let presence = batch
            .column_by_name("has_vector")
            .map(|_| column::<BooleanArray>(batch, "has_vector"));
        for i in 0..batch.num_rows() {
            let id = ids.value(i);
            map.insert(
                id.to_owned(),
                (
                    checksums.value(i).to_owned(),
                    references.value(i).to_owned(),
                    vectors.is_some_and(|v| !v.is_null(i)) || presence.is_some_and(|p| p.value(i)),
                    kinds.value(i).to_owned(),
                    strings(items, i),
                    unread.value(i),
                    colors.value(i).to_owned(),
                    strings(tags, i),
                ),
            );
        }
    }
    map
}

/// One digest for equal maps, whatever their order, so separate processes can compare them.
fn digest(map: &HashMap<String, EntryMeta>) -> u64 {
    map.iter().fold(0, |sum, row| {
        let mut hasher = DefaultHasher::new();
        row.hash(&mut hasher);
        sum.wrapping_add(hasher.finish())
    })
}

/// Row `i` of the fixture. In each hundred rows, one is a Feed or Topic and ten are
/// annotations, each on the article after it; one in fifty has no vector yet.
fn fixture_row(i: usize) -> EmbeddingEntry {
    let article_id = |i: usize| format!("{:016x}", (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let annotation_id = |i: usize| format!("00000000-0000-4000-8000-{i:012x}");
    let annotation = i.is_multiple_of(10);
    let kind = match i % 100 {
        99 if i % 200 == 99 => Kind::Feed,
        99 => Kind::Topic,
        _ if annotation => Kind::Annotation,
        _ => Kind::Entry,
    };
    let is_entry = kind == Kind::Entry;
    let mut state = i as u64 + 1;
    let mut random = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 40) as f32 / (1u64 << 24) as f32 - 0.5
    };
    EmbeddingEntry {
        id: if annotation {
            annotation_id(i)
        } else {
            article_id(i)
        },
        kind,
        source: format!("https://example.com/articles/2026/01/fixture-article-{i}"),
        title: format!("Fixture article number {i} with a typical title"),
        created_at: "2026-01-01T00:00:00Z".into(),
        published_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
        checksum: crate::embeddings::row::checksum("fixture", &i.to_string()),
        reference: if annotation {
            article_id(i + 1)
        } else {
            String::new()
        },
        color: if annotation || i % 10 == 3 {
            "blue".into()
        } else {
            String::new()
        },
        summary: format!("Summary {i}. {}", "A sentence from the article. ".repeat(8)),
        tags: match i % 10 {
            2 => vec![TAG_A.into()],
            4 => vec![TAG_A.into(), TAG_B.into()],
            _ => vec![],
        },
        topics: vec![],
        entities: if is_entry && i % 10 == 1 {
            vec![annotation_id(i - 1)]
        } else {
            vec![]
        },
        feeds: if is_entry {
            vec![article_id(99)]
        } else {
            vec![]
        },
        feed_details: None,
        imported_at: String::new(),
        has_comment: false,
        is_unread: is_entry && i.is_multiple_of(2),
        is_favorite: false,
        is_trashed: false,
        vector: (i % 50 != 7).then(|| (0..EMBEDDING_DIM).map(|_| random()).collect()),
    }
}

async fn build_fixture(dir: &Path, rows: usize) {
    const BATCH: usize = 16_384;
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir))
        .await
        .unwrap();
    for start in (0..rows).step_by(BATCH) {
        let batch = (start..(start + BATCH).min(rows)).map(fixture_row);
        db.create_batch(batch.collect()).await.unwrap();
    }
    db.compact().await.unwrap();
    db.create_missing_indexes().await.unwrap();
}

#[tokio::test]
async fn projected_metadata_equals_the_recovery_map() {
    let dir = tempfile::tempdir().unwrap();
    build_fixture(dir.path(), 1_000).await;
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let expected = db.list_entries_meta().await.unwrap();
    assert_eq!(expected.len(), 1_000);
    assert_eq!(expected.values().filter(|meta| !meta.2).count(), 20);
    for read in [Read::AllColumns, Read::Projected] {
        assert_eq!(build_map(&read.collect(&db).await), expected, "{read:?}");
    }
    let mut without_presence = expected;
    for meta in without_presence.values_mut() {
        meta.2 = false;
    }
    let read = Read::WithoutPresence;
    assert_eq!(build_map(&read.collect(&db).await), without_presence);
}

/// Recovery must embed a row whose vector was missing in the version it read, even when
/// another write commits between its two queries.
#[tokio::test]
async fn a_write_between_the_queries_does_not_change_the_recovery_map() {
    let dir = tempfile::tempdir().unwrap();
    build_fixture(dir.path(), 100).await;
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let expected = build_map(&Read::AllColumns.collect(&db).await);
    let id = |has_vector: bool| {
        let row = expected.iter().find(|(_, meta)| meta.2 == has_vector);
        row.unwrap().0.clone()
    };
    let (embedded, pending) = (id(true), id(false));

    let snapshot = super::rows::snapshot(&db.table).await.unwrap();
    let batches = EmbeddingsDb::meta_batches(&snapshot).await.unwrap();
    for (id, vector) in [
        (&embedded, None),
        (&pending, Some(vec![0.5; EMBEDDING_DIM as usize])),
    ] {
        let mut row = db.find_entry_by_id(id).await.unwrap().unwrap();
        row.vector = vector;
        db.upsert(row).await.unwrap();
    }
    let pending_ids = EmbeddingsDb::pending_ids(&snapshot).await.unwrap();
    assert_eq!(EmbeddingsDb::entries_meta(&batches, &pending_ids), expected);

    let after = db.list_entries_meta().await.unwrap();
    assert!(!after[&embedded].2);
    assert!(after[&pending].2);
}

/// A failed query is an error, never a map that is missing rows or vectors.
#[tokio::test]
async fn a_failed_query_returns_an_error() {
    let dir = tempfile::tempdir().unwrap();
    build_fixture(dir.path(), 100).await;
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let snapshot = super::rows::snapshot(&db.table).await.unwrap();
    std::fs::remove_dir_all(crate::library::index_path(&LibraryLocation::local(
        dir.path(),
    )))
    .unwrap();
    assert!(EmbeddingsDb::meta_batches(&snapshot).await.is_err());
    assert!(EmbeddingsDb::pending_ids(&snapshot).await.is_err());
    assert!(db.list_entries_meta().await.is_err());
}

#[cfg(target_os = "macos")]
mod measurement {
    use std::time::Instant;

    use super::*;

    #[derive(Clone, Copy)]
    struct Memory {
        /// The process's physical footprint, as Activity Monitor reports it.
        now: u64,
        /// The largest footprint since the process started.
        peak: u64,
    }

    impl Memory {
        fn read() -> Self {
            const RUSAGE_INFO_V4: i32 = 4;
            unsafe extern "C" {
                fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
            }
            // `struct rusage_info_v4`: a 16-byte UUID, then 35 `u64` fields.
            let mut info = [0u64; 37];
            let pid = std::process::id() as i32;
            // SAFETY: the buffer has the size and alignment of `struct rusage_info_v4`.
            let status = unsafe { proc_pid_rusage(pid, RUSAGE_INFO_V4, info.as_mut_ptr()) };
            assert_eq!(status, 0, "proc_pid_rusage");
            Self {
                now: info[9],
                peak: info[30],
            }
        }
    }

    fn mib(bytes: u64) -> f64 {
        bytes as f64 / (1024.0 * 1024.0)
    }

    /// One step, chosen by `XAGA_RECOVERY_META_STEP`. `build` writes the fixture to
    /// `XAGA_RECOVERY_META_DIR`. `all`, `projected` and `without-presence`
    /// measure one query on it, and `production` measures `list_entries_meta` itself.
    /// `pairs` times the reads that give the map in turn, `XAGA_RECOVERY_META_PAIRS` times.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "design-scale measurement; run each step in its own process"]
    async fn recovery_metadata_at_design_scale() {
        let setting = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
        let dir = std::path::PathBuf::from(setting("XAGA_RECOVERY_META_DIR"));
        let step = setting("XAGA_RECOVERY_META_STEP");
        if step == "build" {
            let rows = setting("XAGA_RECOVERY_META_ROWS").parse().unwrap();
            let started = Instant::now();
            build_fixture(&dir, rows).await;
            println!(
                "build rows={rows} seconds={:.1}",
                started.elapsed().as_secs_f64()
            );
            return;
        }

        let db = EmbeddingsDb::open_readonly(&LibraryLocation::local(&dir))
            .await
            .unwrap();
        let rows = db.count().await.unwrap();
        let start = Memory::read();
        if step == "production" {
            let started = Instant::now();
            let map = db.list_entries_meta().await.unwrap();
            let total = started.elapsed().as_secs_f64();
            let end = Memory::read();
            println!(
                "{step} rows={rows} total_s={total:.2} start_mib={:.0} peak_mib={:.0} end_mib={:.0} digest={:016x}",
                mib(start.now),
                mib(end.peak),
                mib(end.now),
                digest(&map)
            );
            return;
        }

        if step == "pairs" {
            let pairs: usize = setting("XAGA_RECOVERY_META_PAIRS").parse().unwrap();
            // One unmeasured read of each, so neither pays for a cold cache.
            let reads = [Some(Read::AllColumns), Some(Read::Projected), None];
            for read in reads {
                drop(match read {
                    Some(read) => build_map(&read.collect(&db).await),
                    None => db.list_entries_meta().await.unwrap(),
                });
            }
            for pair in 0..pairs {
                let mut order = reads;
                order.rotate_left(pair % reads.len());
                for read in order {
                    let started = Instant::now();
                    let map = match read {
                        Some(read) => build_map(&read.collect(&db).await),
                        None => db.list_entries_meta().await.unwrap(),
                    };
                    let total = started.elapsed().as_secs_f64() * 1000.0;
                    assert_eq!(map.len(), rows);
                    println!(
                        "pair={pair} read={} rows={rows} total_ms={total:.2}",
                        read.map_or("Production".into(), |read| format!("{read:?}"))
                    );
                }
            }
            return;
        }

        let read = match step.as_str() {
            "all" => Read::AllColumns,
            "projected" => Read::Projected,
            "without-presence" => Read::WithoutPresence,
            other => panic!("unknown step {other}"),
        };
        let started = Instant::now();
        let batches = read.collect(&db).await;
        let collect = started.elapsed().as_secs_f64();
        let collected = Memory::read();
        // Buffers shared between batches count once for each batch that holds them.
        let buffers: usize = batches.iter().map(|b| b.get_array_memory_size()).sum();
        let vectors: usize = batches
            .iter()
            .filter_map(|b| b.column_by_name("vector"))
            .map(|v| v.get_array_memory_size())
            .sum();
        let batch_count = batches.len();

        let started = Instant::now();
        let map = build_map(&batches);
        let build = started.elapsed().as_secs_f64();
        let overlapped = Memory::read();
        drop(batches);
        let dropped = Memory::read();
        println!(
            "{step} rows={rows} batches={batch_count} collect_s={collect:.2} map_s={build:.2} \
             buffers_mib={:.0} vector_buffers_mib={:.0} start_mib={:.0} collected_mib={:.0} \
             collect_peak_mib={:.0} overlap_mib={:.0} peak_mib={:.0} dropped_mib={:.0} \
             pending={} digest={:016x}",
            mib(buffers as u64),
            mib(vectors as u64),
            mib(start.now),
            mib(collected.now),
            mib(collected.peak),
            mib(overlapped.now),
            mib(overlapped.peak),
            mib(dropped.now),
            map.values().filter(|meta| !meta.2).count(),
            digest(&map)
        );
    }
}
