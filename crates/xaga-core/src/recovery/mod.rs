//! Recovery: the reconcile-side bridge over persistence + embeddings, mirroring `query` (the
//! read-side). Recovery operations own the *what* — what to reconcile — and delegate the *how*
//! (read/write) to persistence and embeddings primitives.
//!
//!   embeddings   — walk the filesystem, stream entities needing embedding to a `CorrectionSink`, return the residue
//!   inline       — CLI sink: collect, then embed in-process
//!   dispatch     — service sink for routine recovery: enqueue corrections onto the embedding tiers
//!   staged       — service sink for a build of the whole index: stream the missing rows to the service

pub(crate) mod dispatch;
pub(crate) mod embeddings;
pub mod inline;
#[cfg(all(test, target_os = "macos"))]
mod memory_scaling;
pub(crate) mod staged;

use crate::types::{Article, Entry, Feed, Topic};

/// Receives each entity that needs embedding as `scan_library` walks the library, so the
/// caller decides how to apply the work without the scan materializing the whole corpus. The
/// service path enqueues onto the embedding tiers; the CLI path collects for in-process embedding.
/// Sync by necessity — the walk's visitor cannot await (see `fs::for_each_file`).
pub(crate) trait CorrectionSink {
    fn topic(&mut self, topic: Topic);
    fn entry(&mut self, entry: Entry);
    fn article(
        &mut self,
        article: Article,
        tag_ids: Vec<String>,
        annotation_tag_ids: crate::tags::AnnotationTagIds,
    );

    /// The sink of a build of the whole index. The scan then leaves missing vectors to the build's
    /// second stage, reads Feeds before articles, and writes nothing to the index itself.
    fn staged(&mut self) -> Option<&mut staged::StagedSink> {
        None
    }
}

/// The post-walk residue of a library scan: the parts that can only be known once every file has been
/// seen, so they cannot stream entity-by-entity to the [`CorrectionSink`]. Entity embeds stream during the
/// walk; these are returned.
pub(crate) struct ScanResidue {
    /// All current feed rows to (re)embed. Feeds have no `.md`, so they're listed, not walked.
    pub to_embed_feeds: Vec<Feed>,
    /// Each article's Feed IDs, sorted, from every `.atom`; `None` when a Feed file
    /// could not be read, so membership must not be reconciled.
    pub feed_members: Option<std::collections::HashMap<String, Vec<String>>>,
    /// IDs of LanceDB rows (entities or feeds) whose source no longer exists on disk.
    pub to_delete: Vec<String>,
    /// Whether every source was read. When false, `to_delete` was withheld.
    pub complete: bool,
}
