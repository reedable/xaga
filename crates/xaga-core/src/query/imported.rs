//! The Imported view: articles that a bookmark import listed, latest import first.

use std::path::Path;

use chrono::DateTime;
use serde::Serialize;

use super::entities::Result;
use crate::{
    embeddings::EmbeddingsDb,
    library_writer::LibraryWriter,
    types::{EntityFilter, Entry},
};

/// An article in the Imported view, with the import that places it there.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ImportedEntry {
    #[cfg_attr(
        feature = "typescript",
        ts(as = "crate::domain::EntryPayload<'static>")
    )]
    pub entry: Entry,
    pub imported_at: String,
}

/// Lists the imported articles outside Trash from the index.
pub async fn list_imported_entries(
    db: &EmbeddingsDb,
    entity_filter: EntityFilter,
) -> Result<Vec<ImportedEntry>> {
    Ok(by_import(db.list_imported_entries(entity_filter).await?))
}

/// Lists the imported articles outside Trash without opening the index.
pub async fn list_imported_entries_from_files(
    library_dir: &Path,
    entity_filter: EntityFilter,
    writer: Option<&LibraryWriter>,
) -> Vec<ImportedEntry> {
    let mut entries = Vec::new();
    crate::persistence::walk::for_each_entry(
        library_dir,
        |(entry, _)| {
            let include = match entity_filter {
                EntityFilter::All => true,
                EntityFilter::Unread => entry.is_unread,
                EntityFilter::Bookmarked => entry.color.is_some(),
                EntityFilter::Saved => entry.is_saved(),
            };
            if include {
                entries.push(entry);
            }
        },
        writer,
    )
    .await;
    by_import(entries)
}

/// The latest import first, and the newest article first within an import.
fn by_import(mut entries: Vec<Entry>) -> Vec<ImportedEntry> {
    entries.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    super::filter::sort_entities(&mut entries);
    let mut imported: Vec<ImportedEntry> = entries
        .into_iter()
        .filter_map(|mut entry| {
            let imported_at = std::mem::take(&mut entry.imported_at).known().flatten()?;
            Some(ImportedEntry { entry, imported_at })
        })
        .collect();
    imported.sort_by_cached_key(|imported| {
        std::cmp::Reverse(DateTime::parse_from_rfc3339(&imported.imported_at).ok())
    });
    imported
}
