//! Bookmark HTML import/export, orchestrated entirely on the native side.
//!
//! Same rationale as `super::feeds`: no path is accepted from the webview.
//! See docs/architecture/security/command_surface.md and docs/architecture/runtime/layer_ownership.md.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use xaga_core::embeddings::{INDEX_BATCH_SIZE, Message, Tier};
use xaga_core::events::DomainEvent;
use xaga_core::persistence::bookmarks;
use xaga_core::tags::EntryTagChange;

use crate::AppState;
use crate::error::AppError;

#[derive(Serialize, Clone)]
pub(crate) struct BookmarkImportResult {
    pub added: Vec<String>,
    pub updated: Vec<String>,
    pub failed: usize,
}

pub(crate) async fn import_bookmarks(
    state: &AppState,
    file_path: &Path,
    emit: impl Fn(DomainEvent),
) -> Result<BookmarkImportResult, AppError> {
    let writer = crate::commands::require_writer(state)?;

    let max_bytes = *state.import_max_bytes.read().unwrap();
    let metadata = tokio::fs::metadata(file_path)
        .await
        .map_err(|e| e.to_string())?;
    if metadata.len() > max_bytes {
        log::warn!(
            "import file is {} bytes, exceeding the {} byte limit",
            metadata.len(),
            max_bytes
        );
        return Err(AppError::ImportTooLarge);
    }

    let html = tokio::fs::read_to_string(file_path)
        .await
        .map_err(|e| e.to_string())?;
    let result = bookmarks::import_bookmarks(&writer, &html)
        .await
        .map_err(AppError::from)?;

    // The files are saved, so both kinds of index update are queued in bounded batches.
    // This is user-initiated CRUD (the user ran the import and is waiting), so they ride
    // Interactive (T1); a new article's embedding follows to Regular via `embed_follow`, per
    // the priority definitions in the embedding service's `run_loop`. A new Entry carries its
    // parsed payload. An existing Entry only received a bookmark color, tags and an import date. Each tag
    // is its own job, because the service must remember it over older queued snapshots. The
    // batch then copies the saved colors and import dates to the rows. Batches are queued one at a time so
    // another change waits behind at most one of them.
    for tag in result.created_tags {
        emit(DomainEvent::TagCreated(tag));
    }
    let added_ids: Vec<String> = result.added.iter().map(|entry| entry.id.clone()).collect();
    state.enqueue_entries(Tier::Interactive, result.added);
    let updated_ids: Vec<String> = result.updated.into_iter().map(|entry| entry.id).collect();
    for (ids, changes) in update_batches(&updated_ids, result.tag_changes) {
        for change in changes {
            state.enqueue(Tier::Interactive, Message::SetEntryTag(change.clone()));
            emit(DomainEvent::EntryTagsChanged(change));
        }
        state.sync_saved_states(ids).await;
    }
    // The UI reads Imported again when the import ends, so wait for the new rows too.
    if updated_ids.is_empty() {
        state.sync_saved_states(Vec::new()).await;
    }

    Ok(BookmarkImportResult {
        added: added_ids,
        updated: updated_ids,
        failed: result.failed.len(),
    })
}

/// Splits the updated Entries into index batches, each with the tags its Entries gained.
fn update_batches(
    updated: &[String],
    changes: Vec<EntryTagChange>,
) -> Vec<(Vec<String>, Vec<EntryTagChange>)> {
    let mut gained: HashMap<String, Vec<EntryTagChange>> = HashMap::new();
    for change in changes {
        gained
            .entry(change.entry_id.clone())
            .or_default()
            .push(change);
    }
    updated
        .chunks(INDEX_BATCH_SIZE)
        .map(|ids| {
            let changes = ids.iter().filter_map(|id| gained.remove(id)).flatten();
            (ids.to_vec(), changes.collect())
        })
        .collect()
}

pub(crate) async fn export_bookmarks(state: &AppState, file_path: &Path) -> Result<(), AppError> {
    let data_dir = state.library_path();
    bookmarks::export_bookmarks_with_writer(&data_dir, file_path, state.writer().as_ref())
        .await
        .map_err(AppError::from)
}

pub(crate) async fn export_tagged_articles(
    state: &AppState,
    tag_id: &str,
    file_path: &Path,
) -> Result<(), AppError> {
    let data_dir = state.library_path();
    bookmarks::export_tagged_articles(&data_dir, tag_id, file_path, state.writer().as_ref())
        .await
        .map_err(AppError::from)
}

/// The longest file name that macOS file systems accept is 255 bytes.
const MAX_FILE_STEM_BYTES: usize = 200;

/// A file name for the articles of the Tag called `tag_name`. Tag names can hold
/// characters that a file name cannot.
pub(crate) fn tag_file_name(tag_name: &str) -> String {
    let mut stem: String = tag_name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':') {
                '-'
            } else {
                c
            }
        })
        .collect();
    // A leading period would hide the file.
    if stem.starts_with('.') {
        stem.replace_range(..1, "-");
    }
    while stem.len() > MAX_FILE_STEM_BYTES {
        stem.pop();
    }
    format!("{stem}.html")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gained_tag_is_queued_with_the_batch_of_its_article() {
        let updated: Vec<String> = (0..INDEX_BATCH_SIZE + 2).map(|n| n.to_string()).collect();
        let last = updated.last().unwrap().clone();
        let change = |entry: &str, tag: &str| EntryTagChange {
            entry_id: entry.into(),
            tag_id: tag.into(),
            assigned: true,
        };
        let batches = update_batches(
            &updated,
            vec![change("3", "a"), change("3", "b"), change(&last, "a")],
        );
        let sizes: Vec<_> = batches.iter().map(|(ids, _)| ids.len()).collect();
        assert_eq!(sizes, [INDEX_BATCH_SIZE, 2]);
        let queued = |batch: usize| -> Vec<(&str, &str)> {
            let changes = batches[batch].1.iter();
            changes
                .map(|change| (change.entry_id.as_str(), change.tag_id.as_str()))
                .collect()
        };
        assert_eq!(queued(0), [("3", "a"), ("3", "b")]);
        assert_eq!(queued(1), [(last.as_str(), "a")]);
    }

    #[test]
    fn a_tag_name_becomes_a_usable_file_name() {
        assert_eq!(tag_file_name("research"), "research.html");
        assert_eq!(tag_file_name("Café 研究"), "Café 研究.html");
        assert_eq!(tag_file_name("../etc/a:b\\c\n"), "-.-etc-a-b-c.html");
        assert_eq!(tag_file_name(".hidden"), "-hidden.html");
        let long = tag_file_name(&"研".repeat(300));
        assert!(long.len() <= 255 && long.ends_with("研.html"));
    }
}
