//! Routine recovery through the embedding service: it walks the library and queues a correction for
//! each entity as it is found, then deletes and the reverse-index rebuild. A build of the whole index
//! uses [`super::staged`] instead.

use std::path::Path;

use crate::embeddings::service::Senders;
use crate::embeddings::{EmbeddingsDb, Message, Payload, Tier};
use crate::types::{Article, Entry, Topic};

use super::RepairSink;
use super::embeddings::repair_startup_embeddings;

/// Queues the ID of each Topic and Entry to correct as it is walked. The service reads the file
/// again when the message runs, because the user can change the entity while it waits.
struct DispatchSink<'a> {
    senders: &'a Senders,
    topic_count: usize,
    article_count: usize,
}

impl DispatchSink<'_> {
    fn correct_entry(&mut self, id: String) {
        self.article_count += 1;
        self.senders
            .enqueue(Tier::Maintenance, Message::UpsertSavedEntry { id });
    }
}

impl RepairSink for DispatchSink<'_> {
    fn topic(&mut self, topic: Topic) {
        self.topic_count += 1;
        self.senders.enqueue(
            Tier::Maintenance,
            Message::UpsertSavedTopic { id: topic.id },
        );
    }

    fn entry(&mut self, entry: Entry) {
        self.correct_entry(entry.id);
    }

    fn article(&mut self, article: Article, _: Vec<String>, _: crate::tags::AnnotationTagIds) {
        self.correct_entry(article.meta.id);
    }
}

/// Walks the library and repairs the embeddings, streaming the corrections onto the service's tiers.
/// Lives here (the bridge), not in `embeddings`, so the filesystem reads it performs
/// (`repair_startup_embeddings`, `list_topics`) stay out of the indexing layer.
/// Driven by the service's control loop via `Message::StartRecovery`.
///
/// Topics are enqueued before articles so they index first. Recovery is system-initiated, so its
/// work rides the Maintenance tier (lowest precedence) — except topic embedding, which is always
/// dispatched at Interactive, per the priority definitions in the service's `run_loop`.
pub(crate) async fn dispatch_recovery(
    library_dir: &Path,
    db: &EmbeddingsDb,
    senders: &Senders,
    writer: &crate::library_writer::LibraryWriter,
    reconciled: Option<tokio::sync::oneshot::Sender<bool>>,
) {
    let mut sink = DispatchSink {
        senders,
        topic_count: 0,
        article_count: 0,
    };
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
    log::info!(
        "recovery: {} topics + {} articles repaired, {} feeds to repair, {} to delete",
        sink.topic_count,
        sink.article_count,
        residue.to_embed_feeds.len(),
        residue.to_delete.len(),
    );
    for feed in residue.to_embed_feeds {
        senders.enqueue(Tier::Maintenance, Message::Upsert(Payload::Feed(feed)));
    }

    // After the row repairs queued above, so rows they create get their Feeds too.
    if let Some(members) = residue.feed_members {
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

    // Answer once the row corrections queued above have been applied.
    if let Some(response) = reconciled {
        senders.enqueue(
            Tier::Maintenance,
            Message::ConfirmRecovery {
                complete: residue.complete,
                response,
            },
        );
    }

    // After all background work drains, compact + prune, then (re)build scalar indexes.
    senders.enqueue(Tier::Maintenance, Message::Compact);
    senders.enqueue(Tier::Maintenance, Message::EnsureIndexes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routine_recovery_queues_ids_instead_of_the_objects_it_read() {
        let (senders, queued) = Senders::for_maintenance_test();
        let mut sink = DispatchSink {
            senders: &senders,
            topic_count: 0,
            article_count: 0,
        };
        let entry = |id: &str| crate::types::Entry {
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
        };
        let article = Article {
            note: None,
            meta: entry("article"),
            content: String::new(),
            annotations: vec![],
            favicon: None,
        };
        sink.article(article, vec![], Default::default());
        sink.entry(entry("entry"));
        let ids: Vec<_> = queued
            .try_iter()
            .map(|message| match message {
                Message::UpsertSavedEntry { id } => id,
                _ => panic!("expected a saved Entry message"),
            })
            .collect();
        assert_eq!(ids, ["article", "entry"]);
    }
}
