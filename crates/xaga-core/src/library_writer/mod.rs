//! The library writer: the single component through which every library `.md` write
//! flows in the one read-write instance (docs/architecture/runtime/single_writer_library_lock.md).
//!
//! Owns the library `FileLock` (no writer, no writes) and serializes writes per entity
//! file — the whole read-modify-write runs inside a lane, so two operations on the same
//! file can never interleave (the annotation-clobber class), while writes to different
//! files run in parallel. Peer to — not part of — the `EmbeddingService`: this component
//! owns `.md` writes; LanceDB writes stay with the service's queue. Files remain the
//! source of truth; LanceDB is updated downstream of the file write, exactly as before.

mod operations;
mod scheduler;
mod submission;
mod trash;

use operations::Op;
use scheduler::dispatch_loop;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use tokio::sync::oneshot;

use std::collections::HashSet;

use crate::atom::Atom;
use crate::fs::FileLock;
use crate::library::LibraryLocation;
use crate::persistence::entries::EntryError;
use crate::persistence::feeds::FeedError;
use crate::persistence::topics::TopicsError;
use crate::persistence::{articles, entries, feeds, topics};
use crate::types::{Annotation, Article, Entry, Feed, Topic};

/// Whether the writer that holds the library lock has lost it. It grants no write
/// access; it only lets a commit path refuse. Leaked per writer so it stays `Copy`.
#[derive(Clone, Copy)]
pub(crate) struct Ownership(&'static AtomicBool);

impl Ownership {
    /// Refuses a commit once write ownership is lost. Call immediately before the
    /// commit; one already submitted may finish.
    pub(crate) fn ensure_owned(self) -> std::io::Result<()> {
        if self.0.load(Ordering::SeqCst) {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "library write ownership lost",
            ))
        } else {
            Ok(())
        }
    }
}

/// Proof of the write right: a capability that every `pub(crate)` persistence
/// write requires. Its field is private to this module, so it can be constructed ONLY here
/// (the writer mints one at `start`, having taken the library lock). A future in-crate
/// caller that tried to call a persistence write directly — bypassing the writer's per-file
/// serialization — could not, because it cannot obtain a `WriteToken`. C5 already made the
/// write functions `pub(crate)` (no src-tauri caller); this makes even an in-crate bypass a
/// compile error. Copy so the writer can hand it to each spawned lane task freely.
///
/// It carries the writer's [`Ownership`], checked immediately before every live commit.
#[derive(Clone, Copy)]
pub(crate) struct WriteToken(Ownership);

impl WriteToken {
    /// Private: only the writer, holding the lock, mints tokens.
    fn new(ownership: Ownership) -> Self {
        WriteToken(ownership)
    }

    pub(crate) fn ensure_owned(self) -> std::io::Result<()> {
        self.0.ensure_owned()
    }

    /// Test-only constructor so persistence-layer unit tests can call write functions
    /// directly without standing up a writer.
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        static OWNED: AtomicBool = AtomicBool::new(false);
        WriteToken(Ownership(&OWNED))
    }
}

/// Queue priority for a write request.
///
/// NOTE: Different from the embeddings queue's tiers.
///
/// - `Interactive`: user content (annotations, tag toggles, topic edits).
///   Served first. Drained to disk at shutdown.
/// - `Regular`: content a feed refresh can recreate. Dropped at shutdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Interactive,
    Regular,
}

/// Why a write did not execute. Persistence failures pass through wrapped; the
/// writer-level cases are the queue refusing or disappearing.
#[derive(Debug, thiserror::Error)]
pub enum WriterError {
    #[error(transparent)]
    LibraryFormat(#[from] crate::library::LibraryFormatError),
    #[error(transparent)]
    SmartFolders(#[from] crate::smart_folders::SmartFolderError),
    #[error(transparent)]
    Favorites(#[from] crate::favorites::FavoritesError),
    #[error(transparent)]
    Tags(#[from] crate::tags::TagsError),
    #[error("{0}")]
    Entry(#[from] EntryError),
    #[error("{0}")]
    Topic(#[from] TopicsError),
    #[error("{0}")]
    Feed(#[from] FeedError),
    /// The write was refused because the writer is shutting down (Regular backlog is
    /// dropped — re-derivable by definition of the tier).
    #[error("library writer is shutting down; write refused")]
    ShuttingDown,
    /// The held lock no longer matches the library's lock file.
    #[error("library write ownership lost; write refused")]
    OwnershipLost,
    /// The writer is gone (channel closed) — should not happen while the app runs.
    #[error("library writer is not running")]
    Closed,
}

impl WriterError {
    // Stable code the UI matches on. Wrapped errors delegate to the inner
    // code — a write that fails on an entry surfaces as `entry:*`, not a
    // generic writer code. Generated into the UI's `ERROR_CODE`.
    crate::error_codes! {
        pub,
        from {
            Tags: crate::tags::TagsError,
            SmartFolders: crate::smart_folders::SmartFolderError,
            Favorites: crate::favorites::FavoritesError,
            Entry: EntryError,
            Topic: TopicsError,
            Feed: FeedError,
        }
        WriterError::LibraryFormat(_) => "writer:library-format",
        WriterError::ShuttingDown => "writer:shutting-down",
        WriterError::OwnershipLost => "writer:ownership-lost",
        WriterError::Closed => "writer:closed",
    }

    /// User-safe message. Full detail stays in `Display`.
    pub(crate) fn user_message(&self) -> &'static str {
        match self {
            WriterError::LibraryFormat(e) => e.user_message(),
            WriterError::Tags(e) => e.user_message(),
            WriterError::SmartFolders(e) => e.user_message(),
            WriterError::Favorites(e) => e.user_message(),
            WriterError::Entry(e) => e.user_message(),
            WriterError::Topic(e) => e.user_message(),
            WriterError::Feed(e) => e.user_message(),
            WriterError::ShuttingDown => "The app is shutting down; your change wasn't saved.",
            WriterError::OwnershipLost => {
                "Xaga lost write access to this library; your change wasn't saved."
            }
            WriterError::Closed => "Couldn't save your change right now.",
        }
    }
}

/// The result of a [`LibraryWriter::bookmark_entry`]: whether the bookmark created a new
/// entry (carrying its Article, for indexing) or marked an existing one (its Entry and
/// the tags it gained). The loaded Article payload is boxed rather than inlined in every
/// outcome.
pub(crate) enum BookmarkOutcome {
    Added(Box<Entry>),
    Updated(Box<Entry>, Vec<crate::tags::EntryTagChange>),
}

/// One file-scoped write operation (the unit of work is the file; multi-file
/// commands submit N independent requests and cross-file intermediate states are
/// recovery's concern). Each variant mirrors a persistence write function and carries its
/// typed responder.
enum Msg {
    // `Op` is large (the SaveArticle variant carries several owned strings); box it so a
    // queued message stays small.
    Submit(Tier, Box<Op>),
    /// Begin shutdown: drain Interactive (backlog and in-flight complete), drop Regular
    /// backlog (each refused with `ShuttingDown`), then ack.
    Shutdown(oneshot::Sender<()>),
    /// Refuse every queued op with `OwnershipLost`, wait for in-flight ops, then ack.
    Abort(oneshot::Sender<()>),
}

// Article saves can publish favicon references across independent entry lanes.
// A scan may authorize cleanup only if no save overlaps it, and deletion
// must exclude new saves until it finishes.
#[derive(Default)]
struct FaviconWrites {
    saves: tokio::sync::RwLock<()>,
    generation: AtomicU64,
}

/// Handle to the running writer. Cloneable; all clones feed the one dispatcher.
/// Suppression snapshot shared by one Feed refresh's Entry operations.
pub(crate) struct FeedSuppression {
    feed_id: String,
    snapshot: tokio::sync::Mutex<Option<(u64, std::collections::HashSet<String>)>>,
}

impl FeedSuppression {
    pub(crate) fn new(feed_id: String) -> Self {
        Self {
            feed_id,
            snapshot: Default::default(),
        }
    }
    async fn contains(
        &self,
        library: &std::path::Path,
        url: &str,
        revision: &std::sync::atomic::AtomicU64,
    ) -> Result<bool, WriterError> {
        let mut snapshot = self.snapshot.lock().await;
        let current = revision.load(std::sync::atomic::Ordering::Acquire);
        if snapshot
            .as_ref()
            .is_none_or(|(previous, _)| *previous != current)
        {
            let urls = crate::persistence::feeds::read_deleted_urls(library, &self.feed_id).await?;
            *snapshot = Some((current, urls));
        }
        Ok(snapshot
            .as_ref()
            .expect("initialized snapshot")
            .1
            .contains(url))
    }
}

#[derive(Clone)]
pub struct LibraryWriter {
    tx: flume::Sender<Msg>,
    feed_suppression_revision: Arc<std::sync::atomic::AtomicU64>,
    trash_deletion: Arc<tokio::sync::Mutex<()>>,
    // A new rename may start while the previous worker is still returning from Finish.
    pub(crate) rename_generations: Arc<std::sync::Mutex<HashMap<String, u64>>>,
    pub(crate) rename_permits: Arc<tokio::sync::Semaphore>,
    pub(crate) rename_tasks: Arc<std::sync::Mutex<HashMap<String, tokio::task::JoinHandle<()>>>>,
    pub(crate) tag_updates: flume::Sender<Result<crate::tags::TagSnapshot, WriterError>>,
    tag_updates_rx: flume::Receiver<Result<crate::tags::TagSnapshot, WriterError>>,
    lock: Arc<std::sync::Mutex<Option<Arc<FileLock>>>>,
    shutdown_guard: Arc<tokio::sync::Mutex<()>>,
    /// Read-held by multi-file operations whose remaining writes shutdown must accept.
    shutdown_deferrals: Arc<tokio::sync::RwLock<()>>,
    location: LibraryLocation,
    favicon_writes: Arc<FaviconWrites>,
    /// Set once `shutdown()` begins; makes `submit` refuse new work synchronously so
    /// nothing lands in the channel after the dispatcher stops draining it.
    shutting_down: Arc<std::sync::atomic::AtomicBool>,
    /// Set once `abort()` begins; read through [`Ownership`].
    aborted: &'static AtomicBool,
}

impl LibraryWriter {
    /// Starts the writer for the library at `location`, taking ownership of the library lock — the
    /// writer existing IS the read-write mode; without the lock it cannot be constructed.
    /// Runs its dispatcher on a dedicated thread with its own runtime (the same pattern
    /// as `EmbeddingService`), so it is alive before and independent of the service.
    pub fn start(location: LibraryLocation, lock: FileLock) -> Self {
        let lock = Arc::new(lock);
        let (tx, rx) = flume::unbounded::<Msg>();

        let aborted: &'static AtomicBool = Box::leak(Box::default());
        let token = WriteToken::new(Ownership(aborted));
        let dir = location.root().to_owned();
        let favicon_writes = Arc::new(FaviconWrites::default());
        let writer_favicons = favicon_writes.clone();
        std::thread::Builder::new()
            .name("library-writer".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("failed to build library writer runtime");
                rt.block_on(dispatch_loop(dir, rx, token, writer_favicons));
            })
            .expect("failed to spawn library writer thread");

        let (tag_updates, tag_updates_rx) = flume::unbounded();
        Self {
            rename_generations: Default::default(),
            rename_permits: Arc::new(tokio::sync::Semaphore::new(4)),
            rename_tasks: Default::default(),
            tag_updates,
            tag_updates_rx,
            tx,
            feed_suppression_revision: Default::default(),
            trash_deletion: Default::default(),
            lock: Arc::new(std::sync::Mutex::new(Some(lock))),
            shutdown_guard: Default::default(),
            shutdown_deferrals: Default::default(),
            location,
            favicon_writes,
            shutting_down: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            aborted,
        }
    }

    /// The held library lock — shared with the `EmbeddingService`, which keeps its own
    /// `Arc` for its lifetime.
    ///
    /// Panics if called after the writer has completed shutdown.
    pub fn lock(&self) -> Arc<FileLock> {
        self.lock
            .lock()
            .unwrap()
            .as_ref()
            .expect("library writer has shut down")
            .clone()
    }

    /// Whether the writer's held lock still matches the library's lock file. False
    /// once shutdown has released the lock.
    pub fn is_ownership_valid(&self) -> bool {
        self.lock
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|lock| crate::library::is_lock_current(&self.location, lock))
    }

    /// For consumers that commit under this writer's lock outside its lanes.
    pub(crate) fn ownership(&self) -> Ownership {
        Ownership(self.aborted)
    }

    pub(crate) fn location(&self) -> &LibraryLocation {
        &self.location
    }

    pub(crate) fn library_dir(&self) -> &std::path::Path {
        self.location.root()
    }

    pub(crate) fn favicon_scan_generation(&self) -> Option<u64> {
        let _idle = self.favicon_writes.saves.try_write().ok()?;
        Some(self.favicon_writes.generation.load(Ordering::Relaxed))
    }

    /// Keeps [`Self::shutdown`] accepting writes until the returned guard drops. A
    /// user action that submits its Interactive writes gradually holds this so
    /// quitting does not discard the rest. It does not delay [`Self::abort`].
    pub async fn defer_shutdown(&self) -> tokio::sync::OwnedRwLockReadGuard<()> {
        self.shutdown_deferrals.clone().read_owned().await
    }

    /// Graceful shutdown: Interactive backlog drains to disk, Regular backlog is refused
    /// (re-derivable by tier contract), in-flight writes complete. Resolves when the
    /// last write is durable and the writer's lock hold is released, even if command
    /// handles remain alive. Independent service/database lock holds remain valid.
    pub async fn shutdown(&self) {
        // Concurrent callers must wait for the same drain and rename-task join before
        // any of them can release the lock or report shutdown complete.
        let _shutdown = self.shutdown_guard.lock().await;
        drop(self.shutdown_deferrals.write().await);
        // Close the inflow FIRST (submit now fast-fails), so the set of messages the
        // dispatcher must drain is bounded and it can reach a quiescent channel.
        self.shutting_down
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let (ack_tx, ack_rx) = oneshot::channel();
        if self.tx.send(Msg::Shutdown(ack_tx)).is_ok() {
            let _ = ack_rx.await;
        }
        self.release().await;
    }

    /// Ends the writer after write ownership is lost: new and queued writes are
    /// refused. Writes already executing run to completion before this resolves.
    pub async fn abort(&self) {
        self.aborted
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.shutting_down
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let (ack_tx, ack_rx) = oneshot::channel();
        // Sent before waiting on the guard, so an abort overtakes a drain in progress.
        if self.tx.send(Msg::Abort(ack_tx)).is_ok() {
            let _ = ack_rx.await;
        }
        let _shutdown = self.shutdown_guard.lock().await;
        self.release().await;
    }

    /// Why the writer is refusing work.
    pub(crate) fn refusal(&self) -> WriterError {
        if self.aborted.load(std::sync::atomic::Ordering::SeqCst) {
            WriterError::OwnershipLost
        } else {
            WriterError::ShuttingDown
        }
    }

    async fn release(&self) {
        let tasks = std::mem::take(&mut *self.rename_tasks.lock().unwrap());
        for (_, task) in tasks {
            let _ = task.await;
        }
        self.lock.lock().unwrap().take();
    }
}

#[cfg(test)]
mod resource_lifecycle_tests;

#[cfg(test)]
mod tests;
