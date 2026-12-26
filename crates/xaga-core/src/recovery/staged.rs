//! The scan behind a build of the whole index. It runs in its own task and sends what the index
//! lacks to the embedding service, which writes it. The channel is bounded, so the scan waits for
//! the service instead of collecting the library in memory.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::embeddings::pipeline::annotation_embedding_entry;
use crate::embeddings::{EmbeddingEntry, EmbeddingsDb, EmbeddingsError, RebuildReporter};
use crate::library_writer::LibraryWriter;
use crate::types::{Article, Entry, Feed, Kind, Topic};

use super::embeddings::repair_startup_embeddings;
use super::{RepairResidue, RepairSink};

/// Rows in one insert. Smaller batches make more commits, which slowed the inserts and the app's
/// reads. See docs/architecture/runtime/design_scale.md.
pub(crate) const ROW_BATCH: usize = 4096;

/// What the scan found that the index lacks.
pub(crate) enum Found {
    /// Rows for records that have none. An article and its annotations are never split.
    Missing(Vec<EmbeddingEntry>),
    /// A record whose row differs from its file. The service reads the file again.
    Stale(Kind, String),
}

/// Collects rows into batches and drops the records they came from.
pub(crate) struct StagedSink {
    found: flume::Sender<Found>,
    rows: Vec<EmbeddingEntry>,
    batch: usize,
    /// Each article's Feeds, so that its row is written with them.
    pub(super) feed_members: Option<HashMap<String, Vec<String>>>,
    progress: Option<RebuildReporter>,
}

impl StagedSink {
    fn new(found: flume::Sender<Found>, progress: Option<RebuildReporter>, batch: usize) -> Self {
        Self {
            found,
            rows: Vec::new(),
            batch,
            feed_members: None,
            progress,
        }
    }

    /// Counts a file that was read, whether or not the index lacks it.
    pub(super) fn record_read(&self) {
        if let Some(progress) = &self.progress {
            progress.record_row();
        }
    }

    pub(super) fn stale(&mut self, kind: Kind, id: String) {
        self.send(Found::Stale(kind, id));
    }

    pub(super) fn feed(&mut self, feed: &Feed) {
        self.push(EmbeddingEntry::from_feed(feed, None));
        self.flush_full();
    }

    fn push(&mut self, row: EmbeddingEntry) {
        self.rows.push(row);
    }

    fn push_entry(&mut self, mut row: EmbeddingEntry) {
        if let Some(feeds) = self.feed_members.as_ref().and_then(|all| all.get(&row.id)) {
            row.feeds.clone_from(feeds);
        }
        self.push(row);
    }

    fn flush_full(&mut self) {
        if self.rows.len() >= self.batch {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if !self.rows.is_empty() {
            let rows = std::mem::take(&mut self.rows);
            self.send(Found::Missing(rows));
        }
    }

    /// Waits while the channel is full. The walk's visitors cannot await, and the scan has a
    /// thread of its own. Once the service has stopped receiving, the scan is about to be stopped.
    fn send(&self, found: Found) {
        let _ = self.found.send(found);
    }
}

impl RepairSink for StagedSink {
    fn topic(&mut self, topic: Topic) {
        self.push(EmbeddingEntry::from_topic(&topic, None));
        self.flush_full();
    }

    fn entry(&mut self, entry: Entry) {
        let tags = entry.tag_ids.as_deref().unwrap_or_default().to_vec();
        self.push_entry(EmbeddingEntry::from_entry(&entry, "", None, tags));
        self.flush_full();
    }

    fn article(
        &mut self,
        article: Article,
        tag_ids: Vec<String>,
        mut annotation_tag_ids: crate::tags::AnnotationTagIds,
    ) {
        let mut row = EmbeddingEntry::from_article(&article, None, tag_ids);
        row.entities = article.annotations.iter().map(|a| a.id.clone()).collect();
        self.push_entry(row);
        for annotation in &article.annotations {
            let mut row = annotation_embedding_entry(&article.meta, annotation, Vec::new(), None);
            row.tags = annotation_tag_ids
                .remove(&annotation.id)
                .unwrap_or_default();
            self.push(row);
        }
        self.flush_full();
    }

    fn staged(&mut self) -> Option<&mut StagedSink> {
        Some(self)
    }
}

/// A scan that is running. Dropping it stops the scan at the next file.
pub(crate) struct Scan {
    found: flume::Receiver<Found>,
    _stop: tokio::sync::oneshot::Sender<()>,
    task: tokio::task::JoinHandle<Result<RepairResidue, EmbeddingsError>>,
}

impl Scan {
    /// `batch` is the number of rows after which they are sent.
    pub(crate) fn start(
        library_dir: PathBuf,
        db: EmbeddingsDb,
        writer: LibraryWriter,
        progress: Option<RebuildReporter>,
        batch: usize,
    ) -> Self {
        // One batch waits here while the scan fills the next and the service writes another.
        let (sender, found) = flume::bounded(1);
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let runtime = tokio::runtime::Handle::current();
        let task = tokio::task::spawn_blocking(move || {
            runtime.block_on(async move {
                let mut sink = StagedSink::new(sender, progress, batch);
                let scan = repair_startup_embeddings(&library_dir, &db, &mut sink, &writer);
                let residue = tokio::select! {
                    biased;
                    _ = stopped => {
                        return Err(std::io::Error::other("the scan was stopped").into());
                    }
                    residue = scan => residue?,
                };
                sink.flush();
                Ok(residue)
            })
        });
        Self {
            found,
            _stop: stop,
            task,
        }
    }

    /// The next thing the index lacks, or `None` once the scan has ended.
    pub(crate) async fn next(&self) -> Option<Found> {
        self.found.recv_async().await.ok()
    }

    /// Call after [`Self::next`] has returned `None`.
    pub(crate) async fn finish(self) -> Result<RepairResidue, EmbeddingsError> {
        self.task
            .await
            .map_err(|error| EmbeddingsError::from(std::io::Error::other(error)))?
    }

    /// Stops the scan and waits until it no longer uses the library.
    pub(crate) async fn stop(self) {
        let Self { found, _stop, task } = self;
        drop((found, _stop));
        let _ = task.await;
    }
}
