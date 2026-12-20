//! The library filter: Tags and words that decide which items every Collection lists.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::embeddings::EmbeddingsDb;
use crate::library::reading_history::{self, HistoryPeriod};
use crate::library_writer::LibraryWriter;
use crate::persistence::feeds::{self, FeedStateIds};
use crate::persistence::topics;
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
    is_unread: bool,
    is_saved: bool,
}

impl Match {
    fn passes(&self, state: EntityFilter) -> bool {
        match state {
            EntityFilter::All => true,
            EntityFilter::Unread => self.kind == Kind::Entry && self.is_unread,
            EntityFilter::Saved | EntityFilter::Bookmarked => self.is_saved,
        }
    }
}

/// Every Entry and annotation outside Trash that passes `filter`.
pub(crate) async fn list_matches(
    library_dir: &Path,
    db: &EmbeddingsDb,
    filter: &LibraryFilter,
) -> std::io::Result<Vec<Match>> {
    let groups = if filter.tag_ids.is_empty() {
        Vec::new()
    } else {
        let visible = Tags::read(library_dir)
            .await
            .map_err(std::io::Error::other)?
            .snapshot();
        let retired = filter.tag_ids.iter().any(|id| {
            visible.deleting.contains(id) || !visible.tags.iter().any(|tag| &tag.id == id)
        });
        if retired {
            return Ok(Vec::new());
        }
        visible.identity_groups(filter.tag_ids.iter().cloned())
    };
    db.reload().await.map_err(std::io::Error::other)?;
    let text = filter.text.trim().to_lowercase();
    let rows = db
        .list_tagged_items(&groups)
        .await
        .map_err(std::io::Error::other)?;
    Ok(rows
        .into_iter()
        .filter(|row| {
            let entry = &row.entry;
            // An annotation is found by its own text, not its article's.
            let annotation = row.kind == Kind::Annotation;
            matches_text(
                &entry.title,
                (!annotation).then_some(entry.url.as_str()),
                entry.summary.as_deref().filter(|_| !annotation),
                &text,
            )
        })
        .map(|row| {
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
                is_unread: row.entry.is_unread,
                id: row.entry.id,
                url: row.entry.url,
            }
        })
        .collect())
}

/// The IDs of the matching articles, for lists that page through their own files.
pub async fn list_matching_entry_ids(
    library_dir: &Path,
    db: &EmbeddingsDb,
    filter: &LibraryFilter,
) -> std::io::Result<HashSet<String>> {
    Ok(list_matches(library_dir, db, filter)
        .await?
        .into_iter()
        .filter(|item| item.kind == Kind::Entry)
        .map(|item| item.id)
        .collect())
}

#[derive(Debug, Serialize)]
pub struct CollectionMatches {
    pub id: String,
    pub count: usize,
}

/// What passes a [`LibraryFilter`], and how many of those items each Collection lists.
#[derive(Debug, Serialize)]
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
    let matches = list_matches(library_dir, db, filter).await?;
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

    let merged: HashMap<String, String> = Tags::read(library_dir)
        .await
        .map_err(std::io::Error::other)?
        .snapshot()
        .merging
        .into_iter()
        .flat_map(|merge| {
            [merge.source_id, merge.destination_id].map(|id| (id, merge.survivor_id.clone()))
        })
        .collect();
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

    // A Feed counts its members the same way it counts unread articles.
    let feed_ids = FeedStateIds {
        unread: entry_ids.clone(),
        saved: HashSet::new(),
    };
    let feeds = feeds::list_feeds_with_writer(library_dir, &feed_ids, writer)
        .await
        .map_err(std::io::Error::other)?
        .into_iter()
        .map(|feed| CollectionMatches {
            id: feed.id,
            count: feed.unread_count,
        })
        .collect::<Vec<_>>();
    let feed_time = lap(&mut mark);

    let mut topic_counts = Vec::new();
    for topic in topics::list_topics_with_writer(library_dir, writer)
        .await
        .map_err(std::io::Error::other)?
    {
        let members = crate::query::topics::list_topic_entities_with_writer(
            library_dir,
            &topic.id,
            EntityFilter::All,
            crate::types::EntitySort::Similarity,
            writer,
        )
        .await
        .map_err(std::io::Error::other)?;
        let count = members
            .iter()
            .filter(|item| passing_ids.contains(item.id.as_str()))
            .count();
        topic_counts.push(CollectionMatches {
            id: topic.id,
            count,
        });
    }

    let topic_time = lap(&mut mark);

    let mut smart_folders = Vec::new();
    for folder in crate::smart_folders::list(library_dir)
        .await
        .map_err(std::io::Error::other)?
    {
        let id = folder.id().to_owned();
        // A folder with missing criteria lists nothing.
        let count = crate::smart_folders::evaluate(library_dir, folder, true, writer, db)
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

    let folder_time = lap(&mut mark);

    let history =
        reading_history::count_entries_among(library_dir, periods, as_of, &entry_ids).await?;

    let history_time = lap(&mut mark);

    // Users send logs: record only durations and counts, never what was filtered.
    log::info!(
        "match_library took {} ms: matching {} ms ({} items, {} tags, words: {}), \
         sites and tags {} ms, {} feeds {} ms, {} topics {} ms, \
         {} smart folders {} ms, history {} ms",
        started.elapsed().as_millis(),
        matching_time.as_millis(),
        matches.len(),
        filter.tag_ids.len(),
        !filter.text.trim().is_empty(),
        site_tag_time.as_millis(),
        feeds.len(),
        feed_time.as_millis(),
        topic_counts.len(),
        topic_time.as_millis(),
        smart_folders.len(),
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
        history,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeddings::EmbeddingEntry;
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
            is_unread: kind == Kind::Entry,
            is_pinned: false,
            is_trashed: false,
            topics: vec![],
            entities: vec![],
            checksum: String::new(),
            vector: None,
        }
    }

    #[tokio::test]
    async fn tags_and_words_decide_the_items_and_the_numbers() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        let writer = LibraryWriter::start(
            library.into(),
            crate::library::acquire_lock(library).unwrap(),
        );
        let funny = writer.create_tag("funny".into()).await.unwrap().tag.id;
        let db = EmbeddingsDb::open(library).await.unwrap();
        for entry in [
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

        // A summary and a URL match; an annotation matches by its own text only.
        let words = matched(vec![], "CITICORP", EntityFilter::All).await;
        assert_eq!(sorted(words.ids), ["plain", "tagged"]);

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
                library.into(),
                crate::library::acquire_lock(library).unwrap(),
            );
            let funny = writer.create_tag("funny".into()).await.unwrap().tag.id;
            let db = EmbeddingsDb::open_writer(library, &writer.lock())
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
                db.add_batch(rows).await.unwrap();
            }
            db.ensure_indexes().await.unwrap();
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
}
