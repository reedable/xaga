//! Embedding status, Feed list and Topic list counts at the design target, beside the
//! queries that could replace them.
//!
//! One process builds the fixture and others measure it, so building it stays out of
//! the measured memory.

use std::future::Future;
use std::time::Instant;

use super::filter::{self, Filter};
use super::schema::EMBEDDING_DIM;
use super::*;
use crate::persistence::feeds::{FeedStateIds, discover_feeds, list_feeds_with_writer};
use crate::query::topics::{TopicCounts, topic_counts};

const TAG: &str = "46fa4a27-1ddf-448a-a5e6-95691a29c602";

/// How many rows the fixture has, and the collections they are divided among.
#[derive(Clone, Copy)]
struct Scale {
    rows: usize,
    feeds: usize,
    topics: usize,
    /// Bytes of article HTML each Atom entry carries.
    content: usize,
    /// Whether rows have vectors, which take most of the disk space and which only the
    /// embedding status reads.
    vectors: bool,
}

fn url(i: usize) -> String {
    format!("https://example.com/articles/2026/01/fixture-article-{i}")
}

fn article_id(i: usize) -> String {
    crate::util::url_hash12(&crate::util::normalize_url(&url(i)).unwrap())
}

fn feed_id(feed: usize) -> String {
    format!("feed{feed:08}")
}

fn topic_id(topic: usize) -> String {
    format!("topic{topic:07}")
}

/// Row `i`. In each ten rows, the first is an annotation on the second and the rest are
/// articles of one Feed. Of all rows, half are unread articles, 12% are Saved articles
/// and 1% are bookmarked. A tenth belong to one Topic each. 2% have no vector.
fn fixture_row(i: usize, scale: Scale) -> EmbeddingEntry {
    let annotation = i.is_multiple_of(10);
    let annotation_id = |i: usize| format!("00000000-0000-4000-8000-{i:012x}");
    let mut state = i as u64 + 1;
    let mut random = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 40) as f32 / (1u64 << 24) as f32 - 0.5
    };
    let list = |present: bool, id: String| if present { vec![id] } else { vec![] };
    EmbeddingEntry {
        id: if annotation {
            annotation_id(i)
        } else {
            article_id(i)
        },
        kind: if annotation {
            Kind::Annotation
        } else {
            Kind::Entry
        },
        source: url(i),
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
        color: if annotation || i % 100 == 3 {
            "blue".into()
        } else {
            String::new()
        },
        summary: format!("Summary {i}. {}", "A sentence from the article. ".repeat(8)),
        tags: list(i % 100 == 13, TAG.into()),
        topics: list(
            (i / 10).is_multiple_of(10),
            topic_id(i / 100 % scale.topics),
        ),
        entities: if i % 10 == 1 {
            vec![annotation_id(i - 1)]
        } else {
            vec![]
        },
        feeds: list(!annotation, feed_id(i / 10 % scale.feeds)),
        is_unread: i % 2 == 1,
        is_favorite: false,
        is_trashed: false,
        vector: (scale.vectors && i % 50 != 7)
            .then(|| (0..EMBEDDING_DIM).map(|_| random()).collect()),
    }
}

fn feed_xml(feed: usize, scale: Scale) -> String {
    use std::fmt::Write;
    let id = feed_id(feed);
    let body = "Text of the article. ".repeat(scale.content / 21);
    let mut xml = format!(
        r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:xaga="urn:xaga:atom"><id>urn:{id}</id><xaga:id>{id}</xaga:id><title>Feed {feed}</title><updated>2026-01-01T00:00:00Z</updated><link rel="self" href="https://example.com/{id}"/>"#
    );
    for decade in (feed..scale.rows.div_ceil(10)).step_by(scale.feeds) {
        for i in (decade * 10 + 1..decade * 10 + 10).filter(|i| *i < scale.rows) {
            let link = url(i);
            write!(
                xml,
                r#"<entry><id>{link}</id><title>Fixture article number {i}</title><updated>2026-01-01T00:00:00Z</updated><link rel="alternate" href="{link}"/><summary>A sentence from the article.</summary>"#
            )
            .unwrap();
            if !body.is_empty() {
                write!(xml, r#"<content type="html">{body}</content>"#).unwrap();
            }
            xml.push_str("</entry>");
        }
    }
    xml.push_str("</feed>");
    xml
}

async fn build_fixture(dir: &Path, scale: Scale) {
    const BATCH: usize = 100_000;
    std::fs::create_dir_all(crate::library::feeds_dir(dir)).unwrap();
    for feed in 0..scale.feeds {
        let path = crate::library::feed_path(dir, &feed_id(feed));
        std::fs::write(path, feed_xml(feed, scale)).unwrap();
    }
    let db = EmbeddingsDb::open(dir).await.unwrap();
    for start in (0..scale.rows).step_by(BATCH) {
        let batch = (start..(start + BATCH).min(scale.rows)).map(|i| fixture_row(i, scale));
        db.add_batch(batch.collect()).await.unwrap();
    }
    db.ensure_indexes().await.unwrap();
}

/// Counts the rows matching `matching` for each ID in the list `column`, in one pass
/// over only the columns the counts need.
async fn count_by(
    db: &EmbeddingsDb,
    column: &str,
    matching: Filter,
) -> HashMap<String, TopicCounts> {
    let mut batches = db
        .table
        .query()
        .select(Select::columns(&[column, "is_unread", "is_saved"]))
        .only_if_expr(db.visible(matching, None).into_expr())
        .execute()
        .await
        .unwrap();
    let mut counts = HashMap::<String, TopicCounts>::new();
    while let Some(batch) = batches.try_next().await.unwrap() {
        let flags = |name: &str| {
            let column = batch.column_by_name(name).unwrap();
            column.as_any().downcast_ref::<BooleanArray>().unwrap()
        };
        let (unread, saved) = (flags("is_unread"), flags("is_saved"));
        let lists = batch.column_by_name(column).unwrap();
        let lists = lists.as_any().downcast_ref::<ListArray>().unwrap();
        for row in 0..batch.num_rows() {
            let ids = lists.value(row);
            for id in ids
                .as_any()
                .downcast_ref::<StringArray>()
                .unwrap()
                .iter()
                .flatten()
            {
                if !counts.contains_key(id) {
                    counts.insert(id.to_owned(), TopicCounts::default());
                }
                let count = counts.get_mut(id).unwrap();
                count.entry_count += 1;
                count.unread_count += usize::from(unread.value(row));
                count.saved_count += usize::from(saved.value(row));
            }
        }
    }
    counts
}

/// The unread and Saved counts of every Feed, from the Feed IDs each row records.
async fn feed_counts(db: &EmbeddingsDb) -> HashMap<String, TopicCounts> {
    let matching = filter::is_unread(true).or(db.saved(Some(Kind::Entry)));
    count_by(db, "feeds", filter::kind(Kind::Entry).and(matching)).await
}

/// The same counts, reading every row in order instead of fetching the matching rows
/// that the state indexes find.
async fn scanned_feed_counts(db: &EmbeddingsDb) -> HashMap<String, TopicCounts> {
    let columns = ["kind", "is_trashed", "feeds", "is_unread", "is_saved"];
    let query = db.table.query().select(Select::columns(&columns));
    let mut batches = query.execute().await.unwrap();
    let mut counts = HashMap::<String, TopicCounts>::new();
    while let Some(batch) = batches.try_next().await.unwrap() {
        let flags = |name: &str| {
            let column = batch.column_by_name(name).unwrap();
            column.as_any().downcast_ref::<BooleanArray>().unwrap()
        };
        let (trashed, unread, saved) = (flags("is_trashed"), flags("is_unread"), flags("is_saved"));
        let kinds = batch.column_by_name("kind").unwrap();
        let kinds = kinds.as_any().downcast_ref::<StringArray>().unwrap();
        let lists = batch.column_by_name("feeds").unwrap();
        let lists = lists.as_any().downcast_ref::<ListArray>().unwrap();
        for row in 0..batch.num_rows() {
            let counted = unread.value(row) || saved.value(row);
            if !counted || trashed.value(row) || kinds.value(row) != Kind::Entry.as_str() {
                continue;
            }
            let ids = lists.value(row);
            let ids = ids.as_any().downcast_ref::<StringArray>().unwrap();
            for id in ids.iter().flatten() {
                if !counts.contains_key(id) {
                    counts.insert(id.to_owned(), TopicCounts::default());
                }
                let count = counts.get_mut(id).unwrap();
                count.entry_count += 1;
                count.unread_count += usize::from(unread.value(row));
                count.saved_count += usize::from(saved.value(row));
            }
        }
    }
    counts
}

async fn narrow_topic_counts(db: &EmbeddingsDb) -> HashMap<String, TopicCounts> {
    let kinds = filter::kind_in(&[Kind::Entry, Kind::Annotation]);
    count_by(db, "topics", kinds.and(filter::in_some_topic())).await
}

async fn state_ids(db: &EmbeddingsDb) -> FeedStateIds {
    let (unread, saved) = tokio::try_join!(db.unread_ids(), db.saved_ids()).unwrap();
    FeedStateIds {
        unread,
        saved,
        unknown: false,
    }
}

async fn count(db: &EmbeddingsDb, matching: Filter) -> usize {
    rows::count(&db.table, Some(db.visible(matching, None)))
        .await
        .unwrap()
}

#[tokio::test]
async fn counts_from_row_membership_equal_the_listed_counts() {
    let dir = tempfile::tempdir().unwrap();
    let scale = Scale {
        rows: 2_000,
        feeds: 7,
        topics: 3,
        content: 0,
        vectors: true,
    };
    build_fixture(dir.path(), scale).await;
    let db = EmbeddingsDb::open_readonly(dir.path()).await.unwrap();

    let feeds = list_feeds_with_writer(dir.path(), &state_ids(&db).await, None)
        .await
        .unwrap();
    assert_eq!(feeds.len(), scale.feeds);
    let counts = feed_counts(&db).await;
    assert_eq!(scanned_feed_counts(&db).await, counts);
    for feed in &feeds {
        assert!(feed.unread_count > 0 && feed.saved_count > 0);
        assert_eq!(counts[&feed.id].unread_count, feed.unread_count);
        assert_eq!(counts[&feed.id].saved_count, feed.saved_count);
    }

    let topics = topic_counts(&db).await.unwrap();
    assert_eq!(topics.len(), scale.topics);
    assert_eq!(narrow_topic_counts(&db).await, topics);
}

/// Runs `read` for each round and prints every time in milliseconds, with the size of
/// the last result.
async fn time<F: Future<Output = usize>>(label: &str, rounds: usize, mut read: impl FnMut() -> F) {
    let mut times = Vec::new();
    let mut size = 0;
    for _ in 0..rounds {
        let started = Instant::now();
        size = read().await;
        times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let all: Vec<_> = times.iter().map(|ms| format!("{ms:.1}")).collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{label} size={size} median_ms={:.1} all_ms={}",
        times[rounds / 2],
        all.join(",")
    );
}

/// One step, chosen by `XAGA_COUNT_STEP`. `build` writes the fixture to `XAGA_COUNT_DIR`;
/// each other step measures one read of it, `XAGA_COUNT_ROUNDS` times.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "design-scale measurement; run each step in its own process"]
async fn collection_counts_at_design_scale() {
    let setting = |name: &str, default: usize| {
        std::env::var(name).map_or(default, |value| value.parse().unwrap())
    };
    let dir = std::path::PathBuf::from(std::env::var("XAGA_COUNT_DIR").expect("XAGA_COUNT_DIR"));
    let dir = dir.as_path();
    let step = std::env::var("XAGA_COUNT_STEP").expect("XAGA_COUNT_STEP");
    let rounds = setting("XAGA_COUNT_ROUNDS", 5);
    let scale = Scale {
        rows: setting("XAGA_COUNT_ROWS", 2_000_000),
        feeds: setting("XAGA_COUNT_FEEDS", 1_000),
        topics: setting("XAGA_COUNT_TOPICS", 170),
        content: setting("XAGA_COUNT_CONTENT", 0),
        vectors: setting("XAGA_COUNT_VECTORS", 1) != 0,
    };
    // The time each app read spends moving its handle to the latest version, without and
    // with a version that another connection committed since the previous read.
    if step == "refresh" {
        let reader = EmbeddingsDb::open_readonly(dir).await.unwrap();
        let other = EmbeddingsDb::open_readonly(dir).await.unwrap();
        for changed in [false, true] {
            let mut times = Vec::new();
            for round in 0..rounds {
                if changed {
                    let row = article_id(round * 10 + 1);
                    other.set_article_trash(&row, round % 2 == 0).await.unwrap();
                }
                let started = Instant::now();
                reader.reload().await.unwrap();
                times.push(started.elapsed().as_secs_f64() * 1000.0);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "refresh changed={changed} rounds={rounds} median_ms={:.3} max_ms={:.3}",
                times[rounds / 2],
                times[rounds - 1]
            );
        }
        return;
    }
    if step == "build" {
        let started = Instant::now();
        build_fixture(dir, scale).await;
        println!("build seconds={:.1}", started.elapsed().as_secs_f64());
        return;
    }

    let db = EmbeddingsDb::open_readonly(dir).await.unwrap();
    let db = &db;
    // How many Feeds or Topics the per-collection queries count.
    let per_collection = setting("XAGA_COUNT_COLLECTIONS", 20);
    let label = step.as_str();
    match label {
        // Opening alone, as the memory baseline.
        "open" => time(label, 1, || async { db.count().await.unwrap() }).await,
        "status" => {
            time(label, rounds, || async {
                let status = db.get_embedding_status().await.unwrap();
                status.iter().map(|kind| kind.embedded).sum()
            })
            .await
        }
        "status-totals" => {
            time(label, rounds, || async {
                let mut total = 0;
                for kind in [Kind::Entry, Kind::Annotation, Kind::Topic, Kind::Feed] {
                    total += rows::count(&db.table, Some(filter::kind(kind)))
                        .await
                        .unwrap();
                }
                total
            })
            .await
        }
        "unread-ids" => {
            time(label, rounds, || async {
                db.unread_ids().await.unwrap().len()
            })
            .await
        }
        "saved-ids" => {
            time(label, rounds, || async {
                db.saved_ids().await.unwrap().len()
            })
            .await
        }
        "bookmarked-ids" => {
            time(label, rounds, || async {
                db.get_bookmarked_ids().await.unwrap().len()
            })
            .await
        }
        // The same rows counted without reading their IDs.
        "unread-count" => {
            time(label, rounds, || {
                count(db, filter::kind(Kind::Entry).and(filter::is_unread(true)))
            })
            .await
        }
        "state-ids" => {
            time(label, rounds, || async {
                let ids = state_ids(db).await;
                ids.unread.len() + ids.saved.len()
            })
            .await
        }
        // Reading and parsing every Feed file, without counting.
        "feed-files" => {
            time(label, rounds, || async {
                let found = discover_feeds(dir, None, false, None, "Feed discovery").await;
                found.unwrap().0.len()
            })
            .await
        }
        "feed-list" => {
            time(label, rounds, || async {
                let ids = state_ids(db).await;
                let feeds = list_feeds_with_writer(dir, &ids, None).await.unwrap();
                feeds.iter().map(|feed| feed.unread_count).sum()
            })
            .await
        }
        "feed-row-counts" => {
            time(label, rounds, || async {
                feed_counts(db)
                    .await
                    .values()
                    .map(|feed| feed.unread_count)
                    .sum()
            })
            .await
        }
        "feed-scan-counts" => {
            time(label, rounds, || async {
                let counts = scanned_feed_counts(db).await;
                counts.values().map(|feed| feed.unread_count).sum()
            })
            .await
        }
        "feed-queries" => {
            time(label, rounds, || async {
                let mut total = 0;
                for feed in 0..per_collection {
                    let entries = filter::kind(Kind::Entry).and(filter::in_feed(&feed_id(feed)));
                    total += count(db, entries.clone().and(filter::is_unread(true))).await;
                    count(db, entries.and(db.saved(Some(Kind::Entry)))).await;
                }
                total
            })
            .await
        }
        "topic-counts" => {
            time(label, rounds, || async {
                let counts = topic_counts(db).await.unwrap();
                counts.values().map(|topic| topic.entry_count).sum()
            })
            .await
        }
        "topic-row-counts" => {
            time(label, rounds, || async {
                let counts = narrow_topic_counts(db).await;
                counts.values().map(|topic| topic.entry_count).sum()
            })
            .await
        }
        "topic-queries" => {
            time(label, rounds, || async {
                let mut total = 0;
                for topic in 0..per_collection {
                    let members = filter::in_topic(&topic_id(topic));
                    total += count(db, members.clone()).await;
                    count(db, members.clone().and(filter::is_unread(true))).await;
                    count(db, members.and(db.saved(None))).await;
                }
                total
            })
            .await
        }
        other => panic!("unknown step {other}"),
    }
}
