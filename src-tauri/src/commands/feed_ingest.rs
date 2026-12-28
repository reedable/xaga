//! Adding a feed and queuing the index work for what it saved.
//!
//! Core saves the feed and its new articles without choosing jobs for the embedding
//! queue (docs/architecture/runtime/layer_ownership.md). This layer queues them: the
//! new articles in bounded batches, then the feed itself. Each caller keeps its own
//! errors, results, and events.

use std::collections::HashSet;
use std::path::PathBuf;

use tauri::{AppHandle, Runtime};
use xaga_core::embeddings::{Message, Payload, Tier};
use xaga_core::library_writer::LibraryWriter;
use xaga_core::persistence::feeds::{self, FeedError, FeedStateIds};
use xaga_core::types::{Entry, Feed};

use crate::AppState;
use crate::article_processor::sanitize_feed;
use crate::error::AppError;

/// What fetching a feed needs, read once so that a caller adding several feeds
/// does not read the unread, Saved and bookmarked sets for each of them.
pub(crate) struct FeedFetch {
    library: PathBuf,
    writer: LibraryWriter,
    client: reqwest::Client,
    timeout_secs: u64,
    max_body_bytes: u64,
    ids: FeedStateIds,
    bookmarked: HashSet<String>,
}

impl FeedFetch {
    pub(crate) async fn new(state: &AppState) -> Result<Self, AppError> {
        let library = state.library_path();
        let writer = crate::commands::require_writer(state)?;
        let timeout_secs = *state.feed_timeout_secs.read().unwrap();
        let max_body_bytes = *state.feed_max_body_bytes.read().unwrap();
        let client = crate::fetch_client::build(
            state.network_proxy_port,
            *state.max_redirects.read().unwrap(),
            *state.referer_allowed.read().unwrap(),
            *state.gzip_allowed.read().unwrap(),
        );
        let (ids, bookmarked) = crate::library_index::read_feed_write_ids(state).await;
        Ok(Self {
            library,
            writer,
            client,
            timeout_secs,
            max_body_bytes,
            ids,
            bookmarked,
        })
    }

    /// Saves a feed's new articles. A saved feed whose first refresh failed is
    /// refreshed again from its saved address when `saved_id` names it.
    async fn save(
        &self,
        app: &AppHandle<impl Runtime>,
        url: &str,
        saved_id: Option<&str>,
    ) -> Result<(Feed, Vec<Entry>), FeedError> {
        let sanitize = |html| sanitize_feed(app, html);
        match saved_id {
            Some(id) => {
                feeds::refresh_saved_feed(
                    &self.client,
                    &self.library,
                    &self.writer,
                    id,
                    &self.ids,
                    self.timeout_secs,
                    self.max_body_bytes,
                    &sanitize,
                )
                .await
            }
            None => {
                feeds::add_feed(
                    &self.client,
                    &self.library,
                    &self.writer,
                    url,
                    &self.ids,
                    &self.bookmarked,
                    self.timeout_secs,
                    self.max_body_bytes,
                    &sanitize,
                )
                .await
            }
        }
    }
}

/// Adds a feed, or refreshes the saved feed `saved_id`, and queues the index work
/// for what it saved.
pub(crate) async fn add_feed_and_index(
    app: &AppHandle<impl Runtime>,
    state: &AppState,
    fetch: &FeedFetch,
    url: &str,
    saved_id: Option<&str>,
    feed_tier: Tier,
) -> Result<Feed, FeedError> {
    let (feed, created) = fetch.save(app, url, saved_id).await?;
    queue_feeds_indexing(state, vec![(feed.clone(), created)], feed_tier);
    Ok(feed)
}

/// New Articles get Interactive row updates. The Feed's row and embedding use
/// the tier supplied by the caller that requested the Feed operation.
pub(crate) fn queue_feeds_indexing(
    state: &AppState,
    saved: Vec<(Feed, Vec<Entry>)>,
    feed_tier: Tier,
) {
    let (feeds, articles) = combine(saved);
    state.enqueue_entries(Tier::Interactive, articles);
    for mut feed in feeds {
        // After the new articles' rows, on their tier, so those rows get the Feed too.
        if let Some(members) = std::mem::take(&mut feed.member_ids).known() {
            state.enqueue(
                Tier::Interactive,
                Message::UpdateFeedMembers {
                    id: feed.id.clone(),
                    members,
                },
            );
        }
        state.enqueue(feed_tier, Message::Upsert(Payload::Feed(feed)));
    }
}

/// The feeds, and the new articles of all of them in feed order.
fn combine(saved: Vec<(Feed, Vec<Entry>)>) -> (Vec<Feed>, Vec<Entry>) {
    let mut feeds = Vec::with_capacity(saved.len());
    let mut articles = Vec::new();
    for (feed, created) in saved {
        feeds.push(feed);
        articles.extend(created);
    }
    (feeds, articles)
}

#[cfg(test)]
mod tests {
    use xaga_core::embeddings::INDEX_BATCH_SIZE;

    use super::*;

    async fn upserts(library: &std::path::Path, count: usize) -> Vec<Payload> {
        let mut upserts = Vec::new();
        for i in 0..count {
            let id = format!("entry-{i}");
            let path = xaga_core::library::entry_path(library, &id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                path,
                format!("---\nsource: https://example.org/{id}\ntitle: {id}\n---\n\nBody\n"),
            )
            .unwrap();
            upserts.push(Payload::Entry(
                xaga_core::persistence::entries::read_entry(library, &id)
                    .await
                    .unwrap(),
            ));
        }
        upserts
    }

    fn batch_sizes_and_ids(jobs: Vec<Message>) -> Vec<Vec<String>> {
        jobs.into_iter()
            .map(|job| match job {
                Message::UpsertBatch(upserts) => upserts
                    .into_iter()
                    .map(|payload| match payload {
                        Payload::Entry(article) => article.id,
                        _ => unreachable!(),
                    })
                    .collect(),
                _ => panic!("expected a batch job"),
            })
            .collect()
    }

    #[tokio::test]
    async fn new_articles_are_queued_in_ordered_bounded_batches() {
        let dir = tempfile::tempdir().unwrap();
        let count = 2 * INDEX_BATCH_SIZE + 2;
        let batches = batch_sizes_and_ids(crate::upsert_batches(upserts(dir.path(), count).await));

        assert_eq!(
            batches.iter().map(Vec::len).collect::<Vec<_>>(),
            [INDEX_BATCH_SIZE, INDEX_BATCH_SIZE, 2]
        );
        let queued: Vec<_> = batches.into_iter().flatten().collect();
        let expected: Vec<_> = (0..count).map(|i| format!("entry-{i}")).collect();
        assert_eq!(queued, expected);
    }

    #[tokio::test]
    async fn a_feed_without_new_articles_queues_no_article_jobs() {
        assert!(crate::upsert_batches(Vec::new()).is_empty());
    }

    #[tokio::test]
    async fn a_refresh_queues_the_articles_of_every_feed_together() {
        let dir = tempfile::tempdir().unwrap();
        let mut articles = upserts(dir.path(), 5)
            .await
            .into_iter()
            .map(|payload| match payload {
                Payload::Entry(entry) => entry,
                _ => unreachable!(),
            });
        let feed = |id: &str| Feed {
            article_view: None,
            id: id.into(),
            url: format!("https://example.test/{id}"),
            title: id.into(),
            created_at: String::new(),
            updated_at: None,
            summary: None,
            is_favorite: false,
            entry_count: 0,
            unread_count: 0,
            saved_count: 0,
            count_pending: false,
            members: Vec::new(),
            member_ids: Default::default(),
            file: Default::default(),
        };
        let saved = vec![
            (feed("first"), articles.by_ref().take(2).collect()),
            (feed("none"), Vec::new()),
            (feed("last"), articles.collect()),
        ];

        let (feeds, articles) = combine(saved);

        assert_eq!(
            feeds
                .iter()
                .map(|feed| feed.id.as_str())
                .collect::<Vec<_>>(),
            ["first", "none", "last"]
        );
        assert_eq!(
            articles
                .iter()
                .map(|article| article.id.as_str())
                .collect::<Vec<_>>(),
            ["entry-0", "entry-1", "entry-2", "entry-3", "entry-4"]
        );
    }
}
