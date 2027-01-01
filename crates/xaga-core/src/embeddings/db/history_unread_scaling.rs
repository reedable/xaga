//! Ways to find the visited articles that are unread, at the design target, and the
//! cost of listing them in a History Collection.
//!
//! One process builds the fixture and others measure it, so that building it stays out
//! of the measured memory. No column records visits, so the fixture marks visited
//! articles as favorites and `Way::Column` reads that column in its place.

use crate::library::LibraryLocation;
use std::path::PathBuf;
use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
use futures::StreamExt;

use super::filter::{self, Filter};
use super::*;
use crate::library::reading_history::{HistoryPeriod, count_entries, list_entries};
use crate::query::history::{count_unread, list_unread_ids};
use crate::types::EntityFilter;

const AS_OF: &str = "2026-12-25T12:00:00Z";
/// Visited articles that are unread. Opening an article marks it read, so they are few.
const UNREAD_VISITED: usize = 50;
const PERIODS: [HistoryPeriod; 4] = [
    HistoryPeriod::Today,
    HistoryPeriod::LastSevenDays,
    HistoryPeriod::LastThirtyDays,
    HistoryPeriod::YearToDate,
];

#[derive(Clone, Copy)]
struct Scale {
    rows: usize,
    /// Articles visited, evenly spaced among the rows.
    visited: usize,
    /// Unread articles that were never visited, for each 20 rows: 0 to 19.
    unread_in_20: usize,
}

#[derive(Clone, Copy, Debug)]
enum Way {
    /// Load every unread ID, as the Feed list does.
    UnreadIds,
    /// Read every unread ID in batches, and keep only the visited ones, as Xaga does.
    UnreadStream,
    /// Look up the visited articles, `batch` IDs in a query, `parallel` queries at once.
    Lookup { batch: usize, parallel: usize },
    /// Query a column that records whether an article was visited.
    Column,
}

fn article_id(row: usize) -> String {
    crate::util::url_hash12(&format!("https://example.org/{row}"))
}

impl Scale {
    fn visited_rows(self) -> impl Iterator<Item = usize> {
        (0..self.rows).step_by(self.rows / self.visited)
    }

    fn is_visited(self, row: usize) -> bool {
        row.is_multiple_of(self.rows / self.visited)
    }

    fn is_unread(self, row: usize) -> bool {
        if row.is_multiple_of(20) {
            row.is_multiple_of(self.rows / UNREAD_VISITED)
        } else {
            row % 20 <= self.unread_in_20
        }
    }

    fn row(self, row: usize) -> EmbeddingEntry {
        EmbeddingEntry {
            id: article_id(row),
            kind: Kind::Entry,
            source: format!("https://example.org/{row}"),
            title: format!("Fixture article number {row} with a typical title"),
            created_at: "2026-01-01T00:00:00Z".into(),
            published_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
            checksum: row.to_string(),
            reference: String::new(),
            color: String::new(),
            summary: "A sentence from the article. ".repeat(8),
            tags: vec![],
            topics: vec![],
            entities: vec![],
            feeds: vec![],
            is_unread: self.is_unread(row),
            is_favorite: self.is_visited(row),
            is_trashed: false,
            vector: None,
            feed_details: None,
            imported_at: String::new(),
            has_comment: false,
        }
    }
}

async fn build_index(dir: &Path, scale: Scale) {
    const BATCH: usize = 50_000;
    std::fs::create_dir_all(dir).unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir))
        .await
        .unwrap();
    for start in (0..scale.rows).step_by(BATCH) {
        let rows = start..(start + BATCH).min(scale.rows);
        db.create_batch(rows.map(|row| scale.row(row)).collect())
            .await
            .unwrap();
    }
    db.create_missing_indexes().await.unwrap();
}

/// Writes the visited articles' files and three visits to each, over the last 300 days.
fn build_history(library: &Path, scale: Scale) {
    use std::fmt::Write;
    let as_of: DateTime<Utc> = AS_OF.parse().unwrap();
    let body = "A sentence from the article. ".repeat(140);
    let mut visits = Vec::new();
    for (index, row) in scale.visited_rows().enumerate() {
        let id = article_id(row);
        let path = crate::library::entry_path(library, &id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            format!(
                "---\nsource: https://example.org/{row}\ntitle: Article {row}\nis_unread: {}\n---\n\n{body}\n",
                scale.is_unread(row)
            ),
        )
        .unwrap();
        // The prime scatters neighboring articles over the days.
        let day = (index * 7919 % 300) as i64;
        for visit in 0..3 {
            let time = as_of - Duration::days((day + visit * 10) % 300) - Duration::minutes(5);
            visits.push((time.timestamp_micros(), id.clone()));
        }
    }
    visits.sort_unstable();
    let mut file = String::from("xaga-history");
    for (time, id) in visits {
        write!(file, "\n{time} {id} R").unwrap();
    }
    let dir = library.join("metadata").join("reading-history");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("visits.log"), file).unwrap();
}

/// The IDs of the visited articles that are unread. `Way::UnreadIds` also returns
/// unread articles that were not visited; the counts leave them out.
async fn find(db: &EmbeddingsDb, way: Way, visited: &HashSet<String>) -> HashSet<String> {
    let unread = |matching: Filter| {
        let state = filter::kind(Kind::Entry).and(filter::is_unread(true));
        db.visible(state.and(matching), None)
    };
    match way {
        Way::UnreadIds => db.unread_ids().await.unwrap(),
        Way::UnreadStream => db
            .unread_ids_where(|id| visited.contains(id))
            .await
            .unwrap(),
        Way::Lookup { batch, parallel } => {
            let ids: Vec<String> = visited.iter().cloned().collect();
            let queries: Vec<_> = ids
                .chunks(batch)
                .map(|ids| db.scan_ids(unread(filter::id_in(ids))))
                .collect();
            let mut results = futures::stream::iter(queries).buffer_unordered(parallel);
            let mut found = HashSet::new();
            while let Some(ids) = results.next().await {
                found.extend(ids.unwrap());
            }
            found
        }
        Way::Column => db
            .scan_ids(unread(filter::is_favorite(true)))
            .await
            .unwrap(),
    }
}

async fn list(library: &Path, period: HistoryPeriod, among: Option<HashSet<String>>) -> usize {
    list_entries(
        library,
        period,
        AS_OF,
        EntityFilter::Unread,
        String::new(),
        among,
    )
    .await
    .unwrap()
    .len()
}

fn visited_ids(scale: Scale) -> HashSet<String> {
    scale.visited_rows().map(article_id).collect()
}

#[tokio::test]
async fn every_way_counts_the_articles_that_the_unread_list_shows() {
    let dir = tempfile::tempdir().unwrap();
    let scale = Scale {
        rows: 10_000,
        visited: 500,
        unread_in_20: 10,
    };
    build_index(dir.path(), scale).await;
    build_history(dir.path(), scale);
    let db = EmbeddingsDb::open_readonly(&LibraryLocation::local(dir.path()))
        .await
        .unwrap();
    let visited = visited_ids(scale);

    let mut listed = Vec::new();
    for period in PERIODS {
        listed.push(list(dir.path(), period, None).await);
    }
    assert_eq!(listed[3], UNREAD_VISITED);
    let counts = count_unread(dir.path(), &db, PERIODS.to_vec(), AS_OF).await;
    assert_eq!(counts.unwrap(), listed);
    for way in [
        Way::UnreadIds,
        Way::UnreadStream,
        Way::Lookup {
            batch: 64,
            parallel: 4,
        },
        Way::Column,
    ] {
        let found = find(&db, way, &visited).await;
        let counts = count_entries(dir.path(), PERIODS.to_vec(), AS_OF, Some(&found))
            .await
            .unwrap();
        assert_eq!(counts, listed, "{way:?}");
        for (period, count) in PERIODS.into_iter().zip(counts) {
            assert_eq!(list(dir.path(), period, Some(found.clone())).await, count);
        }
    }
}

fn print_times(label: &str, mut times: Vec<f64>) {
    let all: Vec<_> = times.iter().map(|ms| format!("{ms:.1}")).collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{label} median_ms={:.1} all_ms={}",
        times[times.len() / 2],
        all.join(",")
    );
}

/// One step, chosen by `XAGA_HISTORY_UNREAD_STEP`, on the fixture in
/// `XAGA_HISTORY_UNREAD_DIR`. `build-index` and `build-history` write it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "design-scale measurement; run each step in its own process"]
async fn history_unread_at_design_scale() {
    let setting = |name: &str, default: usize| {
        std::env::var(format!("XAGA_HISTORY_UNREAD_{name}"))
            .map_or(default, |value| value.parse().unwrap())
    };
    let text = |name: &str| std::env::var(format!("XAGA_HISTORY_UNREAD_{name}")).unwrap();
    let dir = PathBuf::from(text("DIR"));
    let step = text("STEP");
    let rounds = setting("ROUNDS", 5);
    let scale = Scale {
        rows: setting("ROWS", 2_000_000),
        visited: setting("VISITED", 100_000),
        unread_in_20: setting("IN_20", 10),
    };
    let index = dir.join(format!("index-{}", scale.unread_in_20));
    let library = dir.join(format!("history-{}", scale.visited));
    let label = format!(
        "{step} visited={} unread={}",
        scale.visited,
        scale.rows / 20 * scale.unread_in_20 + UNREAD_VISITED
    );
    let way = match step.as_str() {
        "build-index" => return build_index(&index, scale).await,
        "build-history" => return build_history(&library, scale),
        "ids" => Some(Way::UnreadIds),
        "stream" => Some(Way::UnreadStream),
        "lookup" => Some(Way::Lookup {
            batch: setting("BATCH", 1024),
            parallel: setting("PARALLEL", 1),
        }),
        "column" => Some(Way::Column),
        _ => None,
    };
    let visited = visited_ids(scale);
    let mut times = Vec::new();
    if let Some(way) = way {
        let db = EmbeddingsDb::open_readonly(&LibraryLocation::local(&index))
            .await
            .unwrap();
        for _ in 0..rounds {
            let started = Instant::now();
            let found = find(&db, way, &visited).await;
            times.push(started.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(found.intersection(&visited).count(), UNREAD_VISITED);
        }
        return print_times(&format!("{label} way={way:?}"), times);
    }
    let unread: HashSet<String> = scale
        .visited_rows()
        .filter(|row| scale.is_unread(*row))
        .map(article_id)
        .collect();
    match step.as_str() {
        // What every way adds, and all that a copy kept in memory costs a request.
        "count" => {
            for _ in 0..rounds {
                let started = Instant::now();
                let counts = count_entries(&library, PERIODS.to_vec(), AS_OF, Some(&unread))
                    .await
                    .unwrap();
                times.push(started.elapsed().as_secs_f64() * 1000.0);
                assert_eq!(counts[3], UNREAD_VISITED);
            }
            print_times(&label, times);
        }
        "list" | "list-among" => {
            for period in [HistoryPeriod::LastThirtyDays, HistoryPeriod::YearToDate] {
                let mut times = Vec::new();
                for _ in 0..rounds {
                    let among = (step == "list-among").then(|| unread.clone());
                    let started = Instant::now();
                    list(&library, period, among).await;
                    times.push(started.elapsed().as_secs_f64() * 1000.0);
                }
                print_times(&format!("{label} period={period:?}"), times);
            }
        }
        // What the sidebar requests under Unread.
        "count-unread" => {
            let db = EmbeddingsDb::open_readonly(&LibraryLocation::local(&index))
                .await
                .unwrap();
            for _ in 0..rounds {
                let started = Instant::now();
                let counts = count_unread(&library, &db, PERIODS.to_vec(), AS_OF)
                    .await
                    .unwrap();
                times.push(started.elapsed().as_secs_f64() * 1000.0);
                assert_eq!(counts[3], UNREAD_VISITED);
            }
            print_times(&label, times);
        }
        // Opening a period under Unread, with the query for its unread articles.
        "list-unread" => {
            let db = EmbeddingsDb::open_readonly(&LibraryLocation::local(&index))
                .await
                .unwrap();
            for period in [HistoryPeriod::LastThirtyDays, HistoryPeriod::YearToDate] {
                let mut times = Vec::new();
                for _ in 0..rounds {
                    let started = Instant::now();
                    let ids = list_unread_ids(&library, &db, period, AS_OF).await.unwrap();
                    let expected = ids.len();
                    let listed = list(&library, period, Some(ids)).await;
                    times.push(started.elapsed().as_secs_f64() * 1000.0);
                    assert_eq!(listed, expected);
                }
                print_times(&format!("{label} period={period:?}"), times);
            }
        }
        // Keeping a visited column: one visit, then Clear History, then a rebuild.
        "column-writes" => {
            let db = EmbeddingsDb::open(&LibraryLocation::local(&index))
                .await
                .unwrap();
            let set = async |rows: Filter, value| {
                let update = rows::RowUpdate {
                    is_favorite: Some(value),
                    ..Default::default()
                };
                let started = Instant::now();
                db.update_rows(rows, &update).await.unwrap();
                started.elapsed().as_secs_f64() * 1000.0
            };
            for row in 0..rounds {
                times.push(set(filter::id(&article_id(row * 20 + 1)), true).await);
            }
            print_times(&format!("{label} change=visit"), times);
            let cleared = set(filter::is_favorite(true), false).await;
            print_times(&format!("{label} change=clear"), vec![cleared]);
            let ids: Vec<String> = visited.into_iter().collect();
            let started = Instant::now();
            for ids in ids.chunks(1024) {
                set(filter::id_in(ids), true).await;
            }
            let filled = started.elapsed().as_secs_f64() * 1000.0;
            print_times(&format!("{label} change=fill"), vec![filled]);
        }
        other => panic!("unknown step {other}"),
    }
}
