use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::types::{Entry, Kind, ListEntity};

/// Indicates whether the app should restart or exit after the service drains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownReason {
    Exit,
    Restart,
}

use crate::types::{Article, Feed, Topic};

pub(crate) mod staged_build;

use staged_build::{Index, Next, RowStage, VectorStage};

use super::model::{Embedder, load_default_embedder};
use super::pipeline::{
    update_entry_state, update_feed_vector, update_topic_vector, upsert_topic_row,
};
use super::rebuild::{BuildStage, IndexBuild, RebuildProgress, RebuildReporter};
use super::{EmbeddingsDb, EmbeddingsError};
use crate::fs::FileLock;

/// A reference to a library entity: its id plus what kind it is, so the consumer
/// never has to probe LanceDB to learn what it is handling.
#[derive(Debug, Clone)]
pub struct EntityRef {
    pub id: String,
    pub kind: Kind,
}

impl EntityRef {
    pub fn new(id: impl Into<String>, kind: Kind) -> Self {
        Self {
            id: id.into(),
            kind,
        }
    }
}

/// New cached state for a `UpdateState` write-through. A `None` field leaves that
/// column unchanged.
#[derive(Debug, Clone, Default)]
pub struct StatePatch {
    pub is_unread: Option<bool>,
    /// `None` leaves color unchanged; `Some(None)` removes the marking.
    pub color: Option<Option<String>>,
    pub is_favorite: Option<bool>,
}

/// The unit of work for the embedding service: a semantic action plus (where
/// relevant) the entity it acts on. The tier a `Message` is enqueued on — not the
/// variant — sets its priority, so the same action may ride different tiers
/// (e.g. `UpdateVector(Payload::Article(...))` on Regular from a live save, Maintenance from recovery).
pub enum Message {
    SetAnnotationTag(crate::tags::AnnotationTagChange),
    SetEntryTag(crate::tags::EntryTagChange),
    /// Count populations and reserve the explicit merge in the cache write order.
    /// Report which identity a merge would retire, in cache write order.
    PreviewTagMerge {
        source: String,
        destination: String,
        response: tokio::sync::oneshot::Sender<Result<String, crate::library_writer::WriterError>>,
    },
    BeginTagMerge {
        source: String,
        destination: String,
        confirmed: Option<crate::tags::MergeImpact>,
        response: tokio::sync::oneshot::Sender<
            Result<crate::tags::TagSnapshot, crate::library_writer::WriterError>,
        >,
    },
    ContinueTagConversion {
        id: String,
    },
    /// Continue a committed deletion, one durable file/index batch per turn.
    DeleteTag {
        id: String,
    },
    // ── Non-embedding CRUD & state updates (no ONNX) ──
    /// Write-through state update from a user action. Carries the new value(s);
    /// the consumer applies them and emits the UI change event — no file read.
    UpdateState {
        entity: EntityRef,
        state: StatePatch,
    },
    /// Publish a saved bookmark, creating the Entry row when needed, before replying.
    ReconcileBookmark {
        id: String,
        color: Option<String>,
        response: tokio::sync::oneshot::Sender<Result<(), EmbeddingsError>>,
    },
    /// Record whether a saved article has a comment, creating its row when needed.
    ReconcileComment {
        id: String,
        has_comment: bool,
    },
    /// Reconcile the index with the Article's current authoritative location.
    ReconcileArticleTrash {
        id: String,
        response: tokio::sync::oneshot::Sender<Result<(), EmbeddingsError>>,
    },
    /// Record that the Feed `id`'s `.atom` lists exactly `members`, as article IDs.
    /// An empty list removes the Feed from every row, as when the Feed is deleted.
    UpdateFeedMembers {
        id: String,
        members: Vec<String>,
    },
    /// Give every Entry row the Feeds that `members`, read from every `.atom`, lists
    /// for it: article ID to sorted Feed IDs.
    ReconcileFeedMembers {
        members: std::collections::HashMap<String, Vec<String>>,
    },
    /// Give every Entry and annotation row the Topics its vector belongs to.
    ReconcileTopicMembers,
    /// Reconcile the entity row before scheduling vector work.
    Upsert(Payload),
    /// Reconcile the row of a saved Entry with its file, read when the message runs.
    /// A change saved while the message waited is kept.
    UpsertSavedEntry {
        id: String,
    },
    /// Reconcile the row of a saved Topic with its file, read when the message runs.
    UpsertSavedTopic {
        id: String,
    },
    /// Reconcile multiple rows. Article runs are written in bounded batches.
    UpsertBatch(Vec<Payload>),
    /// Copy the saved reading state and color of many Entries to their rows. The
    /// values are read from the files when the job runs: a later change can be saved
    /// and queued before this job is. `response` fires when the rows are written.
    UpdateStateBatch {
        ids: Vec<String>,
        response: Option<tokio::sync::oneshot::Sender<()>>,
    },
    /// Reconcile an entry's annotation rows (embedder-free) from the carried `Article`.
    ReconcileAnnotations {
        article: Article,
    },
    /// Precise reverse-index delta the producer already knows (single member).
    Delete {
        entity: EntityRef,
    },

    // ── Embedding (ONNX vector compute) ──
    /// Embed the entity and update its row, if the row is pending and still matches the input.
    UpdateVector(Payload),

    // ── Maintenance ──
    /// Bulk-delete a batch of ids in one LanceDB operation (one version, not N).
    DeleteBatch {
        ids: Vec<String>,
    },
    /// Compact + prune the DB.
    Compact,
    /// Build scalar indexes once rows are populated.
    CreateMissingIndexes,

    /// Answers whether the recovery queued ahead of it reconciled every record.
    ConfirmRecovery {
        complete: bool,
        response: tokio::sync::oneshot::Sender<bool>,
    },

    /// Starts the second stage of a build. `complete` tells whether the first one read
    /// every file.
    StartVectors {
        complete: bool,
    },

    /// Ends the build whose last vector was written.
    FinishRebuild {
        complete: bool,
    },

    // ── Control: loop control flow ──
    Recover {
        library_dir: PathBuf,
        reconciled: Option<tokio::sync::oneshot::Sender<bool>>,
        /// Reports progress while recovery fills an empty index or resumes filling one.
        rebuild: Option<RebuildReporter>,
    },
}

/// Most Entries a batch job writes per database commit.
pub const INDEX_BATCH_SIZE: usize = 64;

/// Entity snapshots carried by indexing actions.
#[derive(Debug)]
pub enum Payload {
    Article(Article),
    Entry(crate::types::Entry),
    Topic(Topic),
    Feed(Feed),
}

impl Payload {
    fn id(&self) -> &str {
        match self {
            Self::Article(article) => &article.meta.id,
            Self::Entry(entry) => &entry.id,
            Self::Topic(topic) => &topic.id,
            Self::Feed(feed) => &feed.id,
        }
    }
}

/// Priority tiers. A `Message` is enqueued onto exactly one tier; the loop drains
/// strictly Control > Interactive > Regular > Maintenance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Control,
    Interactive,
    Regular,
    Maintenance,
}

impl Tier {
    /// Helper for entry embeds only: given the tier an `Upsert` arrived on, the tier its
    /// deferred `UpdateVector(Payload::Article(...))` follow-up rides — one step toward Maintenance, floored there
    /// (Control/Interactive → Regular; Regular/Maintenance → Maintenance). This is a convenience,
    /// not the routing authority, and topic embedding does not use it (topics are always
    /// Interactive — see the collection upsert handler in `handle_job`).
    fn vector_tier(self) -> Tier {
        match self {
            Tier::Control | Tier::Interactive => Tier::Regular,
            Tier::Regular | Tier::Maintenance => Tier::Maintenance,
        }
    }
}

/// The four tier senders, bundled so producers — and the loop's own follow-up
/// enqueues — route by `Tier` through one place. `pub(crate)` so the recovery bridge can
/// enqueue work onto the service tiers.
#[derive(Clone)]
pub(crate) struct Senders {
    control: flume::Sender<Message>,
    interactive: flume::Sender<Message>,
    regular: flume::Sender<Message>,
    maintenance: flume::Sender<Message>,
}

impl Senders {
    /// Senders whose Maintenance messages the test receives. Other tiers are discarded.
    #[cfg(test)]
    pub(crate) fn for_maintenance_test() -> (Self, flume::Receiver<Message>) {
        let (maintenance, queued) = flume::unbounded();
        let senders = Self {
            control: flume::unbounded().0,
            interactive: flume::unbounded().0,
            regular: flume::unbounded().0,
            maintenance,
        };
        (senders, queued)
    }

    pub(crate) fn enqueue(&self, tier: Tier, job: Message) {
        let tx = match tier {
            Tier::Control => &self.control,
            Tier::Interactive => &self.interactive,
            Tier::Regular => &self.regular,
            Tier::Maintenance => &self.maintenance,
        };
        let _ = tx.send(job);
    }
}

/// Outbound UI-notification senders, threaded into the job handlers.
#[derive(Clone)]
struct Events {
    unread: flume::Sender<Vec<Entry>>,
    bookmarked: flume::Sender<Entry>,
    annotation: flume::Sender<ListEntity>,
}

/// Owns the `EmbeddingsDb` and `Embedder`; runs the embedding loop.
///
/// The Tauri layer creates one `EmbeddingService` per library and enqueues work
/// via `enqueue()` / `job_sender()`.  All LanceDB interactions live inside this
/// service — nothing outside needs to know LanceDB exists.
///
/// The service holds the library's `FileLock` for its entire lifetime.
/// Dropping the service (or calling `shutdown()`) releases the lock so the
/// next launch can acquire it.
pub struct EmbeddingService {
    senders: Senders,
    done_rx: flume::Receiver<()>,
    shutdown: Arc<tokio::sync::Notify>,
    priority_drained_rx: flume::Receiver<()>,
    background_drained_rx: flume::Receiver<()>,
    unread_changed_rx: flume::Receiver<Vec<Entry>>,
    bookmarked_changed_rx: flume::Receiver<Entry>,
    annotation_changed_rx: flume::Receiver<ListEntity>,
    restart_requested: Arc<AtomicBool>,
    embedder: Arc<Embedder>,
    // A read handle sharing the loop's write-handle inner; handed to the app via `read_handle()`.
    read_db: EmbeddingsDb,
    // Held for the service's lifetime (shared with the app's LibraryHandle, which holds it
    // from startup); the flock releases when the last holder drops.
    _lock: std::sync::Arc<FileLock>,
}

/// A recovery pass that was enqueued.
pub struct Recovery {
    reconciled: tokio::sync::oneshot::Receiver<bool>,
    /// The progress of the build that the pass finishes. It closes early if the service
    /// ends first.
    pub progress: Option<tokio::sync::watch::Receiver<RebuildProgress>>,
}

impl Recovery {
    /// Waits as [`EmbeddingService::recover`] does.
    pub async fn reconciled(self) -> bool {
        self.reconciled.await.unwrap_or(false)
    }
}

impl EmbeddingService {
    /// Opens (or creates) the embeddings DB, loads the model, and starts the
    /// background loop.  Fails if the model files are missing.
    ///
    /// The writer supplies the library write right and serializes definitions
    /// discovered by recovery. The service retains the writer and a shared lock
    /// for its lifetime, so it cannot run unlocked.
    pub async fn start(
        writer: crate::library_writer::LibraryWriter,
    ) -> Result<Self, EmbeddingsError> {
        let embedder = load_default_embedder().await?;
        Self::start_with_model(writer, embedder).await
    }

    /// Starts with a query model already loaded and verified by the caller.
    pub async fn start_with_model(
        writer: crate::library_writer::LibraryWriter,
        embedder: Arc<Embedder>,
    ) -> Result<Self, EmbeddingsError> {
        let lock = writer.lock();
        let service_embedder = Arc::clone(&embedder);

        let mut db = EmbeddingsDb::open_writer(writer.location(), lock.as_ref()).await?;
        db.set_mutation_ownership(writer.ownership());
        // A clone shares the same underlying table state; handed to the app as its read handle so
        // reads see the service's writes (and the post-compaction reload) without a per-read reload.
        let read_db = db.clone();

        let (control_tx, control_rx) = flume::unbounded::<Message>();
        let (interactive_tx, interactive_rx) = flume::unbounded::<Message>();
        let (regular_tx, regular_rx) = flume::unbounded::<Message>();
        let (maintenance_tx, maintenance_rx) = flume::unbounded::<Message>();
        let (priority_drained_tx, priority_drained_rx) = flume::unbounded::<()>();
        let (background_drained_tx, background_drained_rx) = flume::unbounded::<()>();
        let (unread_changed_tx, unread_changed_rx) = flume::unbounded();
        let (bookmarked_changed_tx, bookmarked_changed_rx) = flume::unbounded::<Entry>();
        let (annotation_changed_tx, annotation_changed_rx) = flume::unbounded::<ListEntity>();

        let senders = Senders {
            control: control_tx,
            interactive: interactive_tx,
            regular: regular_tx,
            maintenance: maintenance_tx,
        };
        let loop_senders = senders.clone();
        let events = Events {
            unread: unread_changed_tx,
            bookmarked: bookmarked_changed_tx,
            annotation: annotation_changed_tx,
        };

        let restart_requested = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(tokio::sync::Notify::new());
        let loop_shutdown = Arc::clone(&shutdown);
        let (done_tx, done_rx) = flume::bounded::<()>(1);

        std::thread::Builder::new()
            .name("embedding-service".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("failed to build embedding runtime");

                rt.block_on(async move {
                    log::info!("embedding service: run_loop starting");

                    run_loop(
                        loop_shutdown,
                        control_rx,
                        interactive_rx,
                        regular_rx,
                        maintenance_rx,
                        loop_senders,
                        priority_drained_tx,
                        background_drained_tx,
                        events,
                        embedder,
                        db,
                        writer,
                    )
                    .await;

                    log::warn!("embedding service: run_loop exited");
                });

                let _ = done_tx.send(());
            })?;

        Ok(Self {
            senders,
            done_rx,
            shutdown,
            priority_drained_rx,
            background_drained_rx,
            unread_changed_rx,
            bookmarked_changed_rx,
            annotation_changed_rx,
            restart_requested,
            embedder: service_embedder,
            read_db,
            _lock: lock,
        })
    }

    /// Returns a read handle that shares the service's underlying table state. Reads through it see
    /// the service's writes and the synchronous post-compaction reload without any per-read reload.
    pub fn read_handle(&self) -> EmbeddingsDb {
        self.read_db.clone()
    }

    /// Enqueues a job onto the given priority tier. The tier *is* the priority;
    /// the same job may be enqueued on different tiers. This is the single
    /// producer surface used by the command layer.
    pub fn enqueue(&self, tier: Tier, job: Message) {
        self.senders.enqueue(tier, job);
    }

    /// Returns a receiver that fires once each time the priority queue drains to empty.
    pub fn subscribe_to_priority_drained(&self) -> flume::Receiver<()> {
        self.priority_drained_rx.clone()
    }

    /// Returns a receiver that fires once each time the background queue drains to empty.
    pub fn subscribe_to_background_drained(&self) -> flume::Receiver<()> {
        self.background_drained_rx.clone()
    }

    /// Returns a receiver that fires when an entry's is_unread state changes.
    pub fn subscribe_to_unread_changed(&self) -> flume::Receiver<Vec<Entry>> {
        self.unread_changed_rx.clone()
    }

    /// Returns a receiver that fires when an entry's color changes.
    pub fn subscribe_to_bookmarked_changed(&self) -> flume::Receiver<Entry> {
        self.bookmarked_changed_rx.clone()
    }

    /// Returns a receiver that fires when an annotation's color or content changes.
    pub fn subscribe_to_annotation_changed(&self) -> flume::Receiver<ListEntity> {
        self.annotation_changed_rx.clone()
    }

    /// The build of the whole index that has not ended, if there is one: the index is
    /// empty, or Xaga quit before a build finished. Pass it to [`Self::enqueue_recovery`].
    pub async fn unfinished_build(
        &self,
        location: &crate::library::LibraryLocation,
    ) -> Option<IndexBuild> {
        IndexBuild::find_unfinished(location, &self.read_db)
            .await
            .unwrap_or_else(|error| {
                log::warn!("index build: could not check whether one is unfinished: {error}");
                None
            })
    }

    /// Enqueues a full recovery pass (non-blocking). Progress is reported only for an
    /// unfinished `build`.
    pub fn enqueue_recovery(&self, library_dir: PathBuf, build: Option<IndexBuild>) -> Recovery {
        let (response, reconciled) = tokio::sync::oneshot::channel();
        let (rebuild, progress) = build.map(RebuildReporter::new).unzip();
        self.senders.enqueue(
            Tier::Control,
            Message::Recover {
                library_dir,
                reconciled: Some(response),
                rebuild,
            },
        );
        Recovery {
            reconciled,
            progress,
        }
    }

    /// Runs recovery and waits for index records to match the saved files. Vector
    /// computation may still be queued. False when a source could not be read, a
    /// record could not be written, or the service ended first.
    pub async fn recover(&self, library_dir: PathBuf) -> bool {
        self.enqueue_recovery(library_dir, None).reconciled().await
    }

    /// Returns a clone of the `Arc<Embedder>` for on-demand text embedding outside the service loop.
    pub fn embedder(&self) -> Arc<Embedder> {
        Arc::clone(&self.embedder)
    }

    /// Fills a new, empty index from the library files (non-blocking). `records` is the
    /// number of files to read. The receiver closes early if the service ends first.
    pub fn rebuild(
        &self,
        library_dir: PathBuf,
        records: usize,
    ) -> tokio::sync::watch::Receiver<RebuildProgress> {
        self.enqueue_recovery(library_dir, Some(IndexBuild::new(records)))
            .progress
            .expect("a build reports progress")
    }

    /// Marks the service as needing a restart after shutdown.  Must be called
    /// before `shutdown()` for `ShutdownReason::Restart` to be returned.
    pub fn set_restart_requested(&self) {
        self.restart_requested.store(true, Ordering::SeqCst);
    }

    /// Signals shutdown ahead of queued jobs, waits for the active operation to finish,
    /// then returns the reason so the caller can
    /// restart or exit cleanly.
    pub async fn shutdown(self) -> ShutdownReason {
        self.shutdown.notify_one();
        let _ = self.done_rx.recv_async().await;
        if self.restart_requested.load(Ordering::SeqCst) {
            ShutdownReason::Restart
        } else {
            ShutdownReason::Exit
        }
    }
}

struct CompactionInterval {
    limit: usize,
    jobs: usize,
}

impl CompactionInterval {
    fn new(limit: usize) -> Self {
        Self { limit, jobs: 0 }
    }

    fn reset(&mut self) {
        self.jobs = 0;
    }

    async fn record_job(&mut self, db: &EmbeddingsDb, tier: &str) -> bool {
        self.jobs += 1;
        if self.jobs < self.limit {
            return false;
        }

        self.reset();
        #[cfg(test)]
        let started = std::time::Instant::now();
        db.compact_and_report(
            &format!("{tier} tier: {}-item interval — compacting", self.limit),
            &format!("{tier} tier: interval compact failed"),
        )
        .await;
        #[cfg(test)]
        if std::env::var_os("XAGA_BURST_ROWS").is_some() {
            eprintln!(
                "compaction tier={tier} elapsed_ms={:.3}",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        true
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_loop(
    shutdown: Arc<tokio::sync::Notify>,
    control_rx: flume::Receiver<Message>,
    interactive_rx: flume::Receiver<Message>,
    regular_rx: flume::Receiver<Message>,
    maintenance_rx: flume::Receiver<Message>,
    senders: Senders,
    priority_drained_tx: flume::Sender<()>,
    background_drained_tx: flume::Sender<()>,
    events: Events,
    embedder: Arc<Embedder>,
    db: EmbeddingsDb,
    writer: crate::library_writer::LibraryWriter,
) {
    // Compact every this many Regular/Maintenance items processed consecutively.
    const BACKGROUND_COMPACT_INTERVAL: usize = 100;

    // Compact every this many Interactive items processed consecutively. Kept separate from
    // BACKGROUND_COMPACT_INTERVAL: this cadence is paid on the user-facing path, so it may need
    // tuning independently of background compaction. The two happen to share the value 100 today.
    const INTERACTIVE_COMPACT_INTERVAL: usize = 100;

    // Cleared whenever the Interactive tier processes an item; the Maintenance arm
    // compacts the DB the first time it runs after Interactive drains so version files
    // never pile up for long.
    let mut compacted_after_drain = true; // true = no compact needed yet

    let mut background_compaction = CompactionInterval::new(BACKGROUND_COMPACT_INTERVAL);
    let mut interactive_compaction = CompactionInterval::new(INTERACTIVE_COMPACT_INTERVAL);

    // Retain committed deltas over older queued snapshots until the next recovery
    // takes a fresh source snapshot. At most one value per touched Entry/tag pair.
    let mut tag_changes: std::collections::HashMap<
        String,
        std::collections::HashMap<String, bool>,
    > = Default::default();
    // Identity participants remain known after retirement while old jobs can still arrive.
    let mut merged_tags = std::collections::HashSet::new();
    let mut annotation_parents = std::collections::HashSet::new();
    // Set when a record correction fails; cleared when recovery starts.
    let mut correction_failed = false;
    // The stage of a build that runs now, and who follows its progress.
    let mut rows: Option<RowStage> = None;
    let mut vectors: Option<VectorStage> = None;
    let mut rebuild: Option<RebuildReporter> = None;
    // Rows written before the Topics load would keep stale Topic membership.
    load_topics(&db, writer.library_dir()).await;
    loop {
        // Queues are defined per *priority*, and the definition and examples of each level of
        // priority are provided below.

        // The word "priority" is used to derive precedence. It's the quality of what comes first.
        // It is driven by importance and urgency, not by the type, shape, size, and the cost of
        // work. Something expensive can be very important. Something big might be urgent. What the
        // activity is does not determine priority. Context and circumstances do, and the priority
        // is inherently relative.

        tokio::select! {
            biased;

            _ = shutdown.notified() => break,

            // T0 — Control: App-wide commands (and commands only)
            //      Recover, Shutdown, etc
            // A recovery waits for the rows of a build. Both would add the same ones.
            result = control_rx.recv_async(), if rows.is_none() => match result {
                Ok(Message::Recover { library_dir: dir, reconciled, rebuild: reporter }) => {
                    if reporter.is_some() {
                        rebuild = reporter;
                    }
                    correction_failed = false;
                    match crate::tags::Tags::read(&dir).await {
                        Ok(store) => remember_merges(&mut merged_tags, &store.snapshot()),
                        Err(error) => {
                            if vectors.is_none() && let Some(rebuild) = rebuild.take() {
                                rebuild.finish(false);
                            }
                            writer.report_tag_error(error.into());
                            continue;
                        }
                    }
                    annotation_parents.clear();
                    tag_changes.retain(|_, changes| changes.keys().any(|id| merged_tags.contains(id)));
                    load_topics(&db, &dir).await;
                    log::info!("embedding service: starting recovery for {}", dir.display());
                    // Clears the version files of previous sessions. Otherwise Lance's own cleanup
                    // starts during a write and blocks the loop.
                    db.compact_and_report(
                        "recovery: pre-recovery compact starting",
                        "recovery: pre-recovery compact failed",
                    )
                    .await;
                    let fresh = db.count().await.unwrap_or(1) == 0;
                    let builds = fresh || rebuild.is_some() || vectors.is_some() || BuildStage::read(writer.location()).is_some();
                    if !builds {
                        crate::recovery::dispatch::recover_library(&dir, &db, &senders, &writer, reconciled).await;
                        log::info!("embedding service: recovery dispatch complete");
                        continue;
                    }
                    // Recorded before the first row, so that quitting cannot make a partial index
                    // look complete. A build that resumes keeps the stage it had reached.
                    if fresh {
                        BuildStage::Rows.save(writer.location());
                    }
                    vectors = None;
                    let index = Index { db: &db, writer: &writer, events: &events };
                    rows = Some(RowStage::start(dir, index, fresh, rebuild.clone(), reconciled));
                }
                Ok(_) => log::warn!("control tier: unexpected non-control job"),
                Err(_) => { log::warn!("control tier: disconnected"); break; }
            },

            // T1 — Interactive: User initiated activity, including both Feed
            //      messages for add and edit, plus all Topic embeddings.

            result = interactive_rx.recv_async() => match result {
                Ok(job) => {
                    let Some(job) = admit(&mut rows, Tier::Interactive, job) else { continue };
                    // Interactive has items — mark that a post-drain compact is needed.
                    compacted_after_drain = false;
                    #[cfg(test)]
                    let started = std::time::Instant::now();
                    handle_job(job, Tier::Interactive, &db, &embedder, &senders, &events, &mut tag_changes, &mut merged_tags, &mut annotation_parents, &writer, &mut correction_failed).await;

                    #[cfg(test)]
                    if std::env::var_os("XAGA_BURST_ROWS").is_some() {
                        eprintln!("interactive_job elapsed_ms={:.3} pending={}", started.elapsed().as_secs_f64() * 1000.0, interactive_rx.len());
                    }

                    // Compact on the Interactive path itself: a sustained Interactive stream never
                    // yields to the Regular/Maintenance arms (biased select), so their compaction
                    // never runs. Without this, version files pile up and commits/reads decay.
                    if interactive_compaction.record_job(&db, "interactive").await {
                        // We just compacted, so the Maintenance arm's post-drain compact is redundant.
                        compacted_after_drain = true;
                    }
                }

                Err(_) => { log::warn!("interactive tier: disconnected"); break; }
            },

            // T2 — Regular: ONNX vector compute.
            //      Deferred Article embeds from Interactive upserts.

            result = regular_rx.recv_async() => match result {
                Ok(job) => {
                    let Some(job) = admit(&mut rows, Tier::Regular, job) else { continue };
                    handle_job(job, Tier::Regular, &db, &embedder, &senders, &events, &mut tag_changes, &mut merged_tags, &mut annotation_parents, &writer, &mut correction_failed).await;
                    background_compaction.record_job(&db, "regular").await;
                }
                Err(_) => { log::warn!("regular tier: disconnected"); break; }
            },

            // The rows of a build, one batch at a time. The rest of Maintenance waits for them.

            found = async { rows.as_ref()?.next().await }, if rows.is_some() => {
                let index = Index { db: &db, writer: &writer, events: &events };
                if let (Some(stage), Some(found)) = (&rows, found) {
                    correction_failed |= !stage.write(found, index).await;
                } else if let Some(stage) = rows.take() {
                    if stage.finish(index, &senders, &mut correction_failed).await {
                        // The inserts left many version files.
                        compacted_after_drain = false;
                    } else if let Some(rebuild) = rebuild.take() {
                        rebuild.finish(false);
                    }
                }
            },

            // T3 — Maintenance: System maintenance tasks, such as the side effect of recovery
            //      The Recovery command is dispatched via Control, but its side effects, such
            //      as resulting CRUD operations include embeddings are maintenance.
            //      Feed upserts and embeds for import, refresh, and recovery.
            //      Topic embeds always run at Interactive.

            result = maintenance_rx.recv_async(), if rows.is_none() => match result {
                Ok(job) => {
                    if !compacted_after_drain {
                        compacted_after_drain = true;
                        background_compaction.reset();
                        compact_after_interactive(&db, &priority_drained_tx).await;
                    }

                    let resets_interval = matches!(job, Message::Compact | Message::CreateMissingIndexes);
                    let starts_vectors = match job {
                        Message::StartVectors { complete } => Some(complete),
                        _ => None,
                    };
                    let finishes_rebuild = match job {
                        Message::FinishRebuild { complete } => Some(complete),
                        _ => None,
                    };
                    handle_job(job, Tier::Maintenance, &db, &embedder, &senders, &events, &mut tag_changes, &mut merged_tags, &mut annotation_parents, &writer, &mut correction_failed).await;

                    if let Some(complete) = starts_vectors {
                        // Rows that are missing make the next start resume the first stage.
                        let stage = if correction_failed { BuildStage::Rows } else { BuildStage::Vectors };
                        stage.save(writer.location());
                        if let Some(rebuild) = &rebuild {
                            rebuild.start_vectors(db.count_pending_records().await.unwrap_or(0));
                        }
                        vectors = Some(VectorStage::new(complete));
                    }
                    if let Some(complete) = finishes_rebuild {
                        // An item saved during the rebuild was embedded on a higher tier.
                        let pending = db.count_pending_vectors().await;
                        log::info!("index rebuild: ended, vectors missing: {pending:?}");
                        // Otherwise rows are missing, and the next start resumes the build.
                        if BuildStage::read(writer.location()) == Some(BuildStage::Vectors) {
                            BuildStage::clear(writer.location());
                        }
                        if let Some(rebuild) = rebuild.take() {
                            rebuild.finish(complete && !correction_failed && matches!(pending, Ok(0)));
                        }
                    }

                    if resets_interval {
                        background_compaction.reset();
                    } else {
                        background_compaction.record_job(&db, "maintenance").await;
                    }

                    if maintenance_rx.is_empty() {
                        let _ = background_drained_tx.send(());
                    }
                }
                Err(_) => { log::warn!("maintenance tier: disconnected"); break; }
            },

            // The vectors of a build, one at a time, when nothing else waits.

            _ = std::future::ready(()), if vectors.is_some() => {
                let Some(stage) = &mut vectors else { continue };
                if !compacted_after_drain {
                    compacted_after_drain = true;
                    background_compaction.reset();
                    compact_after_interactive(&db, &priority_drained_tx).await;
                }
                let row = match stage.next(&db).await {
                    Ok(Next::Row(row)) => row,
                    Ok(Next::Topics(ids)) => {
                        for id in ids {
                            senders.enqueue(Tier::Interactive, Message::UpsertSavedTopic { id });
                        }
                        continue;
                    }
                    ended => {
                        if let Err(error) = ended {
                            log::error!("index build: finding rows without a vector failed: {error}");
                            correction_failed = true;
                            BuildStage::Rows.save(writer.location());
                        }
                        if let Some(stage) = vectors.take() {
                            stage.finish(&senders);
                        }
                        continue;
                    }
                };
                let index = Index { db: &db, writer: &writer, events: &events };
                let embed = |title, body| super::pipeline::embed(&embedder, title, body);
                let finished = index.update_pending_vectors(&row, embed).await.unwrap_or_else(|error| {
                    log::error!("index build: a vector failed: {error}");
                    false
                });
                if stage.record(row.kind, finished) && let Some(rebuild) = &rebuild {
                    rebuild.record_vector();
                }
                background_compaction.record_job(&db, "vector").await;
            },
        }
    }
    // The scan uses the library, so it ends before the lock can be released.
    if let Some(stage) = rows {
        stage.stop().await;
    }
}

/// The job to handle now. `None` while the rows of a build have to come first.
fn admit(rows: &mut Option<RowStage>, tier: Tier, job: Message) -> Option<Message> {
    match rows {
        Some(stage) => stage.admit(tier, job),
        None => Some(job),
    }
}

/// Merges and prunes the version files that interactive work wrote, before background work adds
/// more. Then tells the app that the Interactive tier drained.
async fn compact_after_interactive(db: &EmbeddingsDb, drained: &flume::Sender<()>) {
    db.compact_and_report(
        "maintenance tier: interactive drained — compacting",
        "maintenance tier: compact failed",
    )
    .await;
    let _ = drained.send(());
}

fn remember_merges(
    ids: &mut std::collections::HashSet<String>,
    snapshot: &crate::tags::TagSnapshot,
) {
    for merge in &snapshot.merging {
        ids.insert(merge.source_id.clone());
        ids.insert(merge.destination_id.clone());
    }
}

/// Before stripping an active deleting identity from a queued snapshot, remove
/// its current source label. Otherwise the cache would cease being a candidate
/// before deletion reached that file. Retirement is serialized on this same loop.
async fn project_entry_tags(
    writer: &crate::library_writer::LibraryWriter,
    db: &EmbeddingsDb,
    entry: &str,
    ids: &mut Vec<String>,
) -> Result<(), crate::library_writer::WriterError> {
    let deleting = db
        .retain_current_tag_ids(ids)
        .await
        .map_err(|error| crate::tags::TagsError::Invalid(error.to_string()))?;
    for name in deleting {
        writer.patch_tag_name(entry.into(), name, None).await?;
    }
    Ok(())
}

/// Queued pre-merge identities and deltas cannot express a later canonical removal.
/// Re-read just that Entry when its queued work intersects a committed merge.
async fn prepare_entry_tags(
    writer: &crate::library_writer::LibraryWriter,
    db: &EmbeddingsDb,
    entry: &str,
    ids: &mut Vec<String>,
    changes: Option<&std::collections::HashMap<String, bool>>,
    merged_tags: &std::collections::HashSet<String>,
) -> Result<(), crate::library_writer::WriterError> {
    let merged = ids
        .iter()
        .chain(changes.into_iter().flat_map(|changes| changes.keys()))
        .any(|id| merged_tags.contains(id));
    if merged {
        *ids = writer.resolve_entry_tags(entry.into()).await?.1;
    } else {
        if let Some(changes) = changes {
            for (id, assigned) in changes {
                ids.retain(|existing| existing != id);
                if *assigned {
                    ids.push(id.clone());
                }
            }
        }
        project_entry_tags(writer, db, entry, ids).await?;
    }
    Ok(())
}

async fn update_annotation_tags(
    writer: &crate::library_writer::LibraryWriter,
    db: &EmbeddingsDb,
    change: &crate::tags::AnnotationTagChange,
    tag_changes: &mut std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
) -> Result<(), crate::library_writer::WriterError> {
    let labels = crate::persistence::articles::read_annotation_tags(
        writer.library_dir(),
        &change.entry_id,
        &change.annotation_id,
    )
    .await?;
    let registry = crate::tags::Tags::read(writer.library_dir()).await?;
    let ids = registry.resolver().resolve(&labels)?;
    tag_changes
        .entry(change.annotation_id.clone())
        .or_default()
        .insert(change.tag_id.clone(), ids.contains(&change.tag_id));
    db.update_annotation_tag_ids(&change.entry_id, &change.annotation_id, &ids)
        .await
        .map_err(|e| crate::tags::TagsError::Invalid(e.to_string()))?;
    Ok(())
}

async fn refresh_annotation_snapshot(
    writer: &crate::library_writer::LibraryWriter,
    article: &mut Article,
) -> Result<(), crate::library_writer::WriterError> {
    let (_, annotations, current_ids) = match writer
        .resolve_annotation_snapshot(article.meta.id.clone())
        .await
    {
        Ok(snapshot) => snapshot,
        Err(crate::library_writer::WriterError::Tags(
            error @ (crate::tags::TagsError::Io(_) | crate::tags::TagsError::Invalid(_)),
        )) => {
            // Reread live annotation membership and content even when tag
            // discovery fails. Unknown IDs preserve the index's assignments.
            log::warn!("could not refresh annotation tag IDs: {error}");
            let current =
                crate::persistence::articles::read_article(writer.library_dir(), &article.meta.id)
                    .await?;
            article.annotations = current.annotations;
            for annotation in &mut article.annotations {
                annotation.tag_ids = crate::domain::TagValues::Unknown;
            }
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    article.annotations = annotations;
    for annotation in &mut article.annotations {
        if let Some(ids) = current_ids.get(&annotation.id) {
            annotation.tag_ids = crate::domain::TagValues::Known(ids.clone());
        }
    }
    Ok(())
}

async fn prepare_annotation_tags(
    writer: &crate::library_writer::LibraryWriter,
    db: &EmbeddingsDb,
    article: &mut Article,
    changes: &std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
    merged: &std::collections::HashSet<String>,
) -> Result<(), crate::library_writer::WriterError> {
    if article.annotations.iter().any(|annotation| {
        annotation
            .tag_ids
            .as_deref()
            .unwrap_or_default()
            .iter()
            .chain(
                changes
                    .get(&annotation.id)
                    .into_iter()
                    .flat_map(|c| c.keys()),
            )
            .any(|tag| merged.contains(tag))
    }) {
        refresh_annotation_snapshot(writer, article).await?;
    } else {
        for annotation in &mut article.annotations {
            let crate::domain::TagValues::Known(tags) = &mut annotation.tag_ids else {
                continue;
            };
            if let Some(changes) = changes.get(&annotation.id) {
                for (tag, assigned) in changes {
                    tags.retain(|t| t != tag);
                    if *assigned {
                        tags.push(tag.clone());
                    }
                }
            }
            // Patch a deleting label in its source before filtering it out.
            let deleting = db
                .retain_current_tag_ids(tags)
                .await
                .map_err(|e| crate::tags::TagsError::Invalid(e.to_string()))?;
            for name in deleting {
                writer
                    .patch_tag_name(article.meta.id.clone(), name, None)
                    .await?;
            }
        }
    }
    Ok(())
}

async fn reconcile_bookmark(
    library: &std::path::Path,
    db: &EmbeddingsDb,
    events: &Events,
    id: &str,
    color: Option<String>,
) -> Result<(), EmbeddingsError> {
    if update_entry_state(
        db,
        id,
        None,
        Some(color),
        None,
        &events.unread,
        &events.bookmarked,
    )
    .await?
    {
        return Ok(());
    }

    reconcile_saved_entry(library, db, events, id).await
}

async fn reconcile_comment(
    library: &std::path::Path,
    db: &EmbeddingsDb,
    events: &Events,
    id: &str,
    has_comment: bool,
) -> Result<(), EmbeddingsError> {
    if !super::pipeline::update_entry_comment(db, id, has_comment, &events.bookmarked).await? {
        reconcile_saved_entry(library, db, events, id).await?;
    }
    Ok(())
}

// A newly stored PDF may have no row. Publish its saved fields without vector work.
async fn reconcile_saved_entry(
    library: &std::path::Path,
    db: &EmbeddingsDb,
    events: &Events,
    id: &str,
) -> Result<(), EmbeddingsError> {
    let article = crate::persistence::articles::read_article(library, id)
        .await
        .map_err(std::io::Error::other)?;
    super::pipeline::reconcile_entry(
        &article,
        db,
        &events.unread,
        &events.bookmarked,
        &events.annotation,
    )
    .await
}

async fn reconcile_entry_tag(
    library: &std::path::Path,
    db: &EmbeddingsDb,
    events: &Events,
    change: &crate::tags::EntryTagChange,
) -> Result<(), EmbeddingsError> {
    if !super::pipeline::update_entry_tag(db, change).await? {
        reconcile_saved_entry(library, db, events, &change.entry_id).await?;
    }
    Ok(())
}

async fn reconcile_article_trash(
    writer: &crate::library_writer::LibraryWriter,
    db: &EmbeddingsDb,
    events: &Events,
    id: &str,
) -> Result<Option<Article>, EmbeddingsError> {
    use crate::persistence::{articles, entries::EntryError};
    let library = writer.library_dir();
    let current = match articles::read_article(library, id).await {
        Err(EntryError::NotFound) => articles::read_trashed_article(library, id).await,
        result => result,
    };
    match current {
        Ok(article) => {
            db.update_article_trash(id, article.meta.is_trashed).await?;
            let (_, tags) = writer
                .resolve_entry_tags(id.into())
                .await
                .map_err(std::io::Error::other)?;
            let (_, annotation_tags) = writer
                .resolve_annotation_tags(id.into())
                .await
                .map_err(std::io::Error::other)?;
            super::pipeline::reconcile_entry_with_tag_changes(
                &article,
                db,
                &events.unread,
                &events.bookmarked,
                &events.annotation,
                None,
                Some(&tags),
                Some(&annotation_tags),
            )
            .await?;
            return Ok(Some(article));
        }
        Err(EntryError::NotFound) => {}
        Err(error) => return Err(std::io::Error::other(error).into()),
    }
    let ids = db.filter_annotation_meta_by_article(id).await?;
    let ids: Vec<_> = std::iter::once(id.to_owned())
        .chain(ids.into_keys())
        .collect();
    db.delete_by_ids(&ids).await?;
    Ok(None)
}

async fn is_indexable_snapshot(
    writer: &crate::library_writer::LibraryWriter,
    entry: &crate::types::Entry,
) -> bool {
    if !entry.is_trashed {
        return is_indexable_article(writer, &entry.id).await;
    }
    match crate::library::trash::find_entry_path(writer.library_dir(), &entry.id).await {
        Ok(path) => path.is_some(),
        Err(error) => {
            log::warn!("could not resolve an article in Trash before indexing: {error}");
            false
        }
    }
}

async fn is_indexable_article(writer: &crate::library_writer::LibraryWriter, id: &str) -> bool {
    match crate::library::resolve_entry_path(writer.library_dir(), id).await {
        Ok(path) => path.is_some(),
        Err(error) => {
            log::warn!("could not resolve an article before indexing: {error}");
            false
        }
    }
}

/// Loads the Topics that written rows are scored against.
async fn load_topics(db: &EmbeddingsDb, library_dir: &std::path::Path) {
    if let Err(error) = db.load_library_topics(library_dir).await {
        log::error!("embedding service: loading Topics failed: {error}");
    }
}

/// Scores every row against the Topic `id` again, or removes the Topic from them.
async fn rescore_topic(db: &EmbeddingsDb, id: &str, correction_failed: &mut bool) {
    let started = std::time::Instant::now();
    match db.rescore_topic(id).await {
        Ok(changed) => log::info!(
            "Topic membership: {changed} rows changed in {} ms",
            started.elapsed().as_millis()
        ),
        Err(error) => {
            log::error!("Topic membership failed: {error}");
            *correction_failed = true;
        }
    }
}

async fn upsert_collection(
    payload: Payload,
    arrival: Tier,
    db: &EmbeddingsDb,
    senders: &Senders,
    correction_failed: &mut bool,
) {
    let (result, embed_tier) = match &payload {
        Payload::Topic(topic) => (upsert_topic_row(topic, db).await, Tier::Interactive),
        Payload::Feed(feed) => (super::pipeline::upsert_feed_row(feed, db).await, arrival),
        Payload::Article(_) | Payload::Entry(_) => {
            unreachable!("Article upserts use the Entry row pipeline")
        }
    };
    if let Err(error) = result {
        log::error!("upsert failed: {error}");
        *correction_failed = true;
    }
    senders.enqueue(embed_tier, Message::UpdateVector(payload));
}

/// Applies the checks and tag corrections an upsert needs before its row is
/// written. False when the Entry must be skipped.
async fn prepare_upsert(
    writer: &crate::library_writer::LibraryWriter,
    db: &EmbeddingsDb,
    article: &mut Article,
    tag_changes: &std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
    merged_tags: &std::collections::HashSet<String>,
    annotation_parents: &std::collections::HashSet<String>,
    correction_failed: &mut bool,
) -> bool {
    if !is_indexable_snapshot(writer, &article.meta).await {
        return false;
    }
    if article.meta.is_trashed {
        return true;
    }
    let result = async {
        if annotation_parents.contains(&article.meta.id) {
            refresh_annotation_snapshot(writer, article).await?;
        }
        prepare_annotation_tags(writer, db, article, tag_changes, merged_tags).await?;
        let changes = tag_changes.get(&article.meta.id);
        if let crate::domain::TagValues::Known(tag_ids) = &mut article.meta.tag_ids {
            prepare_entry_tags(writer, db, &article.meta.id, tag_ids, changes, merged_tags).await?;
        }
        Ok(())
    }
    .await;
    if let Err(error) = result {
        writer.report_tag_error(error);
        *correction_failed = true;
        return false;
    }
    true
}

fn entry_snapshot(payload: &Payload) -> super::pipeline::EntrySnapshot<'_> {
    match payload {
        Payload::Article(article) => article.into(),
        Payload::Entry(entry) => entry.into(),
        _ => unreachable!("only Entry or Article carries an Entry snapshot"),
    }
}

async fn prepare_entry_payload(
    payload: &mut Payload,
    writer: &crate::library_writer::LibraryWriter,
    db: &EmbeddingsDb,
    tag_changes: &std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
    merged_tags: &std::collections::HashSet<String>,
    annotation_parents: &std::collections::HashSet<String>,
    correction_failed: &mut bool,
) -> bool {
    if let Payload::Entry(entry) = payload {
        if !is_indexable_snapshot(writer, entry).await {
            return false;
        }
        if !entry.is_trashed && annotation_parents.contains(&entry.id) {
            match crate::persistence::articles::read_article(writer.library_dir(), &entry.id).await
            {
                Ok(article) => *payload = Payload::Article(article),
                Err(error) => {
                    *correction_failed = true;
                    log::error!("could not refresh annotations: {error}");
                    return false;
                }
            }
        } else {
            if !entry.is_trashed {
                if let crate::domain::TagValues::Known(ids) = &mut entry.tag_ids {
                    if let Err(error) = prepare_entry_tags(
                        writer,
                        db,
                        &entry.id,
                        ids,
                        tag_changes.get(&entry.id),
                        merged_tags,
                    )
                    .await
                    {
                        writer.report_tag_error(error);
                        *correction_failed = true;
                        return false;
                    }
                }
            }
            return true;
        }
    }
    let Payload::Article(article) = payload else {
        unreachable!("expected an Article or Entry");
    };
    prepare_upsert(
        writer,
        db,
        article,
        tag_changes,
        merged_tags,
        annotation_parents,
        correction_failed,
    )
    .await
}

/// The saved Entry, live or in Trash. `None` when it is gone or cannot be read; only
/// the second leaves the index uncorrected.
async fn read_saved_entry(
    library: &std::path::Path,
    id: &str,
    correction_failed: &mut bool,
) -> Option<Article> {
    use crate::persistence::{articles, entries::EntryError};
    let saved = match articles::read_article(library, id).await {
        Err(EntryError::NotFound) => articles::read_trashed_article(library, id).await,
        result => result,
    };
    match saved {
        Ok(article) => Some(article),
        Err(EntryError::NotFound) => None,
        Err(error) => {
            log::error!("could not read a saved Entry for indexing: {error}");
            *correction_failed = true;
            None
        }
    }
}

/// The saved Topic. `None` when it is gone or cannot be read; only the second leaves
/// the index uncorrected.
async fn read_saved_topic(
    library: &std::path::Path,
    id: &str,
    correction_failed: &mut bool,
) -> Option<Topic> {
    use crate::persistence::topics::{TopicsError, read_topic};
    match read_topic(library, id).await {
        Ok(topic) => Some(topic),
        Err(TopicsError::NotFound) => None,
        Err(error) => {
            log::error!("could not read a saved Topic for indexing: {error}");
            *correction_failed = true;
            None
        }
    }
}

/// Writes one Entry row from the carried snapshot, then queues its embedding.
#[allow(clippy::too_many_arguments)]
async fn upsert_entry(
    mut payload: Payload,
    arrival: Tier,
    writer: &crate::library_writer::LibraryWriter,
    db: &EmbeddingsDb,
    senders: &Senders,
    events: &Events,
    tag_changes: &std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
    merged_tags: &std::collections::HashSet<String>,
    annotation_parents: &std::collections::HashSet<String>,
    correction_failed: &mut bool,
) {
    if !prepare_entry_payload(
        &mut payload,
        writer,
        db,
        tag_changes,
        merged_tags,
        annotation_parents,
        correction_failed,
    )
    .await
    {
        return;
    }
    if let Err(error) = super::pipeline::reconcile_snapshot(
        entry_snapshot(&payload),
        db,
        &events.unread,
        &events.bookmarked,
        &events.annotation,
        None,
        None,
        None,
    )
    .await
    {
        log::error!("upsert_entry failed: {error}");
        *correction_failed = true;
    }
    senders.enqueue(arrival.vector_tier(), Message::UpdateVector(payload));
}

#[allow(clippy::too_many_arguments)]
async fn upsert_entries(
    upserts: Vec<Payload>,
    arrival: Tier,
    writer: &crate::library_writer::LibraryWriter,
    db: &EmbeddingsDb,
    senders: &Senders,
    events: &Events,
    tag_changes: &std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
    merged_tags: &std::collections::HashSet<String>,
    annotation_parents: &std::collections::HashSet<String>,
    correction_failed: &mut bool,
) {
    let mut upserts = upserts.into_iter().peekable();
    while upserts.peek().is_some() {
        let mut prepared = Vec::new();
        for mut upsert in upserts.by_ref().take(INDEX_BATCH_SIZE) {
            if prepare_entry_payload(
                &mut upsert,
                writer,
                db,
                tag_changes,
                merged_tags,
                annotation_parents,
                correction_failed,
            )
            .await
            {
                prepared.push(upsert);
            }
        }
        match super::pipeline::reconcile_entries(
            &prepared.iter().map(entry_snapshot).collect::<Vec<_>>(),
            db,
            &events.unread,
            &events.bookmarked,
            &events.annotation,
        )
        .await
        {
            Ok(true) => {}
            Ok(false) => *correction_failed = true,
            Err(error) => {
                log::error!("upsert_entry batch failed: {error}");
                *correction_failed = true;
            }
        }
        for upsert in prepared {
            senders.enqueue(arrival.vector_tier(), Message::UpdateVector(upsert));
        }
    }
}

// A file that cannot be read is skipped so the other rows are still written.
async fn update_saved_states(
    library: &std::path::Path,
    db: &EmbeddingsDb,
    events: &Events,
    ids: &[String],
) -> Result<(), EmbeddingsError> {
    let mut saved = Vec::with_capacity(ids.len());
    for id in ids {
        match crate::persistence::entries::read_entry_file(library, id, None).await {
            Ok(entry) => saved.push(entry),
            Err(error) => log::warn!("update_saved_states skipped: {error}"),
        }
    }
    super::pipeline::update_entry_states(db, saved, &events.unread, &events.bookmarked).await
}

/// Executes a single work `Message`. The control-flow variants (Shutdown /
/// Recover) are handled by the loop's control arm, not here. `arrival` is the tier
/// the job was dequeued from; deferred embeddings follow the existing tier policy,
/// while tag conversion continuations retain their arriving priority.
#[allow(clippy::too_many_arguments)]
async fn handle_job(
    job: Message,
    arrival: Tier,
    db: &EmbeddingsDb,
    embedder: &Arc<Embedder>,
    senders: &Senders,
    events: &Events,
    tag_changes: &mut std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
    merged_tags: &mut std::collections::HashSet<String>,
    annotation_parents: &mut std::collections::HashSet<String>,
    writer: &crate::library_writer::LibraryWriter,
    correction_failed: &mut bool,
) {
    match job {
        Message::ConfirmRecovery { complete, response } => {
            let _ = response.send(complete && !*correction_failed);
        }
        Message::PreviewTagMerge {
            source,
            destination,
            response,
        } => {
            let _ = response.send(crate::tags::merge::losing_id(db, &source, &destination).await);
        }
        Message::BeginTagMerge {
            source,
            destination,
            confirmed,
            response,
        } => {
            let result = crate::tags::merge::begin(
                writer,
                db,
                source.clone(),
                destination,
                confirmed.as_ref(),
            )
            .await;
            if let Ok(snapshot) = &result {
                remember_merges(merged_tags, snapshot);
                senders.enqueue(arrival, Message::ContinueTagConversion { id: source });
            }
            let _ = response.send(result);
        }
        Message::ContinueTagConversion { id } | Message::DeleteTag { id } => {
            match crate::tags::conversion::step(writer, db, &id).await {
                Ok(true)
                | Err(crate::library_writer::WriterError::Tags(crate::tags::TagsError::Stale)) => {
                    senders.enqueue(arrival, Message::ContinueTagConversion { id })
                }
                Ok(false) => {}
                Err(error) => writer.report_tag_error(error),
            }
        }
        Message::SetAnnotationTag(change) => {
            annotation_parents.insert(change.entry_id.clone());
            // Reading the current source also handles a later removal or merge.
            // Missing/replaced targets never create cache rows.
            let result = update_annotation_tags(writer, db, &change, tag_changes).await;
            if let Err(error) = result {
                if !matches!(
                    error,
                    crate::library_writer::WriterError::Entry(
                        crate::persistence::entries::EntryError::NotFound
                    )
                ) {
                    writer.report_tag_error(error);
                }
            }
        }
        Message::SetEntryTag(mut change) => {
            if merged_tags.contains(&change.tag_id) {
                tag_changes
                    .entry(change.entry_id.clone())
                    .or_default()
                    .insert(change.tag_id.clone(), change.assigned);
                let result = async {
                    let (_, ids) = writer.resolve_entry_tags(change.entry_id.clone()).await?;
                    let reconcile = async {
                        if db.find_entry_by_id(&change.entry_id).await?.is_some() {
                            db.update_entry_tag_ids(&change.entry_id, &ids).await
                        } else {
                            reconcile_saved_entry(
                                writer.library_dir(),
                                db,
                                events,
                                &change.entry_id,
                            )
                            .await
                        }
                    };
                    reconcile
                        .await
                        .map_err(|error| crate::tags::TagsError::Invalid(error.to_string()))?;
                    Ok::<_, crate::library_writer::WriterError>(())
                }
                .await;
                if let Err(error) = result {
                    writer.report_tag_error(error);
                }
                return;
            }
            if change.assigned {
                let mut ids = vec![change.tag_id.clone()];
                if let Err(error) = project_entry_tags(writer, db, &change.entry_id, &mut ids).await
                {
                    writer.report_tag_error(error);
                    return;
                }
                change.assigned = !ids.is_empty();
            }
            tag_changes
                .entry(change.entry_id.clone())
                .or_default()
                .insert(change.tag_id.clone(), change.assigned);
            if let Err(e) = reconcile_entry_tag(writer.library_dir(), db, events, &change).await {
                log::error!("reconcile_entry_tag failed: {e}");
            }
        }
        Message::UpdateState { entity, state } => {
            #[cfg(test)]
            if std::env::var_os("XAGA_BURST_ROWS").is_some() {
                eprintln!(
                    "state_dispatch id={} at_ms={:.3}",
                    entity.id,
                    burst_timestamp_ms()
                );
            }
            if let Err(e) = update_entry_state(
                db,
                &entity.id,
                state.is_unread,
                state.color,
                state.is_favorite,
                &events.unread,
                &events.bookmarked,
            )
            .await
            {
                log::error!("update_entry_state failed: {e}");
            }
        }
        Message::ReconcileBookmark {
            id,
            color,
            response,
        } => {
            let result = reconcile_bookmark(writer.library_dir(), db, events, &id, color).await;
            let _ = response.send(result);
        }
        Message::ReconcileComment { id, has_comment } => {
            if let Err(e) =
                reconcile_comment(writer.library_dir(), db, events, &id, has_comment).await
            {
                log::error!("reconcile_comment failed: {e}");
            }
        }
        Message::ReconcileArticleTrash { id, response } => {
            let result = reconcile_article_trash(writer, db, events, &id)
                .await
                .map(|article| {
                    if let Some(article) = article {
                        senders.enqueue(
                            arrival.vector_tier(),
                            Message::UpdateVector(Payload::Article(article)),
                        );
                    } else {
                        annotation_parents.remove(&id);
                        tag_changes.remove(&id);
                    }
                });
            let _ = response.send(result);
        }
        Message::Upsert(payload @ (Payload::Article(_) | Payload::Entry(_))) => {
            upsert_entry(
                payload,
                arrival,
                writer,
                db,
                senders,
                events,
                tag_changes,
                merged_tags,
                annotation_parents,
                correction_failed,
            )
            .await
        }
        Message::UpsertSavedEntry { id } => {
            let Some(article) =
                read_saved_entry(writer.library_dir(), &id, correction_failed).await
            else {
                return;
            };
            let payload = Payload::Article(article);
            upsert_entry(
                payload,
                arrival,
                writer,
                db,
                senders,
                events,
                tag_changes,
                merged_tags,
                annotation_parents,
                correction_failed,
            )
            .await
        }
        Message::UpsertSavedTopic { id } => {
            if let Some(topic) =
                read_saved_topic(writer.library_dir(), &id, correction_failed).await
            {
                upsert_collection(
                    Payload::Topic(topic),
                    arrival,
                    db,
                    senders,
                    correction_failed,
                )
                .await
            }
        }
        Message::UpsertBatch(payloads) => {
            let mut payloads = payloads.into_iter().peekable();
            while let Some(payload) = payloads.next() {
                match payload {
                    payload @ (Payload::Article(_) | Payload::Entry(_)) => {
                        let mut entries = vec![payload];
                        while matches!(
                            payloads.peek(),
                            Some(Payload::Article(_) | Payload::Entry(_))
                        ) {
                            entries.extend(payloads.next());
                        }
                        upsert_entries(
                            entries,
                            arrival,
                            writer,
                            db,
                            senders,
                            events,
                            tag_changes,
                            merged_tags,
                            annotation_parents,
                            correction_failed,
                        )
                        .await;
                    }
                    payload => {
                        upsert_collection(payload, arrival, db, senders, correction_failed).await
                    }
                }
            }
        }
        Message::UpdateStateBatch { ids, response } => {
            for ids in ids.chunks(INDEX_BATCH_SIZE) {
                if let Err(e) = update_saved_states(writer.library_dir(), db, events, ids).await {
                    log::error!("update_saved_states failed n={}: {e}", ids.len());
                }
            }
            if let Some(response) = response {
                let _ = response.send(());
            }
        }
        Message::Upsert(payload) => {
            upsert_collection(payload, arrival, db, senders, correction_failed).await
        }
        Message::UpdateVector(payload @ (Payload::Article(_) | Payload::Entry(_))) => {
            let snapshot = entry_snapshot(&payload);
            if !is_indexable_snapshot(writer, snapshot.entry).await {
                return;
            }
            if let Err(error) =
                super::pipeline::update_snapshot_vectors(snapshot, embedder, db, true).await
            {
                log::error!("update_snapshot_vectors failed: {error}");
            }
        }
        Message::UpdateVector(Payload::Topic(topic)) => {
            match update_topic_vector(&topic, embedder, db).await {
                Ok(true) => {}
                // The Topic was deleted, or a newer change queued its own embedding.
                Ok(false) => return,
                Err(e) => log::error!("update_topic_vector failed: {e}"),
            }
            // A new vector or threshold changes which rows belong to the Topic.
            match db
                .set_topic(&topic.id, super::topic_threshold(&topic))
                .await
            {
                Ok(true) => rescore_topic(db, &topic.id, correction_failed).await,
                Ok(false) => {}
                Err(error) => {
                    log::error!("Topic membership failed: {error}");
                    *correction_failed = true;
                }
            }
        }
        Message::UpdateVector(Payload::Feed(feed)) => {
            if let Err(e) = update_feed_vector(&feed, embedder, db).await {
                log::error!("update_feed_vector failed: {e}");
            }
        }
        Message::ReconcileAnnotations { mut article } => {
            if !is_indexable_article(writer, &article.meta.id).await {
                return;
            }
            annotation_parents.insert(article.meta.id.clone());
            if let Err(error) = refresh_annotation_snapshot(writer, &mut article).await {
                writer.report_tag_error(error);
                return;
            }

            if let Err(error) =
                prepare_annotation_tags(writer, db, &mut article, tag_changes, merged_tags).await
            {
                writer.report_tag_error(error);
                return;
            }
            if let Err(e) = super::pipeline::reconcile_annotations_with_tags(
                &article,
                db,
                &events.annotation,
                None,
            )
            .await
            {
                log::error!("reconcile_annotations failed: {e}");
            }
        }
        Message::Delete { entity } => {
            annotation_parents.remove(&entity.id);
            tag_changes.remove(&entity.id);
            if let Err(e) = db.delete_by_id(&entity.id).await {
                log::error!("delete failed: {e}");
            }
            if db.forget_topic(&entity.id) {
                rescore_topic(db, &entity.id, correction_failed).await;
            }
        }
        Message::UpdateFeedMembers { id, members } => {
            if let Err(error) = db.update_feed_members(&id, &members).await {
                log::error!("update_feed_members failed: {error}");
                *correction_failed = true;
            }
        }
        Message::ReconcileTopicMembers => {
            let started = std::time::Instant::now();
            match db.reconcile_topic_members().await {
                Ok(corrected) => log::info!(
                    "recovery: Topic membership corrected for {corrected} rows in {} ms",
                    started.elapsed().as_millis()
                ),
                Err(error) => {
                    log::error!("reconcile_topic_members failed: {error}");
                    *correction_failed = true;
                }
            }
        }
        Message::ReconcileFeedMembers { members } => {
            match db.reconcile_feed_members(&members).await {
                Ok(corrected) => {
                    log::info!("recovery: Feed membership corrected for {corrected} rows")
                }
                Err(error) => {
                    log::error!("reconcile_feed_members failed: {error}");
                    *correction_failed = true;
                }
            }
        }
        Message::DeleteBatch { ids } => {
            for id in &ids {
                annotation_parents.remove(id);
                tag_changes.remove(id);
            }
            log::debug!("delete batch n={}", ids.len());
            if let Err(e) = db.delete_by_ids(&ids).await {
                log::error!("delete_batch failed: {e}");
                *correction_failed = true;
            }
            for id in &ids {
                if db.forget_topic(id) {
                    rescore_topic(db, id, correction_failed).await;
                }
            }
        }
        Message::Compact => {
            db.compact_and_report("maintenance tier: compaction starting", "compact failed")
                .await;
        }
        Message::CreateMissingIndexes => {
            if let Err(e) = db.create_missing_indexes().await {
                log::error!("create_missing_indexes failed: {e}");
            }
        }
        // The Maintenance arm advances or ends the build after this returns.
        Message::StartVectors { .. } | Message::FinishRebuild { .. } => {}
        // Control variants never reach the work dispatcher (handled by the control arm).
        Message::Recover { .. } => {
            log::warn!("handle_job: control job reached work dispatcher (ignored)");
        }
    }
}

#[cfg(test)]
mod pdf_entry_tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::{library_writer::WriteToken, persistence::pdfs, types::EntityFilter};

    #[derive(Default)]
    struct RecoveryEntries(Vec<crate::types::Entry>);

    impl crate::recovery::CorrectionSink for RecoveryEntries {
        fn topic(&mut self, _: Topic) {}

        fn entry(&mut self, entry: crate::types::Entry) {
            self.0.push(entry);
        }
        fn article(&mut self, article: Article, _: Vec<String>, _: crate::tags::AnnotationTagIds) {
            self.0.push(article.meta);
        }
    }

    #[tokio::test]
    async fn pdf_tags_publish_a_missing_row_and_survive_refresh_and_recovery() {
        for has_feed_entry in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let library = directory.path();
            let url = "https://example.org/paper";
            let id = crate::util::url_hash12(url);
            let token = WriteToken::for_test();
            if has_feed_entry {
                crate::persistence::entries::write_entry(
                    library,
                    url,
                    "Feed title",
                    None,
                    None,
                    Some("Feed summary"),
                    token,
                )
                .await
                .unwrap();
            }
            let writer = crate::library_writer::LibraryWriter::start(
                LibraryLocation::local(library),
                crate::library::acquire_lock(&LibraryLocation::local(library)).unwrap(),
            );
            writer
                .save_pdf(url.into(), Some(b"%PDF-original".to_vec()))
                .await
                .unwrap();
            let original = crate::persistence::entries::read_entry(library, &id)
                .await
                .unwrap();
            writer
                .set_entry_unread(crate::library_writer::Tier::Interactive, id.clone(), true)
                .await
                .unwrap();
            crate::persistence::entries::set_entry_color(library, &id, Some("blue".into()), token)
                .await
                .unwrap();
            let db = EmbeddingsDb::open_writer(&LibraryLocation::local(library), &writer.lock())
                .await
                .unwrap();
            assert!(db.find_entry_by_id(&id).await.unwrap().is_none());
            let events = Events {
                unread: flume::unbounded().0,
                bookmarked: flume::unbounded().0,
                annotation: flume::unbounded().0,
            };
            let first = writer.create_tag("Research".into()).await.unwrap().tag.id;
            let second = writer.create_tag("Work".into()).await.unwrap().tag.id;
            let ids = [first.clone(), second.clone()];
            for tag in &ids {
                let change = writer
                    .set_entry_tag(id.clone(), tag.clone(), true)
                    .await
                    .unwrap();
                reconcile_entry_tag(library, &db, &events, &change)
                    .await
                    .unwrap();
            }
            for filter in [EntityFilter::All, EntityFilter::Saved] {
                let rows = db.list_tag_entities(&ids, filter).await.unwrap();
                assert_eq!(
                    rows.iter().map(|row| &row.id).collect::<Vec<_>>(),
                    vec![&id]
                );
            }
            assert_eq!(db.count_tag_unread(&ids).await.unwrap(), 1);
            assert!(
                db.find_entry_by_id(&id)
                    .await
                    .unwrap()
                    .unwrap()
                    .vector
                    .is_none()
            );
            assert_eq!(
                pdfs::read(library, url).unwrap().unwrap().1,
                b"%PDF-original"
            );

            writer
                .save_pdf(url.into(), Some(b"%PDF-refreshed".to_vec()))
                .await
                .unwrap();
            db.delete_by_id(&id).await.unwrap();
            let mut recovery = RecoveryEntries::default();
            crate::recovery::embeddings::scan_library(library, &db, &mut recovery, Some(&writer))
                .await
                .unwrap();
            let [recovered] = recovery.0.as_slice() else {
                panic!("expected recovery to discover the PDF Entry");
            };
            assert_eq!(recovered.id, id);
            assert_eq!(recovered.title, original.title);
            assert_eq!(recovered.summary, original.summary);
            assert_eq!(recovered.color.as_deref(), Some("blue"));
            reconcile_saved_entry(library, &db, &events, &id)
                .await
                .unwrap();
            assert_eq!(db.count_tag_unread(&ids).await.unwrap(), 1);

            let updates = writer.subscribe_to_tag_updates();
            writer
                .rename_tag(first.clone(), "Field research".into())
                .await
                .unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(20), async {
                while !updates
                    .recv_async()
                    .await
                    .unwrap()
                    .unwrap()
                    .renaming
                    .is_empty()
                {}
            })
            .await
            .unwrap();
            let names = crate::persistence::entries::read_entry_tags(library, &id)
                .await
                .unwrap();
            assert!(names.iter().any(|name| name == "Field research"));
            let snapshot = crate::tags::merge::begin(&writer, &db, first, second, None)
                .await
                .unwrap();
            let merge = &snapshot.merging[0];
            while crate::tags::conversion::step(&writer, &db, merge.losing_id())
                .await
                .unwrap()
            {}
            assert_eq!(
                crate::persistence::entries::read_entry_tags(library, &id)
                    .await
                    .unwrap(),
                vec!["Work"]
            );
            writer.delete_tag(merge.survivor_id.clone()).await.unwrap();
            while crate::tags::conversion::step(&writer, &db, &merge.survivor_id)
                .await
                .unwrap()
            {}
            assert!(
                crate::persistence::entries::read_entry_tags(library, &id)
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert!(
                db.find_entry_by_id(&id)
                    .await
                    .unwrap()
                    .unwrap()
                    .tags
                    .is_empty()
            );
            assert_eq!(
                pdfs::read(library, url).unwrap().unwrap().1,
                b"%PDF-refreshed"
            );
        }
    }

    #[tokio::test]
    async fn a_comment_updates_saved_and_reports_only_a_first_or_cleared_comment() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        let url = "https://example.org/paper";
        let id = crate::util::url_hash12(url);
        let token = WriteToken::for_test();
        pdfs::save(library, url, Some(b"%PDF-original".to_vec()), token)
            .await
            .unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        let (bookmarked, changes) = flume::unbounded();
        let events = Events {
            unread: flume::unbounded().0,
            bookmarked,
            annotation: flume::unbounded().0,
        };

        // The first comment creates the row of a PDF that has none.
        for (comment, reported) in [
            ("First", Some(true)),
            ("Edited", None),
            ("", Some(false)),
            ("Again", Some(true)),
        ] {
            let article = crate::persistence::articles::set_article_comment(
                library,
                &id,
                Some(comment.into()),
                token,
            )
            .await
            .unwrap();
            let has_comment = article.comment.is_some();
            reconcile_comment(library, &db, &events, &id, has_comment)
                .await
                .unwrap();
            assert_eq!(
                changes.try_iter().map(|e| e.is_saved()).next(),
                reported,
                "{comment:?}"
            );
            let saved = db.filter_entities(EntityFilter::Saved).await.unwrap();
            assert_eq!(saved.len(), usize::from(has_comment), "{comment:?}");
        }

        // Deleting the bookmark leaves the commented article Saved.
        for color in [Some("blue".to_owned()), None] {
            reconcile_bookmark(library, &db, &events, &id, color)
                .await
                .unwrap();
            assert!(changes.try_recv().unwrap().is_saved());
        }
        assert_eq!(db.saved_ids().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn pdf_bookmarks_are_saved_and_indexed_without_a_vector() {
        for has_feed_entry in [false, true] {
            verify_pdf_bookmarks(has_feed_entry).await;
        }
    }

    async fn verify_pdf_bookmarks(has_feed_entry: bool) {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        let url = "https://example.org/paper";
        let id = crate::util::url_hash12(url);
        let token = WriteToken::for_test();
        if has_feed_entry {
            crate::persistence::entries::write_entry(
                library,
                url,
                "Feed title",
                None,
                None,
                Some("Feed summary"),
                token,
            )
            .await
            .unwrap();
        }
        let mut bytes = b"%PDF-original".as_slice();
        pdfs::save(library, url, Some(bytes.to_vec()), token)
            .await
            .unwrap();
        let original = crate::persistence::entries::read_entry(library, &id)
            .await
            .unwrap();
        let db = EmbeddingsDb::open(&LibraryLocation::local(library))
            .await
            .unwrap();
        assert!(db.find_entry_by_id(&id).await.unwrap().is_none());

        let (bookmarked, changes) = flume::unbounded();
        let events = Events {
            unread: flume::unbounded().0,
            bookmarked,
            annotation: flume::unbounded().0,
        };

        for color in [Some("blue"), Some("red"), None] {
            let entry = crate::persistence::entries::set_entry_color(
                library,
                &id,
                color.map(str::to_owned),
                token,
            )
            .await
            .unwrap();
            reconcile_bookmark(library, &db, &events, &id, entry.color)
                .await
                .unwrap();
            let saved = db.filter_entities(EntityFilter::Saved).await.unwrap();
            assert_eq!(
                saved.first().and_then(|entry| entry.color.as_deref()),
                color
            );
            assert_eq!(changes.try_recv().unwrap().color.as_deref(), color);
            assert!(
                db.find_entry_by_id(&id)
                    .await
                    .unwrap()
                    .unwrap()
                    .vector
                    .is_none()
            );
            assert_eq!(
                crate::persistence::entries::read_entry(library, &id)
                    .await
                    .unwrap()
                    .color
                    .as_deref(),
                color
            );
            assert_eq!(pdfs::read(library, url).unwrap().unwrap().1, bytes);
            if color == Some("blue") {
                bytes = b"%PDF-refreshed";
                pdfs::save(library, url, Some(bytes.to_vec()), token)
                    .await
                    .unwrap();
                let updated = crate::persistence::entries::read_entry(library, &id)
                    .await
                    .unwrap();
                assert_eq!(updated.color.as_deref(), color);
                assert_eq!(updated.title, original.title);
                assert_eq!(updated.summary, original.summary);
                assert_eq!(updated.is_unread, original.is_unread);

                db.delete_by_id(&id).await.unwrap();
                let mut recovery = RecoveryEntries::default();
                crate::recovery::embeddings::scan_library(library, &db, &mut recovery, None)
                    .await
                    .unwrap();
                let [recovered] = recovery.0.as_slice() else {
                    panic!("expected recovery to discover the PDF Entry");
                };
                assert_eq!(recovered.id, id);
                super::super::pipeline::reconcile_snapshot(
                    recovered.into(),
                    &db,
                    &events.unread,
                    &events.bookmarked,
                    &events.annotation,
                    None,
                    None,
                    None,
                )
                .await
                .unwrap();
                assert_eq!(changes.try_recv().unwrap().color.as_deref(), color);
                assert_eq!(
                    db.find_entry_by_id(&id).await.unwrap().unwrap().color,
                    "blue"
                );
            }
        }
    }
}

#[cfg(test)]
mod tag_deletion_tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[tokio::test]
    async fn tag_merge_queued_assignments_follow_current_source_after_retirement() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::entry_path(dir.path(), "a");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "---\nsource: https://example.org/a\ntitle: A\ntags: [Research]\n---\nBody\n",
        )
        .unwrap();
        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let (_, old_ids) = writer.resolve_entry_tags("a".into()).await.unwrap();
        let source = old_ids[0].clone();
        let destination = writer.create_tag("Work".into()).await.unwrap().tag.id;
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        let article = crate::persistence::articles::read_article(dir.path(), "a")
            .await
            .unwrap();
        db.create_batch(vec![super::super::EmbeddingEntry::from_article(
            &article,
            None,
            old_ids.clone(),
        )])
        .await
        .unwrap();
        let snapshot =
            crate::tags::merge::begin(&writer, &db, source.clone(), destination.clone(), None)
                .await
                .unwrap();
        let survivor = snapshot.merging[0].survivor_id.clone();
        let mut merged = std::collections::HashSet::new();
        remember_merges(&mut merged, &snapshot);
        crate::tags::conversion::resume(&writer, &db).await.unwrap();
        let mut queued = old_ids.clone();
        prepare_entry_tags(&writer, &db, "a", &mut queued, None, &merged)
            .await
            .unwrap();
        assert_eq!(queued, vec![survivor.clone()]);
        db.update_entry_tag_ids("a", &queued).await.unwrap();
        writer
            .set_entry_tag("a".into(), survivor, false)
            .await
            .unwrap();
        let changes = std::collections::HashMap::from([(destination, true)]);
        prepare_entry_tags(&writer, &db, "a", &mut queued, Some(&changes), &merged)
            .await
            .unwrap();
        assert!(queued.is_empty());
        db.update_entry_tag_ids("a", &queued).await.unwrap();
        assert!(
            db.find_entry_by_id("a")
                .await
                .unwrap()
                .unwrap()
                .tags
                .is_empty()
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn tag_delete_queued_projection_cleans_source_before_removing_candidate_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::entry_path(dir.path(), "a");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "---\nsource: https://example.org/a\ntitle: A\ntags: [Research, Other]\n---\nBody\n",
        )
        .unwrap();
        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let (store, mut ids) = writer.resolve_entry_tags("a".into()).await.unwrap();
        let deleted = store.tags[0].id.clone();
        let other = store.tags[1].id.clone();
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        writer.delete_tag(deleted.clone()).await.unwrap();
        project_entry_tags(&writer, &db, "a", &mut ids)
            .await
            .unwrap();
        assert_eq!(ids, vec![other.clone()]);
        assert_eq!(
            crate::persistence::entries::read_entry_tags(dir.path(), "a")
                .await
                .unwrap(),
            vec!["Other"]
        );
        crate::tags::conversion::resume(&writer, &db).await.unwrap();
        let recreated = writer.create_tag("Research".into()).await.unwrap().tag;
        let mut stale = vec![deleted, other.clone(), recreated.id.clone()];
        project_entry_tags(&writer, &db, "a", &mut stale)
            .await
            .unwrap();
        assert_eq!(stale, vec![other, recreated.id]);
        writer.shutdown().await;
    }
}

#[cfg(test)]
mod annotation_assignment_queue_tests {
    use super::*;
    use crate::library::LibraryLocation;
    #[tokio::test]
    async fn annotation_refresh_preserves_indexed_tags_when_registry_is_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::entry_path(dir.path(), "parent");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let saved = "---
source: https://example.org/a
annotations:
- id: note
  text: [Passage]
  occurrence: [0]
  color: blue
  created_at: today
  comment: Old
  tags: [Research]
---

Body
";
        std::fs::write(&path, saved).unwrap();
        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        writer.create_tag("Research".into()).await.unwrap();
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        let mut queued = crate::persistence::articles::read_article(dir.path(), "parent")
            .await
            .unwrap();
        let (events, _) = flume::unbounded();
        super::super::pipeline::reconcile_annotations_with_tags(&queued, &db, &events, None)
            .await
            .unwrap();
        let old_row = db.find_entry_by_id("note").await.unwrap().unwrap();
        assert_eq!(old_row.tags.len(), 1);
        std::fs::write(&path, saved.replace("comment: Old", "comment: Current")).unwrap();
        std::fs::write(crate::library::tags_path(dir.path()), "[").unwrap();

        refresh_annotation_snapshot(&writer, &mut queued)
            .await
            .unwrap();
        assert_eq!(queued.annotations[0].comment.as_deref(), Some("Current"));
        super::super::pipeline::reconcile_annotations_with_tags(&queued, &db, &events, None)
            .await
            .unwrap();
        let current = db.find_entry_by_id("note").await.unwrap().unwrap();
        assert_ne!(current.checksum, old_row.checksum);
        assert_eq!(current.tags, old_row.tags);
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn committed_assignments_survive_missing_rows_stale_snapshots_and_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::entry_path(dir.path(), "parent");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "---\nsource: https://example.org/a\nannotations:\n- id: old\n  text: [Passage]\n  occurrence: [0]\n  color: blue\n  created_at: today\n---\n\nBody\n").unwrap();
        let writer = crate::library_writer::LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir.path()), &writer.lock())
            .await
            .unwrap();
        let tag = writer.create_tag("Research".into()).await.unwrap().tag;
        let mut stale = crate::persistence::articles::read_article(dir.path(), "parent")
            .await
            .unwrap();
        let change = writer
            .set_annotation_tag("parent".into(), "old".into(), tag.id.clone(), true)
            .await
            .unwrap();
        let mut changes = Default::default();
        update_annotation_tags(&writer, &db, &change, &mut changes)
            .await
            .unwrap();
        assert!(db.find_entry_by_id("old").await.unwrap().is_none());
        prepare_annotation_tags(&writer, &db, &mut stale, &changes, &Default::default())
            .await
            .unwrap();
        assert_eq!(
            stale.annotations[0].tag_ids.as_deref(),
            Some([tag.id.clone()].as_slice())
        );
        let (events, _) = flume::unbounded();
        super::super::pipeline::reconcile_annotations_with_tags(&stale, &db, &events, None)
            .await
            .unwrap();
        assert_eq!(
            db.find_entry_by_id("old").await.unwrap().unwrap().tags,
            vec![tag.id.clone()]
        );
        let mut replacement = stale.annotations[0].clone();
        replacement.id = "new".into();
        replacement.color = "red".into();
        writer
            .replace_annotation_with_comment_policy(
                crate::library_writer::Tier::Interactive,
                "parent".into(),
                "old".into(),
                replacement,
                false,
            )
            .await
            .unwrap();
        refresh_annotation_snapshot(&writer, &mut stale)
            .await
            .unwrap();
        super::super::pipeline::reconcile_annotations_with_tags(&stale, &db, &events, None)
            .await
            .unwrap();
        assert!(db.find_entry_by_id("old").await.unwrap().is_none());
        assert_eq!(
            db.find_entry_by_id("new").await.unwrap().unwrap().tags,
            vec![tag.id]
        );
        assert!(
            update_annotation_tags(&writer, &db, &change, &mut changes)
                .await
                .is_err()
        );
        assert!(db.find_entry_by_id("old").await.unwrap().is_none());
        writer.shutdown().await;
    }
}

#[cfg(test)]
mod add_feed_scaling;
#[cfg(test)]
mod batch_tests;
#[cfg(test)]
pub(super) fn burst_timestamp_ms() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1_000.0
}

#[cfg(test)]
mod interactive_burst;
#[cfg(test)]
mod mark_all_read_scaling;
#[cfg(test)]
mod rebuild_tests;

#[cfg(all(test, unix))]
mod recover_tests {
    use super::*;
    use crate::library::LibraryLocation;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    #[ignore = "requires the installed embedding model"]
    async fn recover_reports_whether_every_source_was_reconciled() {
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let writer =
            crate::library_writer::LibraryWriter::start(LibraryLocation::local(dir.path()), lock);
        writer
            .save_article(
                crate::library_writer::Tier::Interactive,
                "abcdef123456".into(),
                "https://example.com/a".into(),
                "Title".into(),
                None,
                None,
                None,
                None,
                "body".into(),
                Default::default(),
            )
            .await
            .unwrap();
        let service = EmbeddingService::start(writer.clone()).await.unwrap();
        assert!(service.recover(dir.path().into()).await, "fresh index");
        assert!(service.recover(dir.path().into()).await, "existing index");

        let path = crate::library::entry_path(dir.path(), "abcdef123456");
        let entries = path.parent().unwrap().to_path_buf();
        let original = std::fs::metadata(&entries).unwrap().permissions();
        std::fs::set_permissions(&entries, std::fs::Permissions::from_mode(0o000)).unwrap();
        let reconciled = service.recover(dir.path().into()).await;
        std::fs::set_permissions(&entries, original).unwrap();
        assert!(!reconciled, "unreadable source");

        service.shutdown().await;
        writer.shutdown().await;
    }
}
