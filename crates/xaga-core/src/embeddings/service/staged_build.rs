//! The two stages of a build of the whole index. First a scan streams the rows that are missing, and
//! then each row without a vector gets one. The service loop runs one batch or one vector at a time
//! and stays the only writer of the index.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use tokio::sync::oneshot;

use super::*;
use crate::domain::Knowable;
use crate::embeddings::pipeline::{annotation_checksum, annotation_embed_text, upsert_feed_row};
use crate::embeddings::row::{checksum, entry_embed_text, feed_embed_text};
use crate::embeddings::{EmbeddingEntry, PendingRow};
use crate::library_writer::LibraryWriter;
use crate::recovery::staged::{Found, ROW_BATCH, Scan};

/// Rows without a vector that are found at a time.
const VECTOR_PAGE: usize = 256;

/// What a correction needs to make rows match their files.
#[derive(Clone, Copy)]
pub(super) struct Index<'a> {
    pub db: &'a EmbeddingsDb,
    pub writer: &'a LibraryWriter,
    pub events: &'a Events,
}

impl Index<'_> {
    /// Makes the rows of one record match its saved file. An article's annotations are part of it.
    /// Returns false when the file could not be read or a row could not be written.
    async fn correct(&self, kind: Kind, id: &str) -> bool {
        let library = self.writer.library_dir();
        let mut failed = false;
        let result = match kind {
            Kind::Topic => match read_saved_topic(library, id, &mut failed).await {
                Some(topic) => upsert_topic_row(&topic, self.db).await,
                None => Ok(()),
            },
            Kind::Feed => match read_saved_feed(library, id).await {
                Ok(Some(feed)) => upsert_feed_row(&feed, self.db).await,
                Ok(None) => Ok(()),
                Err(error) => Err(error),
            },
            // Notes have no rows of their own.
            Kind::Note => Ok(()),
            Kind::Entry | Kind::Annotation => {
                reconcile_article_trash(self.writer, self.db, self.events, id)
                    .await
                    .map(|_| ())
            }
        };
        if let Err(error) = result {
            log::error!("index build: correcting a row failed: {error}");
            failed = true;
        }
        !failed
    }

    /// Computes the vector of one row from its file as it is now. Returns whether the row no
    /// longer waits for a vector, which is also so when it is gone.
    pub(super) async fn update_pending_vectors<F, Fut>(
        &self,
        pending: &PendingRow,
        embed: F,
    ) -> Result<bool, EmbeddingsError>
    where
        F: FnOnce(String, String) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<f32>, EmbeddingsError>>,
    {
        let mut corrected = false;
        loop {
            let Some(mut row) = self.db.find_entry_by_id(&pending.id).await? else {
                return Ok(true);
            };
            if row.vector.is_some() {
                return Ok(true);
            }
            let Some(source) = self.read_source(pending).await? else {
                return Ok(false);
            };
            if let Source::Text(input) = source
                && input.checksum == row.checksum
            {
                row.vector = Some(embed(input.title, input.body).await?);
                self.db.upsert(row).await?;
                return Ok(true);
            }
            // The file changed after the scan read it.
            let owner = match pending.kind {
                Kind::Annotation => &pending.reference,
                _ => &pending.id,
            };
            if corrected || !self.correct(pending.kind, owner).await {
                return Ok(false);
            }
            corrected = true;
        }
    }

    /// `None` when the file is gone or cannot be read.
    async fn read_source(&self, pending: &PendingRow) -> Result<Option<Source>, EmbeddingsError> {
        let library = self.writer.library_dir();
        let mut unreadable = false;
        Ok(match pending.kind {
            Kind::Entry => read_saved_entry(library, &pending.id, &mut unreadable)
                .await
                .map(|article| {
                    let body = entry_embed_text(&article.meta, &article.content).into_owned();
                    let title = article.meta.title_text();
                    Source::Text(Input {
                        checksum: checksum(&title, &body),
                        title,
                        body,
                    })
                }),
            Kind::Annotation => read_saved_entry(library, &pending.reference, &mut unreadable)
                .await
                .map(|article| {
                    let annotation = article.annotations.into_iter().find(|a| a.id == pending.id);
                    annotation.map_or(Source::Removed, |annotation| {
                        let (title, comment) = annotation_embed_text(&annotation);
                        Source::Text(Input {
                            checksum: annotation_checksum(&annotation),
                            title,
                            body: comment.unwrap_or_default(),
                        })
                    })
                }),
            Kind::Feed => read_saved_feed(library, &pending.id).await?.map(|feed| {
                let (title, body) = (feed.title_text(), feed_embed_text(&feed));
                Source::Text(Input {
                    checksum: checksum(&title, &body),
                    title,
                    body,
                })
            }),
            // Topic vectors run on the Interactive tier, and notes have no rows of their own.
            Kind::Topic | Kind::Note => None,
        })
    }
}

/// The text a vector is computed from, and the checksum of a row that holds it.
struct Input {
    title: String,
    body: String,
    checksum: String,
}

enum Source {
    Text(Input),
    /// The article no longer has the annotation.
    Removed,
}

/// The saved Feed as recovery reads it, or `None` when it is gone.
async fn read_saved_feed(
    library: &std::path::Path,
    id: &str,
) -> Result<Option<Feed>, EmbeddingsError> {
    use crate::persistence::feeds::{FeedError, FeedStateIds, read_feed};
    let saved = async {
        // Before the text, so that a later change makes the row differ from the file.
        let stamp = crate::fs::FileStamp::read(&crate::library::feed_path(library, id)).await?;
        let mut feed = read_feed(library, id, &FeedStateIds::default(), &HashSet::new()).await?;
        feed.file = Knowable::Known(stamp);
        Ok::<_, FeedError>(feed)
    };
    match saved.await {
        Ok(feed) => Ok(Some(feed)),
        Err(FeedError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(std::io::Error::other(error).into()),
    }
}

/// The first stage: adds the rows that the index lacks while a scan finds them.
pub(super) struct RowStage {
    scan: Scan,
    /// The index was empty, so every row comes from this stage or from a message.
    fresh: bool,
    /// Records that messages changed after the scan started. What the scan read of them can be
    /// older than their files, so their rows are corrected instead of added.
    touched: HashSet<String>,
    /// The latest articles of each Feed that changed after the scan started.
    feed_changes: HashMap<String, HashSet<String>>,
    /// Merges find their files through the index, so they wait until it is complete.
    deferred: Vec<(Tier, Message)>,
    reconciled: Option<oneshot::Sender<bool>>,
}

impl RowStage {
    pub(super) fn start(
        library_dir: PathBuf,
        index: Index<'_>,
        fresh: bool,
        progress: Option<RebuildReporter>,
        reconciled: Option<oneshot::Sender<bool>>,
    ) -> Self {
        let (db, writer) = (index.db.clone(), index.writer.clone());
        let scan = Scan::start(library_dir, db, writer, progress, ROW_BATCH);
        Self::receive(scan, fresh, reconciled)
    }

    fn receive(scan: Scan, fresh: bool, reconciled: Option<oneshot::Sender<bool>>) -> Self {
        Self {
            scan,
            fresh,
            touched: HashSet::new(),
            feed_changes: HashMap::new(),
            deferred: Vec::new(),
            reconciled,
        }
    }

    /// What the scan found next, or `None` once it has ended.
    pub(super) async fn next(&self) -> Option<Found> {
        self.scan.next().await
    }

    pub(super) async fn stop(self) {
        self.scan.stop().await;
    }

    /// Notes what a message changes, before it is handled. Returns the message unless it has to
    /// wait for the end of the stage.
    pub(super) fn admit(&mut self, tier: Tier, message: Message) -> Option<Message> {
        let touched = &mut self.touched;
        let mut touch = |id: &str| {
            touched.insert(id.to_owned());
        };
        match &message {
            Message::PreviewTagMerge { .. } | Message::BeginTagMerge { .. } => {
                self.deferred.push((tier, message));
                return None;
            }
            // Recorded with the Tags. The end of the stage continues every recorded change.
            Message::ContinueTagConversion { .. } | Message::DeleteTag { .. } => return None,
            Message::SetAnnotationTag(change) => touch(&change.entry_id),
            Message::SetEntryTag(change) => touch(&change.entry_id),
            Message::UpdateState { entity, .. } | Message::Delete { entity } => touch(&entity.id),
            Message::ReconcileBookmark { id, .. }
            | Message::ReconcileComment { id, .. }
            | Message::ReconcileArticleTrash { id, .. }
            | Message::UpsertSavedEntry { id }
            | Message::UpsertSavedTopic { id } => touch(id),
            Message::UpdateFeedMembers { id, members } => {
                self.feed_changes
                    .insert(id.clone(), members.iter().cloned().collect());
            }
            Message::Upsert(payload) => touch(payload.id()),
            Message::UpsertBatch(payloads) => payloads.iter().for_each(|p| touch(p.id())),
            Message::UpdateStateBatch { ids, .. } | Message::DeleteBatch { ids } => {
                ids.iter().for_each(|id| touch(id));
            }
            Message::ReconcileAnnotations { article } => touch(&article.meta.id),
            // These add no rows, and change none that the scan has yet to send.
            Message::ReconcileFeedMembers { .. }
            | Message::ReconcileTopicMembers
            | Message::UpdateVector(_)
            | Message::Compact
            | Message::CreateMissingIndexes
            | Message::ConfirmRecovery { .. }
            | Message::StartVectors { .. }
            | Message::FinishRebuild { .. }
            | Message::Recover { .. } => {}
        }
        Some(message)
    }

    /// Writes what the scan found. Returns false when a row could not be written.
    pub(super) async fn write(&self, found: Found, index: Index<'_>) -> bool {
        let mut rows = match found {
            Found::Stale(kind, id) => return index.correct(kind, &id).await,
            Found::Missing(rows) => rows,
        };
        // An annotation belongs to its article, and both are corrected together.
        let owner = |row: &EmbeddingEntry| match row.kind {
            Kind::Annotation => row.reference.clone(),
            _ => row.id.clone(),
        };
        let mut changed = HashMap::new();
        if !self.touched.is_empty() {
            for row in &rows {
                let owner = owner(row);
                if self.touched.contains(&row.id) || self.touched.contains(&owner) {
                    changed.insert(owner, row.kind);
                }
            }
            rows.retain(|row| !changed.contains_key(&owner(row)));
        }
        if !self.feed_changes.is_empty() {
            for row in rows.iter_mut().filter(|row| row.kind == Kind::Entry) {
                for (feed, articles) in &self.feed_changes {
                    row.feeds.retain(|id| id != feed);
                    if articles.contains(&row.id) {
                        row.feeds.push(feed.clone());
                    }
                }
                row.feeds.sort();
            }
        }
        let mut written = true;
        if let Err(error) = index.db.create_batch(rows).await {
            log::error!("index build: adding rows failed: {error}");
            written = false;
        }
        for (id, kind) in changed {
            written &= index.correct(kind, &id).await;
        }
        written
    }

    /// Ends the stage after the scan has ended, and queues what follows it. Returns false when the
    /// scan failed, so that nothing follows. `written` tells whether every row was written.
    pub(super) async fn finish(
        self,
        index: Index<'_>,
        senders: &Senders,
        correction_failed: &mut bool,
    ) -> bool {
        let mut residue = match self.scan.finish().await {
            Ok(residue) => residue,
            Err(error) => {
                log::error!("index build: the scan failed: {error}");
                if let Some(response) = self.reconciled {
                    let _ = response.send(false);
                }
                return false;
            }
        };
        let touched: Vec<String> = self.touched.into_iter().collect();

        // Not queued: a Feed change that is handled first would be undone.
        if let Some(mut members) = residue.feed_members.take() {
            for (feed, articles) in self.feed_changes {
                members
                    .values_mut()
                    .for_each(|feeds| feeds.retain(|id| *id != feed));
                for article in articles {
                    let feeds = members.entry(article).or_default();
                    feeds.push(feed.clone());
                    feeds.sort();
                }
            }
            let result = if self.fresh {
                // The other rows were written with their Feeds.
                index.db.replace_feeds(&touched, &members).await
            } else {
                index.db.reconcile_feed_members(&members).await.map(|_| ())
            };
            if let Err(error) = result {
                log::error!("index build: Feed membership failed: {error}");
                *correction_failed = true;
            }
        }

        if !residue.to_delete.is_empty() && !touched.is_empty() {
            let mut kept: HashSet<String> = HashSet::new();
            for id in touched {
                match index.db.filter_annotation_meta_by_article(&id).await {
                    Ok(annotations) => kept.extend(annotations.into_keys()),
                    Err(error) => {
                        log::error!("index build: reading annotations failed: {error}");
                        *correction_failed = true;
                        residue.to_delete.clear();
                    }
                }
                kept.insert(id);
            }
            residue.to_delete.retain(|id| !kept.contains(id));
        }

        if *correction_failed {
            // A change to a Tag would miss the files of the rows that are missing. Dropping a
            // merge refuses it, and recorded changes continue when the build has resumed.
            log::warn!("index build: Tag changes need a complete index");
        } else {
            for (tier, message) in self.deferred {
                senders.enqueue(tier, message);
            }
            match crate::tags::Tags::read(index.writer.library_dir()).await {
                Ok(tags) => {
                    let tags = tags.snapshot();
                    let merging = tags.merging.into_iter().map(|merge| merge.source_id);
                    for id in tags.deleting.into_iter().chain(merging) {
                        senders.enqueue(Tier::Maintenance, Message::ContinueTagConversion { id });
                    }
                }
                Err(error) => index.writer.report_tag_error(error.into()),
            }
        }

        let complete = residue.complete;
        let ids = residue.to_delete;
        senders.enqueue(Tier::Maintenance, Message::DeleteBatch { ids });
        if let Some(response) = self.reconciled {
            senders.enqueue(
                Tier::Maintenance,
                Message::ConfirmRecovery { complete, response },
            );
        }
        senders.enqueue(Tier::Maintenance, Message::StartVectors { complete });
        true
    }
}

pub(super) enum Next {
    Row(PendingRow),
    /// Topics without a vector. Their vectors run on the Interactive tier.
    Topics(Vec<String>),
    Ended,
}

/// The second stage: finds the rows without a vector in the index, a page at a time.
pub(super) struct VectorStage {
    /// Whether the first stage read every file.
    complete: bool,
    page_size: usize,
    page: VecDeque<PendingRow>,
    is_last_page: bool,
    /// Rows visited in this pass that still wait. The next page starts after them.
    unfinished: usize,
    finished: usize,
    is_first_pass: bool,
}

impl VectorStage {
    pub(super) fn new(complete: bool) -> Self {
        Self {
            complete,
            page_size: VECTOR_PAGE,
            page: VecDeque::new(),
            is_last_page: false,
            unfinished: 0,
            finished: 0,
            is_first_pass: true,
        }
    }

    /// What to do next. A pass can miss rows, because others leave the list while it advances.
    /// Another pass follows only one that finished a row, so rows that always fail do not repeat
    /// without end.
    pub(super) async fn next(&mut self, db: &EmbeddingsDb) -> Result<Next, EmbeddingsError> {
        loop {
            if let Some(row) = self.page.pop_front() {
                return Ok(Next::Row(row));
            }
            if self.is_last_page {
                if self.finished == 0 {
                    return Ok(Next::Ended);
                }
                self.unfinished = 0;
                self.finished = 0;
                self.is_first_pass = false;
            }
            let rows = db.pending_rows(self.page_size, self.unfinished).await?;
            self.is_last_page = rows.len() < self.page_size;
            let (topics, rows): (Vec<_>, Vec<_>) =
                rows.into_iter().partition(|row| row.kind == Kind::Topic);
            self.page = rows.into();
            if !topics.is_empty() {
                self.unfinished += topics.len();
                return Ok(Next::Topics(topics.into_iter().map(|row| row.id).collect()));
            }
        }
    }

    /// Records whether the visited row no longer waits. Returns whether progress counts it.
    pub(super) fn record(&mut self, kind: Kind, finished: bool) -> bool {
        if finished {
            self.finished += 1;
        } else {
            self.unfinished += 1;
        }
        self.is_first_pass && matches!(kind, Kind::Entry | Kind::Feed)
    }

    /// Queues what follows the last vector.
    pub(super) fn finish(self, senders: &Senders) {
        let complete = self.complete;
        for message in [
            // Scores rows against the Topics whose scoring did not finish. Each written vector
            // and each Topic change otherwise keeps membership current.
            Message::ReconcileTopicMembers,
            Message::Compact,
            Message::CreateMissingIndexes,
            Message::FinishRebuild { complete },
        ] {
            senders.enqueue(Tier::Maintenance, message);
        }
    }
}

#[cfg(test)]
pub(crate) mod measure;
#[cfg(test)]
mod tests;
