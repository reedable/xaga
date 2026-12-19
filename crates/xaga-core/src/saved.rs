//! The Rust predicates define Saved. The LanceDB `is_saved` column and
//! `embeddings::db::filter::saved_derived` mirror them for indexed queries without
//! materializing rows in Rust.

use crate::domain::{Entry, Kind};

pub(crate) const ANNOTATION_IS_SAVED: bool = true;

pub(crate) fn entry_is_saved(entry: &Entry) -> bool {
    entry.color.is_some()
        || entry.has_annotations == Some(true)
        || [&entry.tags, &entry.tag_ids]
            .iter()
            .any(|tags| tags.as_deref().is_some_and(|tags| !tags.is_empty()))
}

pub(crate) fn embedded_is_saved(kind: Kind, entry: &Entry, reference: &str) -> bool {
    match kind {
        Kind::Entry => entry_is_saved(entry),
        Kind::Annotation => ANNOTATION_IS_SAVED,
        _ => !reference.is_empty(),
    }
}

// Missing color is represented by the empty string in LanceDB. The items
// column holds an article's indexed annotation IDs.

/// The `is_saved` value of a row, which every write that changes `color` or `tags`
/// derives again. `embeddings::db::filter::saved_derived` selects the same rows.
pub(crate) fn row_is_saved(kind: Kind, color: &str, tags: &[String], items: &[String]) -> bool {
    kind == Kind::Annotation || !color.is_empty() || !tags.is_empty() || !items.is_empty()
}
