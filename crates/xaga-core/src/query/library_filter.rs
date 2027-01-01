//! The library filter: Tags and words that decide which items every Collection lists.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::embeddings::{EmbeddingsDb, EntityCriteria, ItemRow};
use crate::library::reading_history::{self, HistoryPeriod};
use crate::library_writer::LibraryWriter;
use crate::persistence::feeds::{self, FeedStateIds};
use crate::query::folders;
use crate::tags::Tags;
use crate::types::{EntityFilter, Kind};

/// The Tags and words the user set. An item must carry every Tag and contain the words.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFilter {
    pub tag_ids: Vec<String>,
    pub text: String,
}

/// Whether the title, URL, or summary contains `lowercase_text`, ignoring case.
pub(crate) fn matches_text(
    title: &str,
    url: Option<&str>,
    summary: Option<&str>,
    lowercase_text: &str,
) -> bool {
    let contains = |value: &str| value.to_lowercase().contains(lowercase_text);
    lowercase_text.is_empty()
        || contains(title)
        || url.is_some_and(contains)
        || summary.is_some_and(contains)
}

/// One Entry or annotation that passes a [`LibraryFilter`].
pub(crate) struct Match {
    pub(crate) kind: Kind,
    pub(crate) id: String,
    url: String,
    tag_ids: Vec<String>,
    /// The Feeds whose `.atom` lists the item; `None` until the index has them.
    feed_ids: Option<Vec<String>>,
    /// The Topics the item belongs to.
    topic_ids: Vec<String>,
    color: String,
    is_unread: bool,
    is_saved: bool,
}

impl Match {
    fn item(&self) -> ItemRow<'_> {
        fn borrowed(ids: &[String]) -> Vec<&str> {
            ids.iter().map(String::as_str).collect()
        }
        ItemRow {
            kind: self.kind,
            id: &self.id,
            url: &self.url,
            hostname: Default::default(),
            color: &self.color,
            is_unread: self.is_unread,
            tag_ids: borrowed(&self.tag_ids),
            feed_ids: self.feed_ids.as_deref().map(borrowed),
            topic_ids: borrowed(&self.topic_ids),
        }
    }

    fn passes(&self, state: EntityFilter) -> bool {
        match state {
            EntityFilter::All => true,
            EntityFilter::Unread => self.kind == Kind::Entry && self.is_unread,
            EntityFilter::Saved | EntityFilter::Bookmarked => self.is_saved,
        }
    }
}

/// The query that `filter` sets, which each Collection's query extends. `None`
/// when a chosen Tag cannot be used, so nothing can match.
async fn context(
    library_dir: &Path,
    filter: &LibraryFilter,
) -> std::io::Result<Option<EntityCriteria>> {
    let mut criteria = EntityCriteria {
        text: filter.text.trim().to_lowercase(),
        ..EntityCriteria::default()
    };
    if filter.tag_ids.is_empty() {
        return Ok(Some(criteria));
    }
    let visible = Tags::read(library_dir)
        .await
        .map_err(std::io::Error::other)?
        .snapshot();
    let Ok(selection) = visible.select(&filter.tag_ids) else {
        return Ok(None);
    };
    criteria.tag_groups = selection.groups;
    Ok(Some(criteria))
}

/// Every Entry and annotation outside Trash that matches `context`.
async fn list_matches(
    db: &EmbeddingsDb,
    context: Option<&EntityCriteria>,
) -> std::io::Result<Vec<Match>> {
    let Some(context) = context else {
        return Ok(Vec::new());
    };
    let rows = db
        .list_embedded_matching(context)
        .await
        .map_err(std::io::Error::other)?;
    Ok(rows
        .into_iter()
        .map(
            |crate::embeddings::IndexedRow {
                 row,
                 feed_ids,
                 topic_ids,
             }| {
                let reference = (row.kind == Kind::Annotation).then_some(row.reference);
                Match {
                    is_saved: crate::saved::embedded_is_saved(
                        row.kind,
                        &row.entry,
                        reference.as_deref().unwrap_or_default(),
                    ),
                    kind: row.kind,
                    tag_ids: row
                        .entry
                        .tag_ids
                        .as_deref()
                        .map(<[String]>::to_vec)
                        .unwrap_or_default(),
                    feed_ids,
                    topic_ids,
                    color: row.entry.color.unwrap_or_default(),
                    is_unread: row.entry.is_unread,
                    id: row.entry.id,
                    url: row.entry.url,
                }
            },
        )
        .collect())
}

/// The IDs of the matching articles, for lists that page through their own files.
pub async fn list_matching_entry_ids(
    library_dir: &Path,
    db: &EmbeddingsDb,
    filter: &LibraryFilter,
) -> std::io::Result<HashSet<String>> {
    let context = context(library_dir, filter).await?;
    Ok(list_matches(db, context.as_ref())
        .await?
        .into_iter()
        .filter(|item| item.kind == Kind::Entry)
        .map(|item| item.id)
        .collect())
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionMatches {
    pub id: String,
    pub count: usize,
}

/// What passes a [`LibraryFilter`], and how many of those items each Collection lists.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LibraryMatches {
    /// The ID of every matching item, whatever its read or Saved state.
    pub ids: Vec<String>,
    pub all: usize,
    pub feeds: Vec<CollectionMatches>,
    pub sites: Vec<CollectionMatches>,
    pub topics: Vec<CollectionMatches>,
    pub tags: Vec<CollectionMatches>,
    pub smart_folders: Vec<CollectionMatches>,
    /// The folders in Favorites. Each counts an item once.
    pub folders: Vec<CollectionMatches>,
    /// In the order of the requested periods.
    pub history: Vec<usize>,
}

fn collection_matches(counts: HashMap<String, usize>) -> Vec<CollectionMatches> {
    counts
        .into_iter()
        .map(|(id, count)| CollectionMatches { id, count })
        .collect()
}

/// The time since `mark`, which moves to now.
fn lap(mark: &mut Instant) -> Duration {
    let now = Instant::now();
    now.duration_since(std::mem::replace(mark, now))
}

/// Matches `filter` once and counts it against every Collection. `state` is the
/// All, Unread, or Saved choice, which limits the numbers but not `keys`.
pub async fn match_library(
    library_dir: &Path,
    db: &EmbeddingsDb,
    filter: &LibraryFilter,
    state: EntityFilter,
    periods: Vec<HistoryPeriod>,
    as_of: &str,
    writer: Option<&LibraryWriter>,
) -> std::io::Result<LibraryMatches> {
    let started = Instant::now();
    let mut mark = started;
    let context = context(library_dir, filter).await?;
    let matches = list_matches(db, context.as_ref()).await?;
    let matching_time = lap(&mut mark);
    let ids = matches.iter().map(|item| item.id.clone()).collect();
    let passing: Vec<&Match> = matches.iter().filter(|item| item.passes(state)).collect();
    let passing_ids: HashSet<&str> = passing.iter().map(|item| item.id.as_str()).collect();
    let entry_ids: HashSet<String> = passing
        .iter()
        .filter(|item| item.kind == Kind::Entry)
        .map(|item| item.id.clone())
        .collect();

    let mut sites: HashMap<String, usize> = HashMap::new();
    for item in passing.iter().filter(|item| item.kind == Kind::Entry) {
        if let Some(hostname) = crate::site::normalize_site_hostname(&item.url) {
            *sites.entry(hostname.to_string()).or_default() += 1;
        }
    }

    let merged = Tags::read(library_dir)
        .await
        .map_err(std::io::Error::other)?
        .snapshot()
        .survivors();
    let mut tags: HashMap<String, usize> = HashMap::new();
    for item in &passing {
        let ids: HashSet<&String> = item
            .tag_ids
            .iter()
            .map(|id| merged.get(id).unwrap_or(id))
            .collect();
        for id in ids {
            *tags.entry(id.clone()).or_default() += 1;
        }
    }

    let site_tag_time = lap(&mut mark);

    // Each article row records the Feeds that list it, so Feeds count like Tags.
    // Until recovery has filled that in, the Feed files are read instead.
    let entries = || passing.iter().filter(|item| item.kind == Kind::Entry);
    let indexed = entries().all(|item| item.feed_ids.is_some());
    let feeds = if indexed {
        let mut feeds: HashMap<String, usize> = HashMap::new();
        for item in entries() {
            for id in item.feed_ids.iter().flatten() {
                *feeds.entry(id.clone()).or_default() += 1;
            }
        }
        collection_matches(feeds)
    } else {
        let feed_ids = FeedStateIds {
            unread: entry_ids.clone(),
            saved: HashSet::new(),
            unknown: false,
        };
        feeds::list_feeds_with_writer(library_dir, &feed_ids, writer)
            .await
            .map_err(std::io::Error::other)?
            .into_iter()
            .map(|feed| CollectionMatches {
                id: feed.id,
                count: feed.unread_count,
            })
            .collect::<Vec<_>>()
    };
    let feed_time = lap(&mut mark);

    // Each row records the Topics it belongs to, so Topics count like Tags.
    let mut topics: HashMap<String, usize> = HashMap::new();
    for item in &passing {
        for id in &item.topic_ids {
            *topics.entry(id.clone()).or_default() += 1;
        }
    }
    let topic_counts = collection_matches(topics);
    let topic_time = lap(&mut mark);

    let mut smart_folders = Vec::new();
    for folder in crate::smart_folders::list(library_dir)
        .await
        .map_err(std::io::Error::other)?
    {
        let id = folder.id().to_owned();
        // A folder with missing criteria lists nothing.
        let count = crate::smart_folders::evaluate_within(
            library_dir,
            folder,
            true,
            writer,
            db,
            context.as_ref(),
        )
        .await
        .map_or(0, |evaluation| {
            evaluation
                .entities()
                .iter()
                .filter(|item| passing_ids.contains(item.id.as_str()))
                .count()
        });
        smart_folders.push(CollectionMatches { id, count });
    }

    let smart_folder_time = lap(&mut mark);

    let mut contents = folders::read_contents(library_dir, None, as_of, writer).await?;
    if !indexed {
        folders::read_feed_files(library_dir, &mut contents, writer).await?;
    }
    let items: Vec<_> = passing.iter().map(|item| item.item()).collect();
    let folders: Vec<_> = contents
        .iter()
        .map(|folder| CollectionMatches {
            id: folder.id.clone(),
            count: items
                .iter()
                .filter(|item| folder.contain(item) == Some(true))
                .count(),
        })
        .collect();

    let folder_time = lap(&mut mark);

    let history =
        reading_history::count_entries(library_dir, periods, as_of, Some(&entry_ids)).await?;

    let history_time = lap(&mut mark);

    // Users send logs: record only durations and counts, never what was filtered.
    log::info!(
        "match_library took {} ms: matching {} ms ({} items, {} tags, words: {}), \
         sites and tags {} ms, {} feeds {} ms ({}), {} topics {} ms, \
         {} smart folders {} ms, {} folders {} ms, history {} ms",
        started.elapsed().as_millis(),
        matching_time.as_millis(),
        matches.len(),
        filter.tag_ids.len(),
        !filter.text.trim().is_empty(),
        site_tag_time.as_millis(),
        feeds.len(),
        feed_time.as_millis(),
        if indexed { "index" } else { "files" },
        topic_counts.len(),
        topic_time.as_millis(),
        smart_folders.len(),
        smart_folder_time.as_millis(),
        folders.len(),
        folder_time.as_millis(),
        history_time.as_millis(),
    );

    Ok(LibraryMatches {
        ids,
        all: passing.len(),
        feeds,
        sites: collection_matches(sites),
        topics: topic_counts,
        tags: collection_matches(tags),
        smart_folders,
        folders,
        history,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeddings::EmbeddingEntry;
    use crate::library::LibraryLocation;
    use crate::library_writer::LibraryWriter;

    fn row(id: &str, kind: Kind, url: &str, summary: &str, tags: &[&str]) -> EmbeddingEntry {
        EmbeddingEntry {
            id: id.to_string(),
            kind,
            source: url.to_string(),
            title: id.to_string(),
            created_at: id.to_string(),
            published_at: String::new(),
            updated_at: String::new(),
            reference: (kind == Kind::Annotation)
                .then(|| "plain".to_string())
                .unwrap_or_default(),
            color: String::new(),
            summary: summary.to_string(),
            tags: tags.iter().map(ToString::to_string).collect(),
            feed_details: None,
            imported_at: String::new(),
            has_comment: false,
            is_unread: kind == Kind::Entry,
            is_favorite: false,
            is_trashed: false,
            topics: vec![],
            entities: vec![],
            feeds: vec![],
            checksum: String::new(),
            vector: None,
        }
    }

    #[tokio::test]
    async fn feeds_count_from_the_index_once_it_records_them() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>news</id><title>News</title><updated>2026-01-01T00:00:00Z</updated><entry><id>e</id><title>E</title><updated>2026-01-01T00:00:00Z</updated><link rel="alternate" href="https://a.example/1"/></entry></feed>"#;
        let listed = crate::atom::entry_ids(&crate::atom::parse_atom(xml).unwrap()).remove(0);
        let path = crate::library::feed_path(library, "news");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, xml).unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let mut quote = row("quote", Kind::Annotation, "", "", &[]);
        quote.reference = listed.clone();
        db.create_batch(vec![
            row(&listed, Kind::Entry, "https://a.example/1", "", &[]),
            row("other", Kind::Entry, "https://b.example/1", "", &[]),
            quote,
        ])
        .await
        .unwrap();
        let counts = async |db: &EmbeddingsDb, state| {
            let mut feeds = match_library(
                library,
                db,
                &LibraryFilter::default(),
                state,
                vec![],
                "2026-01-01T00:00:00Z",
                None,
            )
            .await
            .unwrap()
            .feeds
            .into_iter()
            .filter(|feed| feed.count > 0)
            .map(|feed| (feed.id, feed.count))
            .collect::<Vec<_>>();
            feeds.sort();
            feeds
        };

        // Until recovery fills in the Feeds, the Feed files decide.
        db.drop_column("feeds").await;
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        assert_eq!(counts(&db, EntityFilter::All).await, [("news".into(), 1)]);

        let expected = HashMap::from([(listed.clone(), vec!["news".to_string()])]);
        db.reconcile_feed_members(&expected).await.unwrap();
        assert_eq!(counts(&db, EntityFilter::All).await, [("news".into(), 1)]);

        // From then on the index decides, without reading the files.
        db.update_feed_members("digest", &[listed.clone(), "other".into()])
            .await
            .unwrap();
        assert_eq!(
            counts(&db, EntityFilter::All).await,
            [("digest".into(), 2), ("news".into(), 1)]
        );
        db.update_unread_batch(&["other".to_string()], false)
            .await
            .unwrap();
        assert_eq!(
            counts(&db, EntityFilter::Unread).await,
            [("digest".into(), 1), ("news".into(), 1)]
        );
    }

    #[tokio::test]
    async fn tags_and_words_decide_the_items_and_the_numbers() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        let writer = LibraryWriter::start(
            LibraryLocation::local(library),
            crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
        );
        let funny = writer.create_tag("funny".into()).await.unwrap().tag.id;
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let topic_path = crate::library::topic_path(library, "films");
        std::fs::create_dir_all(topic_path.parent().unwrap()).unwrap();
        std::fs::write(
            topic_path,
            "---\nid: films\ntitle: Films\nthreshold: 0.8\n---\n",
        )
        .unwrap();
        let folder = serde_json::from_value(serde_json::json!({
            "id": "00000000-0000-4000-8000-000000000001",
            "name": "Films",
            "criteria": { "topicIds": ["films"] },
        }))
        .unwrap();
        writer
            .edit_smart_folder(crate::smart_folders::SmartFolderEdit::Create { folder })
            .await
            .unwrap();
        let mut topic = row("films", Kind::Topic, "", "", &[]);
        topic.vector = Some(clustered(0, 0));
        db.upsert(topic).await.unwrap();
        db.load_library_topics(library).await.unwrap();
        for mut entry in [
            row(
                "tagged",
                Kind::Entry,
                "https://a.example/1",
                "About Citicorp",
                &[&funny],
            ),
            row("plain", Kind::Entry, "https://b.example/citicorp", "", &[]),
            row(
                "quote",
                Kind::Annotation,
                "https://b.example/citicorp",
                "",
                &[&funny],
            ),
        ] {
            entry.vector = Some(clustered(0, 1));
            db.upsert(entry).await.unwrap();
        }
        let matched = async |tag_ids: Vec<String>, text: &str, state| {
            let filter = LibraryFilter {
                tag_ids,
                text: text.into(),
            };
            match_library(
                library,
                &db,
                &filter,
                state,
                vec![],
                "2026-01-01T00:00:00Z",
                None,
            )
            .await
            .unwrap()
        };
        let sorted = |mut ids: Vec<String>| {
            ids.sort();
            ids
        };

        let tagged = matched(vec![funny.clone()], "", EntityFilter::All).await;
        assert_eq!(sorted(tagged.ids), ["quote", "tagged"]);
        assert_eq!(tagged.all, 2);
        assert_eq!(tagged.tags[0].count, 2);
        assert_eq!(tagged.sites[0].id, "a.example");
        assert_eq!(tagged.topics[0].count, 2);
        assert_eq!(tagged.smart_folders[0].count, 2);

        // A summary and a URL match; an annotation matches by its own text only.
        let words = matched(vec![], "CITICORP", EntityFilter::All).await;
        assert_eq!(sorted(words.ids), ["plain", "tagged"]);
        assert_eq!(words.topics[0].count, 2);
        assert_eq!(words.smart_folders[0].count, 2);

        // The Unread choice limits the numbers and leaves the matching items.
        let unread = matched(vec![funny.clone()], "", EntityFilter::Unread).await;
        assert_eq!(unread.ids.len(), 2);
        assert_eq!(unread.all, 1);

        let both = matched(vec![funny], "citicorp", EntityFilter::All).await;
        assert_eq!(both.ids, ["tagged"]);
        let retired = matched(
            vec!["00000000-0000-4000-8000-000000000000".into()],
            "",
            EntityFilter::All,
        )
        .await;
        assert!(retired.ids.is_empty());
    }

    #[tokio::test]
    #[ignore = "explicit scaling measurement, for extrapolation to the design target"]
    async fn library_filter_scaling() {
        for size in [20_000usize, 40_000, 80_000, 160_000] {
            let directory = tempfile::tempdir().unwrap();
            let library = directory.path();
            let writer = LibraryWriter::start(
                LibraryLocation::local(library),
                crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
            );
            let funny = writer.create_tag("funny".into()).await.unwrap().tag.id;
            let db = EmbeddingsDb::open_writer(&LibraryLocation::local(library), &writer.lock())
                .await
                .unwrap();
            for base in (0..size).step_by(10_000) {
                let rows = (base..base + 10_000)
                    .map(|i| {
                        let kind = if i % 10 == 0 {
                            Kind::Annotation
                        } else {
                            Kind::Entry
                        };
                        let summary = if i % 1000 == 1 {
                            "A visit to the Citicorp Center".to_string()
                        } else {
                            "An ordinary summary of an article. ".repeat(6)
                        };
                        let url = format!("https://site{}.example/{i}", i % 500);
                        let tags: &[&str] = if i % 100 == 1 { &[&funny] } else { &[] };
                        row(&format!("item-{i:07}"), kind, &url, &summary, tags)
                    })
                    .collect();
                db.create_batch(rows).await.unwrap();
            }
            db.create_missing_indexes().await.unwrap();
            for (name, tag_ids, text) in [
                ("tag", vec![funny.clone()], ""),
                ("words", vec![], "citicorp"),
            ] {
                let filter = LibraryFilter {
                    tag_ids,
                    text: text.into(),
                };
                let mut times = Vec::new();
                let mut matched = 0;
                for _ in 0..3 {
                    let started = std::time::Instant::now();
                    let result = match_library(
                        library,
                        &db,
                        &filter,
                        EntityFilter::All,
                        vec![],
                        "2026-01-01T00:00:00Z",
                        None,
                    )
                    .await
                    .unwrap();
                    times.push(started.elapsed().as_millis());
                    matched = result.ids.len();
                }
                times.sort();
                println!(
                    "items={size} filter={name} matched={matched} median_ms={} runs_ms={times:?}",
                    times[1]
                );
            }
        }
    }

    /// SplitMix64, so neighboring seeds give unrelated numbers.
    fn mix(seed: u64) -> u64 {
        let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    /// A vector near `cluster`'s direction, so a Topic there lists the cluster.
    fn clustered(cluster: usize, row: usize) -> Vec<f32> {
        let noise = |seed: u64| ((mix(seed) >> 40) as f32 / (1u64 << 24) as f32) - 0.5;
        (0..384)
            .map(|d| {
                noise((cluster * 384 + d + 1) as u64)
                    + 0.2 * noise(((row + 1) * 100_003 + d) as u64)
            })
            .collect()
    }

    #[tokio::test]
    #[ignore = "explicit scaling measurement of Topic counting under a filter"]
    async fn library_filter_topic_scaling() {
        const TOPICS: usize = 171;
        for size in [20_000usize, 40_000, 80_000, 160_000] {
            let directory = tempfile::tempdir().unwrap();
            let library = directory.path();
            let writer = LibraryWriter::start(
                LibraryLocation::local(library),
                crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
            );
            let funny = writer.create_tag("funny".into()).await.unwrap().tag.id;
            let db = EmbeddingsDb::open_writer(&LibraryLocation::local(library), &writer.lock())
                .await
                .unwrap();
            let mut topics = Vec::new();
            for topic in 0..TOPICS {
                let id = format!("topic-{topic:03}");
                let path = crate::library::topic_path(library, &id);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(
                    path,
                    format!("---\nid: {id}\ntitle: {id}\nthreshold: 0.8\n---\n"),
                )
                .unwrap();
                let mut entry = row(&id, Kind::Topic, "", "", &[]);
                entry.vector = Some(clustered(topic, size + topic));
                topics.push(entry);
            }
            db.create_batch(topics).await.unwrap();
            // 510 items carry the Tag, and 510 others contain the word.
            let every = size / 510;
            for base in (0..size).step_by(10_000) {
                let rows = (base..base + 10_000)
                    .map(|i| {
                        let summary = if i % every == 1 && i / every < 510 {
                            "A visit to the Citicorp Center".to_string()
                        } else {
                            "An ordinary summary of an article. ".repeat(6)
                        };
                        let tags: &[&str] = if i % every == 0 && i / every < 510 {
                            &[&funny]
                        } else {
                            &[]
                        };
                        let url = format!("https://site{}.example/{i}", i % 500);
                        let mut entry =
                            row(&format!("item-{i:07}"), Kind::Entry, &url, &summary, tags);
                        let cluster = (mix(i as u64) % TOPICS as u64) as usize;
                        entry.vector = Some(clustered(cluster, i));
                        entry
                    })
                    .collect();
                db.create_batch(rows).await.unwrap();
            }
            db.create_missing_indexes().await.unwrap();
            // The rows were written before the Topics loaded, as in a library from
            // before Topic membership was saved: the first recovery fills it in.
            db.load_library_topics(library).await.unwrap();
            let started = std::time::Instant::now();
            let filled = db.reconcile_topic_members().await.unwrap();
            println!(
                "items={size} topics={TOPICS} first_fill_rows={filled} ms={}",
                started.elapsed().as_millis()
            );
            let started = std::time::Instant::now();
            let unchanged = db.reconcile_topic_members().await.unwrap();
            println!(
                "items={size} topics={TOPICS} recovery_check_rows={unchanged} ms={}",
                started.elapsed().as_millis()
            );
            // A Topic edit that admits about half the library, then the original
            // threshold again, so both rewrite those rows.
            for threshold in [0.0, 0.8] {
                let started = std::time::Instant::now();
                assert!(db.set_topic("topic-000", threshold).await.unwrap());
                let changed = db.rescore_topic("topic-000").await.unwrap();
                println!(
                    "items={size} topic_edit threshold={threshold} rows_changed={changed} ms={}",
                    started.elapsed().as_millis()
                );
            }
            let started = std::time::Instant::now();
            let counts = crate::query::topics::topic_counts(&db).await.unwrap();
            println!(
                "items={size} list_topics_counts topics_with_items={} ms={}",
                counts.len(),
                started.elapsed().as_millis()
            );
            for (name, tag_ids, text) in [
                ("tag", vec![funny.clone()], ""),
                ("words", vec![], "citicorp"),
            ] {
                let filter = LibraryFilter {
                    tag_ids,
                    text: text.into(),
                };
                let started = std::time::Instant::now();
                let result = match_library(
                    library,
                    &db,
                    &filter,
                    EntityFilter::All,
                    vec![],
                    "2026-01-01T00:00:00Z",
                    None,
                )
                .await
                .unwrap();
                let counted: usize = result.topics.iter().map(|topic| topic.count).sum();
                println!(
                    "items={size} topics={TOPICS} filter={name} matched={} counted={counted} ms={}",
                    result.ids.len(),
                    started.elapsed().as_millis()
                );
            }
        }
    }
}
