//! The service-driven apply stage: walk-and-repair, streaming each entity's correction onto the
//! embedding service's tiers as it is found (fresh recovery bulk-inserts instead), plus feed
//! embedding, deletes, and the reverse-index rebuild.

use std::path::Path;
use std::sync::Arc;

use crate::embeddings::pipeline::{
    annotation_embedding_entry, embed_feed, reconcile_topic_membership,
};
use crate::embeddings::service::Senders;
use crate::embeddings::{Embedder, EmbeddingEntry, EmbeddingsDb, EmbeddingsError, Job, Tier};
use crate::types::{Article, Topic};

use super::RepairSink;
use super::embeddings::repair_startup_embeddings;

/// Sink for the service path. Incremental recovery enqueues a per-entity `Upsert` as each entity is
/// walked, so memory stays bounded. Fresh recovery (empty table) instead collects rows for the fast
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
    topic_count: usize,
    article_count: usize,
}

impl<'a> DispatchSink<'a> {
    fn new(fresh: bool, senders: &'a Senders) -> Self {
        Self {
            senders,
            fresh: fresh.then(|| (Vec::new(), Vec::new())),
            topic_count: 0,
            article_count: 0,
        }
    }

    /// Fresh recovery only: bulk-insert the collected rows and queue their embeds. A no-op when
    /// incremental (already enqueued during the walk). Topics first so they embed before articles.
    /// Returns whether every batch was written.
    async fn flush(&mut self, db: &EmbeddingsDb) -> bool {
        let failed = std::cell::Cell::new(false);
        if let Some((topics, articles)) = self.fresh.take() {
            let write = async |rows| {
                let result = db.add_batch(rows).await;
                failed.set(failed.get() || result.is_err());
                result
            };
            let enqueue = |tier, job| self.senders.enqueue(tier, job);
            bulk_insert_topics(topics, write, enqueue).await;
            bulk_insert_articles(articles, write, enqueue).await;
        }
        !failed.get()
    }
}

impl RepairSink for DispatchSink<'_> {
    fn topic(&mut self, topic: Topic) {
        self.topic_count += 1;
        match &mut self.fresh {
            Some((topics, _)) => topics.push(topic),
            None => self
                .senders
                .enqueue(Tier::Maintenance, Job::UpsertTopic { topic }),
        }
    }

    fn article(
        &mut self,
        article: Article,
        tag_ids: Vec<String>,
        annotation_tag_ids: crate::tags::AnnotationTagIds,
    ) {
        self.article_count += 1;
        match &mut self.fresh {
            Some((_, articles)) => articles.push((article, tag_ids, annotation_tag_ids)),
            None => self.senders.enqueue(
                Tier::Maintenance,
                Job::UpsertEntry {
                    article,
                    tag_ids,
                    annotation_tag_ids,
                },
            ),
        }
    }
}

/// Walks the library and repairs the embeddings, streaming the corrections onto the service's tiers.
/// Lives here (the bridge), not in `embeddings`, so the filesystem reads it performs
/// (`repair_startup_embeddings`, `list_topics`) stay out of the indexing layer.
/// Driven by the service's control loop via `Job::StartRecovery`.
///
/// Topics are enqueued before articles so they index first. Recovery is system-initiated, so its
/// work rides the Maintenance tier (lowest precedence) — except topic embedding, which is always
/// dispatched at Interactive, per the priority definitions in the service's `run_loop`.
pub(crate) async fn dispatch_recovery(
    library_dir: &Path,
    db: &EmbeddingsDb,
    embedder: &Arc<Embedder>,
    senders: &Senders,
    writer: &crate::library_writer::LibraryWriter,
    reconciled: Option<tokio::sync::oneshot::Sender<bool>>,
) {
    // Compact the DB before queuing any new work to clear version files accumulated during
    // previous sessions. Without this, Lance's auto-cleanup fires mid-upsert and blocks the loop.
    db.compact_and_report(
        "recovery: pre-recovery compact starting",
        "recovery: pre-recovery compact failed",
    )
    .await;

    // Capture emptiness before any inserts, so a fresh post-reset recovery can use the fast
    // bulk-insert path instead of per-row upserts.
    let fresh = db.count().await.unwrap_or(1) == 0;

    let mut sink = DispatchSink::new(fresh, senders);

    let residue = match repair_startup_embeddings(library_dir, db, &mut sink, writer).await {
        Ok(residue) => residue,
        Err(e) => {
            log::error!("recovery: repair_startup_embeddings failed: {e}");
            if let Some(response) = reconciled {
                let _ = response.send(false);
            }
            return;
        }
    };

    // Fresh recovery: flush the collected rows via the bulk path. Incremental already streamed.
    let mut complete = sink.flush(db).await && residue.complete;

    log::info!(
        "recovery: {} topics + {} articles repaired, {} feeds to embed, {} to delete",
        sink.topic_count,
        sink.article_count,
        residue.to_embed_feeds.len(),
        residue.to_delete.len(),
    );

    // Embed feed rows synchronously (few; run here in the bridge).
    for feed in &residue.to_embed_feeds {
        if let Err(e) = embed_feed(feed, embedder, db).await {
            log::error!("recovery: embed feed {}: {e}", feed.id);
            complete = false;
        }
    }

    // All deletes (entities + stale feed rows) as a single batch (one LanceDB version).
    senders.enqueue(
        Tier::Maintenance,
        Job::DeleteBatch {
            ids: residue.to_delete,
        },
    );

    // Rebuild the member→topic reverse index from the topic files. Unconditional: a
    // membership-only change doesn't alter a member's checksum, so repair_startup_embeddings
    // would skip it. Bounded by drift via the topic-row `items` base.
    match crate::persistence::topics::list_topics(library_dir).await {
        Ok(topics) => {
            for topic in &topics {
                let member_ids: Vec<String> =
                    topic.members.iter().map(|i| i.id().to_string()).collect();

                if let Err(e) = reconcile_topic_membership(db, &topic.id, &member_ids).await {
                    log::error!(
                        "recovery: reverse-index reconcile for topic {} failed: {e}",
                        topic.id
                    );
                    complete = false;
                }
            }
        }
        Err(e) => {
            log::error!("recovery: list_topics for reverse-index rebuild failed: {e}");
            complete = false;
        }
    }

    // A fresh recovery has already inserted its rows; only vectors are queued.
    // Otherwise answer once the row corrections queued above have been applied.
    if let Some(response) = reconciled {
        if fresh {
            let _ = response.send(complete);
        } else {
            senders.enqueue(
                Tier::Maintenance,
                Job::ConfirmRecovery { complete, response },
            );
        }
    }

    // After all background work drains, compact + prune, then (re)build scalar indexes.
    senders.enqueue(Tier::Maintenance, Job::Compact);
    senders.enqueue(Tier::Maintenance, Job::EnsureIndexes);
}

/// Batch size for the fresh-recovery bulk inserts. Safe only when the table has no pre-existing
/// rows for these ids (a fresh post-reset recovery).
const BULK_BATCH: usize = 1024;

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
        log::error!("{operation}: add_batch failed: {e}");
    }
}

/// Builds each article's row plus its pending annotation rows and queues the carried Article.
async fn bulk_insert_articles(
    articles: Vec<(Article, Vec<String>, crate::tags::AnnotationTagIds)>,
    write: impl AsyncFnMut(Vec<EmbeddingEntry>) -> Result<(), EmbeddingsError>,
    mut enqueue: impl FnMut(Tier, Job),
) {
    bulk_insert_rows(
        articles,
        "bulk_insert_articles",
        write,
        |(article, tags, annotation_tag_ids), rows| {
            rows.push(EmbeddingEntry::from_article(&article, None, tags));

            for annotation in &article.annotations {
                let mut row = annotation_embedding_entry(&article, annotation, Vec::new(), None);
                row.tags = annotation_tag_ids
                    .get(&annotation.id)
                    .cloned()
                    .unwrap_or_default();
                rows.push(row);
            }

            enqueue(Tier::Maintenance, Job::EmbedEntry { article });
        },
    )
    .await;
}

/// Builds each Topic's row and queues the carried Topic.
async fn bulk_insert_topics(
    topics: Vec<Topic>,
    write: impl AsyncFnMut(Vec<EmbeddingEntry>) -> Result<(), EmbeddingsError>,
    mut enqueue: impl FnMut(Tier, Job),
) {
    bulk_insert_rows(topics, "bulk_insert_topics", write, |topic, rows| {
        rows.push(EmbeddingEntry::from_topic(&topic, None));
        // Topic embeddings stay Interactive even when scheduled by recovery.
        enqueue(Tier::Interactive, Job::EmbedTopic { topic });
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
                description: None,
                threshold: None,
                is_pinned: false,
                entry_count: 0,
                unread_count: 0,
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
                let Job::EmbedTopic { topic } = job else {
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
            is_trashed: false,
            note: None,
            meta: Entry {
                has_saved_associations: false,
                id: id.into(),
                tags: None,
                url: "https://example.test/article".into(),
                title: "Article".into(),
                created_at: "2026-01-01T00:00:00Z".into(),
                updated_at: None,
                published_at: None,
                description: None,
                is_unread: false,
                is_pinned: false,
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
                let Job::EmbedEntry { article } = job else {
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
}
