//! The service-driven apply stage: scan the library, streaming each entity's correction onto the
//! embedding service's tiers as it is found (fresh recovery bulk-inserts instead), plus feed
//! embedding, deletes, and the reverse-index rebuild.

use std::collections::HashMap;
use std::path::Path;

use crate::embeddings::pipeline::annotation_embedding_entry;
use crate::embeddings::service::Senders;
use crate::embeddings::{EmbeddingEntry, EmbeddingsDb, EmbeddingsError, Message, Payload, Tier};
use crate::types::{Article, Entry, Feed, Kind, Topic};

use super::CorrectionSink;
use super::embeddings::scan_library_at_startup;
use crate::embeddings::{BuildStage, RebuildReporter};

/// Sink for the service path. Incremental recovery queues the ID of each Topic and Entry to correct
/// as it is walked. The service reads the file again when the message runs, because the user can
/// change the entity while it waits. Fresh recovery (empty table) instead collects rows for the fast
/// bulk-insert path — per-row upserts on an empty table are ~100× slower — and flushes them after
/// the walk via [`DispatchSink::flush`].
struct DispatchSink<'a> {
    senders: &'a Senders,
    /// `Some` on fresh recovery: collected `(topics, articles)` awaiting bulk insert. `None` is
    /// incremental, where each entity was already enqueued during the walk.
    fresh: Option<(
        Vec<Topic>,
        Vec<(Article, Vec<String>, crate::tags::AnnotationTagIds)>,
    )>,
    entries: Option<Vec<Entry>>,
    rebuild: Option<&'a RebuildReporter>,
    topic_count: usize,
    article_count: usize,
}

impl<'a> DispatchSink<'a> {
    fn new(fresh: bool, senders: &'a Senders, rebuild: Option<&'a RebuildReporter>) -> Self {
        Self {
            senders,
            fresh: fresh.then(|| (Vec::new(), Vec::new())),
            entries: fresh.then(Vec::new),
            rebuild,
            topic_count: 0,
            article_count: 0,
        }
    }

    fn record_row(&self) {
        if let Some(rebuild) = self.rebuild {
            rebuild.record_row();
        }
    }

    /// Fresh recovery only: bulk-insert the collected rows and queue their vector updates. A no-op when
    /// incremental (already enqueued during the walk). Topics first so they embed before articles.
    /// Rows are written with the Feeds that `feed_members` lists for them.
    /// Returns whether every batch was written.
    async fn flush(
        &mut self,
        db: &EmbeddingsDb,
        feeds: Vec<Feed>,
        feed_members: Option<&HashMap<String, Vec<String>>>,
    ) -> bool {
        let failed = std::cell::Cell::new(false);
        if let Some((topics, articles)) = self.fresh.take() {
            let write = async |mut rows: Vec<EmbeddingEntry>| {
                for row in rows.iter_mut().filter(|row| row.kind == Kind::Entry) {
                    if let Some(feeds) = feed_members.and_then(|members| members.get(&row.id)) {
                        row.feeds = feeds.clone();
                    }
                }
                let result = db.create_batch(rows).await;
                failed.set(failed.get() || result.is_err());
                result
            };
            let enqueue = |tier, job| self.senders.enqueue(tier, job);
            bulk_insert_topics(topics, write, enqueue).await;
            bulk_insert_articles(articles, write, enqueue).await;
            bulk_insert_rows(
                self.entries.take().expect("fresh recovery"),
                "bulk_insert_entries",
                write,
                |entry, rows| {
                    let ids = entry.tag_ids.as_deref().unwrap_or_default().to_vec();
                    rows.push(EmbeddingEntry::from_entry(&entry, "", None, ids));
                    enqueue(
                        Tier::Maintenance,
                        Message::UpdateVector(Payload::Entry(entry)),
                    );
                },
            )
            .await;
            bulk_insert_rows(feeds, "bulk_insert_feeds", write, |feed, rows| {
                rows.push(EmbeddingEntry::from_feed(&feed, None));
                enqueue(
                    Tier::Maintenance,
                    Message::UpdateVector(Payload::Feed(feed)),
                );
            })
            .await;
        } else {
            for feed in feeds {
                self.senders
                    .enqueue(Tier::Maintenance, Message::Upsert(Payload::Feed(feed)));
            }
        }
        !failed.get()
    }
}

impl CorrectionSink for DispatchSink<'_> {
    fn topic(&mut self, topic: Topic) {
        self.topic_count += 1;
        self.record_row();
        match &mut self.fresh {
            Some((topics, _)) => topics.push(topic),
            None => self.senders.enqueue(
                Tier::Maintenance,
                Message::UpsertSavedTopic { id: topic.id },
            ),
        }
    }

    fn entry(&mut self, entry: Entry) {
        self.article_count += 1;
        self.record_row();
        if let Some(entries) = &mut self.entries {
            entries.push(entry);
        } else {
            self.senders.enqueue(
                Tier::Maintenance,
                Message::UpsertSavedEntry { id: entry.id },
            );
        }
    }

    fn article(
        &mut self,
        article: Article,
        tag_ids: Vec<String>,
        annotation_tag_ids: crate::tags::AnnotationTagIds,
    ) {
        self.article_count += 1;
        self.record_row();
        match &mut self.fresh {
            Some((_, articles)) => articles.push((article, tag_ids, annotation_tag_ids)),
            None => self.senders.enqueue(
                Tier::Maintenance,
                Message::UpsertSavedEntry {
                    id: article.meta.id,
                },
            ),
        }
    }
}

/// Recovers the index: scans the library and streams the corrections onto the service's tiers.
/// Lives here (the bridge), not in `embeddings`, so the filesystem reads it performs
/// (`scan_library_at_startup`, `list_topics`) stay out of the indexing layer.
/// Driven by the service's control loop via `Message::Recover`.
///
/// Topics are enqueued before articles so they index first. Recovery is system-initiated, so its
/// work rides the Maintenance tier (lowest precedence) — except topic embedding, which is always
/// dispatched at Interactive, per the priority definitions in the service's `run_loop`.
pub(crate) async fn recover_library(
    library_dir: &Path,
    db: &EmbeddingsDb,
    senders: &Senders,
    writer: &crate::library_writer::LibraryWriter,
    reconciled: Option<tokio::sync::oneshot::Sender<bool>>,
    rebuild: Option<&RebuildReporter>,
) {
    // Compact the DB before queuing any new work to clear version files accumulated during
    // previous sessions. Without this, Lance's auto-cleanup fires mid-upsert and blocks the loop.
    db.compact_and_report(
        "recovery: pre-recovery compact starting",
        "recovery: pre-recovery compact failed",
    )
    .await;

    // Capture emptiness before any inserts, so a fresh post-deletion recovery can use the fast
    // bulk-insert path instead of per-row upserts.
    let fresh = db.count().await.unwrap_or(1) == 0;

    // Recorded before the first row, so that quitting cannot make a partial index look
    // complete. A build that resumes keeps the stage it had reached.
    if fresh && rebuild.is_some() {
        BuildStage::Rows.save(library_dir);
    }

    // A resumed build adds its rows when the queued corrections run, and counts them then.
    let mut sink = DispatchSink::new(fresh, senders, rebuild.filter(|_| fresh));

    let residue = match scan_library_at_startup(library_dir, db, &mut sink, writer).await {
        Ok(residue) => residue,
        Err(e) => {
            log::error!("recovery: scan_library_at_startup failed: {e}");
            if let Some(response) = reconciled {
                let _ = response.send(false);
            }
            if let Some(rebuild) = rebuild {
                rebuild.finish(false);
            }
            return;
        }
    };

    let feed_count = residue.to_embed_feeds.len();
    if let Some(rebuild) = rebuild.filter(|_| !fresh) {
        rebuild.set_row_total(sink.topic_count + sink.article_count + feed_count);
    }
    let written = sink
        .flush(db, residue.to_embed_feeds, residue.feed_members.as_ref())
        .await;
    let complete = written && residue.complete;
    log::info!(
        "recovery: {} topics + {} articles corrected, {} feeds to correct, {} to delete",
        sink.topic_count,
        sink.article_count,
        feed_count,
        residue.to_delete.len(),
    );

    // After the row corrections queued above, so rows they create get their Feeds too. A fresh
    // recovery wrote them with the rows: this message would run after every embedding, and
    // by then its members could be older than a Feed change saved in the meantime.
    if let Some(members) = residue.feed_members.filter(|_| !fresh) {
        senders.enqueue(Tier::Maintenance, Message::ReconcileFeedMembers { members });
    }
    // Scores every row once; afterwards each written vector and each Topic change
    // keeps membership current.
    senders.enqueue(Tier::Maintenance, Message::ReconcileTopicMembers);

    // All deletes (entities + stale feed rows) as a single batch (one LanceDB version).
    senders.enqueue(
        Tier::Maintenance,
        Message::DeleteBatch {
            ids: residue.to_delete,
        },
    );

    // A fresh recovery has already inserted its rows; only vectors are queued.
    // Otherwise answer once the row corrections queued above have been applied.
    if let Some(response) = reconciled {
        if fresh {
            let _ = response.send(complete);
        } else {
            senders.enqueue(
                Tier::Maintenance,
                Message::ConfirmRecovery { complete, response },
            );
        }
    }

    // After all background work drains, compact + prune, then (re)build scalar indexes.
    senders.enqueue(Tier::Maintenance, Message::Compact);
    senders.enqueue(Tier::Maintenance, Message::CreateMissingIndexes);
    if let Some(rebuild) = rebuild {
        if fresh {
            if written {
                BuildStage::Vectors.save(library_dir);
            }
            rebuild.start_vectors(sink.article_count + feed_count);
            senders.enqueue(Tier::Maintenance, Message::FinishRebuild { complete });
        } else {
            // The queued corrections add the rows, and queue the embeddings after them.
            senders.enqueue(Tier::Maintenance, Message::StartVectors { complete });
        }
    }
}

/// Batch size for the fresh-recovery bulk inserts. Safe only when the table has no pre-existing
/// rows for these ids (a fresh post-deletion recovery). Smaller batches make more commits, which
/// slowed the inserts and the app's reads. See docs/architecture/runtime/design_scale.md.
const BULK_BATCH: usize = 4096;

/// Append each source record as a unit before checking the threshold.
async fn bulk_insert_rows<Record>(
    records: Vec<Record>,
    operation: &str,
    mut write: impl AsyncFnMut(Vec<EmbeddingEntry>) -> Result<(), EmbeddingsError>,
    mut append: impl FnMut(Record, &mut Vec<EmbeddingEntry>),
) {
    let mut rows = Vec::with_capacity(BULK_BATCH);

    for record in records {
        append(record, &mut rows);
        if rows.len() >= BULK_BATCH {
            flush_rows(&mut rows, operation, &mut write).await;
        }
    }

    if !rows.is_empty() {
        flush_rows(&mut rows, operation, &mut write).await;
    }
}

async fn flush_rows(
    rows: &mut Vec<EmbeddingEntry>,
    operation: &str,
    write: &mut impl AsyncFnMut(Vec<EmbeddingEntry>) -> Result<(), EmbeddingsError>,
) {
    if let Err(e) = write(std::mem::take(rows)).await {
        log::error!("{operation}: create_batch failed: {e}");
    }
}

/// Builds each article's row plus its pending annotation rows and queues the carried Article.
async fn bulk_insert_articles(
    articles: Vec<(Article, Vec<String>, crate::tags::AnnotationTagIds)>,
    write: impl AsyncFnMut(Vec<EmbeddingEntry>) -> Result<(), EmbeddingsError>,
    mut enqueue: impl FnMut(Tier, Message),
) {
    bulk_insert_rows(
        articles,
        "bulk_insert_articles",
        write,
        |(article, tags, annotation_tag_ids), rows| {
            rows.push(EmbeddingEntry::from_article(&article, None, tags));

            for annotation in &article.annotations {
                let mut row =
                    annotation_embedding_entry(&article.meta, annotation, Vec::new(), None);
                row.tags = annotation_tag_ids
                    .get(&annotation.id)
                    .cloned()
                    .unwrap_or_default();
                rows.push(row);
            }

            enqueue(
                Tier::Maintenance,
                Message::UpdateVector(Payload::Article(article)),
            );
        },
    )
    .await;
}

/// Builds each Topic's row and queues the carried Topic.
async fn bulk_insert_topics(
    topics: Vec<Topic>,
    write: impl AsyncFnMut(Vec<EmbeddingEntry>) -> Result<(), EmbeddingsError>,
    mut enqueue: impl FnMut(Tier, Message),
) {
    bulk_insert_rows(topics, "bulk_insert_topics", write, |topic, rows| {
        rows.push(EmbeddingEntry::from_topic(&topic, None));
        // Topic embeddings stay Interactive even when scheduled by recovery.
        enqueue(
            Tier::Interactive,
            Message::UpdateVector(Payload::Topic(topic)),
        );
    })
    .await;
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::types::{Annotation, Entry};

    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        Enqueue(Tier, String),
        Write(Vec<String>),
    }

    #[tokio::test]
    async fn topic_batches_keep_queue_order_and_flush_the_remainder_after_a_failed_write() {
        let topics: Vec<_> = (0..=BULK_BATCH)
            .map(|index| Topic {
                id: format!("topic-{index}"),
                title: "Topic".into(),
                created_at: "2026-01-01T00:00:00Z".into(),
                updated_at: None,
                summary: None,
                threshold: None,
                is_favorite: false,
                entry_count: 0,
                unread_count: 0,
                saved_count: 0,
                count_pending: false,
                members: vec![],
            })
            .collect();
        let ids: Vec<_> = topics.iter().map(|topic| topic.id.clone()).collect();
        let events = RefCell::new(Vec::new());

        bulk_insert_topics(
            topics,
            async |rows| {
                let result = if rows.len() >= BULK_BATCH {
                    Err(EmbeddingsError::LanceDb("injected batch failure".into()))
                } else {
                    Ok(())
                };
                events
                    .borrow_mut()
                    .push(Event::Write(rows.into_iter().map(|row| row.id).collect()));
                result
            },
            |tier, job| {
                let Message::UpdateVector(Payload::Topic(topic)) = job else {
                    panic!("expected a Topic embedding job");
                };
                events.borrow_mut().push(Event::Enqueue(tier, topic.id));
            },
        )
        .await;

        let (full, remainder) = ids.split_at(BULK_BATCH);
        let mut expected: Vec<_> = full
            .iter()
            .map(|id| Event::Enqueue(Tier::Interactive, id.clone()))
            .collect();
        expected.push(Event::Write(full.to_vec()));
        expected.push(Event::Enqueue(Tier::Interactive, remainder[0].clone()));
        expected.push(Event::Write(remainder.to_vec()));
        assert_eq!(events.into_inner(), expected);
    }

    fn article(id: &str) -> Article {
        Article {
            note: None,
            meta: Entry {
                resource_reference: Default::default(),
                imported_at: None,
                tag_ids: Default::default(),
                is_trashed: false,
                has_comment: None,
                has_annotations: None,
                id: id.into(),
                tags: crate::domain::TagValues::Unknown,
                url: "https://example.test/article".into(),
                title: "Article".into(),
                created_at: "2026-01-01T00:00:00Z".into(),
                updated_at: None,
                published_at: None,
                summary: None,
                is_unread: false,
                is_favorite: false,
                color: None,
            },
            content: String::new(),
            annotations: vec![],
            favicon: None,
        }
    }

    #[tokio::test]
    async fn article_batches_keep_annotations_together_and_enqueue_jobs_before_each_write() {
        let first = article("first");
        let mut annotated = article("annotated");
        annotated.annotations = (0..BULK_BATCH)
            .map(|index| Annotation {
                tag_ids: Default::default(),
                id: format!("annotation-{index}"),
                tags: vec![],
                title: "Highlight".into(),
                reference: annotated.meta.id.clone(),
                text: vec![],
                occurrence: vec![],
                color: "yellow".into(),
                content: String::new(),
                created_at: annotated.meta.created_at.clone(),
            })
            .collect();
        let last = article("last");
        let batch_ids: Vec<_> = [first.meta.id.clone(), annotated.meta.id.clone()]
            .into_iter()
            .chain(
                annotated
                    .annotations
                    .iter()
                    .map(|annotation| annotation.id.clone()),
            )
            .collect();
        let events = RefCell::new(Vec::new());

        bulk_insert_articles(
            vec![
                (first, vec![], Default::default()),
                (annotated, vec![], Default::default()),
                (last, vec![], Default::default()),
            ],
            async |rows| {
                events
                    .borrow_mut()
                    .push(Event::Write(rows.into_iter().map(|row| row.id).collect()));
                Ok(())
            },
            |tier, job| {
                let Message::UpdateVector(Payload::Article(article)) = job else {
                    panic!("expected an Article embedding job");
                };
                events
                    .borrow_mut()
                    .push(Event::Enqueue(tier, article.meta.id));
            },
        )
        .await;

        assert_eq!(
            events.into_inner(),
            vec![
                Event::Enqueue(Tier::Maintenance, "first".into()),
                Event::Enqueue(Tier::Maintenance, "annotated".into()),
                Event::Write(batch_ids),
                Event::Enqueue(Tier::Maintenance, "last".into()),
                Event::Write(vec!["last".into()]),
            ]
        );
    }

    #[test]
    fn incremental_recovery_queues_ids_instead_of_the_objects_it_read() {
        let (senders, queued) = Senders::for_maintenance_test();
        let mut sink = DispatchSink::new(false, &senders, None);
        sink.article(article("article"), vec![], Default::default());
        sink.entry(article("entry").meta);
        let ids: Vec<_> = queued
            .try_iter()
            .map(|message| match message {
                Message::UpsertSavedEntry { id } => id,
                _ => panic!("expected a saved Entry message"),
            })
            .collect();
        assert_eq!(ids, ["article", "entry"]);
    }

    #[tokio::test]
    async fn a_rebuild_writes_feeds_with_the_rows_and_ends_after_the_last_vector() {
        use crate::embeddings::{IndexBuild, RebuildProgress};
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let url = "https://a.example/1";
        let xml = format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>news</id><title>News</title><updated>2026-01-01T00:00:00Z</updated><entry><id>e</id><title>E</title><updated>2026-01-01T00:00:00Z</updated><link rel="alternate" href="{url}"/></entry></feed>"#
        );
        let id = crate::atom::entry_ids(&crate::atom::parse_atom(&xml).unwrap()).remove(0);
        for (path, text) in [
            (crate::library::feed_path(library, "news"), xml),
            (
                crate::library::entry_path(library, &id),
                format!("---\nsource: {url}\ntitle: Saved\n---\nBody"),
            ),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let writer = crate::library_writer::LibraryWriter::start(
            library.into(),
            crate::library::acquire_lock(library).unwrap(),
        );
        let db = EmbeddingsDb::open_writer(library, &writer.lock())
            .await
            .unwrap();
        let (senders, queued) = Senders::for_maintenance_test();
        let (reporter, progress) = RebuildReporter::new(IndexBuild::new(2));

        recover_library(library, &db, &senders, &writer, None, Some(&reporter)).await;

        assert_eq!(
            db.find_entry_by_id(&id).await.unwrap().unwrap().feeds,
            ["news"]
        );
        assert_eq!(
            *progress.borrow(),
            RebuildProgress::Vectors { done: 0, total: 2 }
        );
        assert_eq!(db.count_pending_vectors().await.unwrap(), 2);
        let queued: Vec<_> = queued.drain().collect();
        let embeds = queued
            .iter()
            .filter(|message| matches!(message, Message::UpdateVector(_)))
            .count();
        assert_eq!(embeds, 2);
        assert!(
            !queued
                .iter()
                .any(|message| matches!(message, Message::ReconcileFeedMembers { .. })),
            "a queued snapshot could replace Feed changes saved later"
        );
        assert!(matches!(
            queued.last(),
            Some(Message::FinishRebuild { complete: true })
        ));

        // Quitting here leaves a build that the next start resumes at its vectors.
        let resumed = IndexBuild::find_unfinished(library, &db).await.unwrap();
        assert_eq!(resumed.unwrap().stage(), BuildStage::Vectors);

        // Quitting between two batches of rows leaves one that still lacks rows.
        BuildStage::Rows.save(library);
        let build = IndexBuild::find_unfinished(library, &db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(build.stage(), BuildStage::Rows);
        let added = crate::library::entry_path(library, "abcdef123456");
        std::fs::write(added, "---\nsource: https://a.example/2\ntitle: B\n---\n").unwrap();
        let (senders, queued) = Senders::for_maintenance_test();
        let (reporter, progress) = RebuildReporter::new(build);
        recover_library(library, &db, &senders, &writer, None, Some(&reporter)).await;
        assert_eq!(
            *progress.borrow(),
            RebuildProgress::Rows { done: 0, total: 3 },
            "one row and two vectors are missing"
        );
        assert!(matches!(
            queued.drain().last(),
            Some(Message::StartVectors { complete: true })
        ));
        assert_eq!(BuildStage::read(library), Some(BuildStage::Rows));

        BuildStage::clear(library);
        let routine = IndexBuild::find_unfinished(library, &db).await.unwrap();
        assert!(routine.is_none(), "routine recovery is not a build");
        writer.shutdown().await;
    }
}
