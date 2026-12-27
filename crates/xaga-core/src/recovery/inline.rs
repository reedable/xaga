//! The synchronous execute stage (CLI): run a full recovery and process the corrections in-process,
//! reporting what was embedded and deleted.

use std::path::Path;
use std::sync::Arc;

use crate::embeddings::pipeline::{
    update_entry_vector, update_feed_vector, update_topic_vector, upsert_feed_row, upsert_topic_row,
};
use crate::embeddings::{Embedder, EmbeddingsDb};
use crate::types::{Article, Entry, ListEntity, Topic};

use super::embeddings::scan_library;
use super::{CorrectionSink, ScanResidue};

/// Summary of a completed recovery run.
pub struct RecoveryReport {
    pub embedded: usize,
    pub deleted: usize,
    pub errors: Vec<String>,
}

/// Sink for the CLI path. The in-process embed work is async, so it can't run inside the sync walk
/// visitor; this collects the items and processes them after the walk completes.
#[derive(Default)]
struct InlineSink {
    topics: Vec<Topic>,
    entries: Vec<Entry>,
    articles: Vec<(Article, Vec<String>, crate::tags::AnnotationTagIds)>,
}

impl CorrectionSink for InlineSink {
    fn topic(&mut self, topic: Topic) {
        self.topics.push(topic);
    }

    fn entry(&mut self, entry: Entry) {
        self.entries.push(entry);
    }

    fn article(
        &mut self,
        article: Article,
        _tag_ids: Vec<String>,
        _annotation_tag_ids: crate::tags::AnnotationTagIds,
    ) {
        self.articles.push((article, _tag_ids, _annotation_tag_ids));
    }
}

/// Executes a full recovery: scans the filesystem and reconciles topics and articles against
/// LanceDB, applying the corrections (row and vector writes + deletes) in-process.
///
/// Designed to be called from the CLI (`xaga embeddings recover` / `reindex`).
/// In the Tauri app, use `dispatch::recover_library` in the embedding service instead.
pub async fn recover_library(
    library_dir: &Path,
    embedder: &Arc<Embedder>,
    db: &EmbeddingsDb,
    writer: &crate::library_writer::LibraryWriter,
) -> RecoveryReport {
    let mut report = RecoveryReport {
        embedded: 0,
        deleted: 0,
        errors: Vec::new(),
    };

    let mut sink = InlineSink::default();

    match scan_library(library_dir, db, &mut sink, Some(writer)).await {
        Ok(residue) => process_inline(library_dir, sink, residue, embedder, db, &mut report).await,
        Err(e) => report.errors.push(format!("scan_library failed: {e}")),
    }

    report
}

// Unlike `dispatch`, this processes the corrections inline (synchronously), after the walk.
// Intended for use in CLI, not GUI.
async fn process_inline(
    library_dir: &Path,
    sink: InlineSink,
    residue: ScanResidue,
    embedder: &Arc<Embedder>,
    db: &EmbeddingsDb,
    report: &mut RecoveryReport,
) {
    for id in &residue.to_delete {
        match db.delete_by_id(id).await {
            Ok(()) => report.deleted += 1,
            Err(e) => report.errors.push(format!("delete {id}: {e}")),
        }
    }

    // Recovery runs at startup; suppress change events to avoid flooding the UI.
    let (noop_unread_tx, _) = flume::unbounded::<Vec<Entry>>();
    let (noop_bookmarked_tx, _) = flume::unbounded::<Entry>();
    let (noop_annotation_tx, _) = flume::unbounded::<ListEntity>();

    // The domain object carries everything the row and vector writes need; no file is re-read here.
    for topic in &sink.topics {
        if let Err(e) = upsert_topic_row(topic, db).await {
            report
                .errors
                .push(format!("upsert topic {}: {e}", topic.id));

            continue;
        }

        match update_topic_vector(topic, embedder, db).await {
            Ok(_) => report.embedded += 1,
            Err(e) => report.errors.push(format!("embed topic {}: {e}", topic.id)),
        }
    }

    // After the Topic vectors above, so each article vector written below is scored.
    if let Err(error) = db.load_library_topics(library_dir).await {
        report.errors.push(format!("load Topics: {error}"));
    }

    for (article, tag_ids, annotation_tag_ids) in &sink.articles {
        if let Err(e) = crate::embeddings::pipeline::reconcile_entry_with_tag_changes(
            article,
            db,
            &noop_unread_tx,
            &noop_bookmarked_tx,
            &noop_annotation_tx,
            None,
            Some(tag_ids),
            Some(annotation_tag_ids),
        )
        .await
        {
            report
                .errors
                .push(format!("reconcile article {}: {e}", article.meta.id));

            continue;
        }

        match update_entry_vector(article, embedder, db, true).await {
            Ok(()) => report.embedded += 1,
            Err(e) => report
                .errors
                .push(format!("embed article {}: {e}", article.meta.id)),
        }
    }

    for entry in &sink.entries {
        if let Err(error) = crate::embeddings::pipeline::reconcile_snapshot(
            entry.into(),
            db,
            &noop_unread_tx,
            &noop_bookmarked_tx,
            &noop_annotation_tx,
            None,
            None,
            None,
        )
        .await
        {
            report
                .errors
                .push(format!("reconcile Entry {}: {error}", entry.id));
            continue;
        }
        match crate::embeddings::pipeline::update_snapshot_vectors(entry.into(), embedder, db, true)
            .await
        {
            Ok(()) => report.embedded += 1,
            Err(error) => report
                .errors
                .push(format!("embed Entry {}: {error}", entry.id)),
        }
    }

    if let Some(members) = &residue.feed_members {
        if let Err(error) = db.reconcile_feed_members(members).await {
            report.errors.push(format!("Feed membership: {error}"));
        }
    }

    if let Err(error) = db.reconcile_topic_members().await {
        report.errors.push(format!("Topic membership: {error}"));
    }

    for feed in &residue.to_embed_feeds {
        if let Err(error) = upsert_feed_row(feed, db).await {
            report
                .errors
                .push(format!("upsert feed {}: {error}", feed.id));
            continue;
        }
        match update_feed_vector(feed, embedder, db).await {
            Ok(()) => report.embedded += 1,
            Err(e) => report.errors.push(format!("embed feed {}: {e}", feed.id)),
        }
    }
}
