//! The Rust predicates define Saved. The LanceDB `is_saved` column and
//! `embeddings::db::filter::saved_derived` mirror them for indexed queries without
//! materializing rows in Rust.

use crate::domain::{Entry, Kind, Knowable};

pub(crate) const ANNOTATION_IS_SAVED: bool = true;

pub(crate) fn entry_is_saved(entry: &Entry) -> bool {
    entry.color.is_some()
        || entry.has_comment == Knowable::Known(true)
        || entry.has_annotations == Knowable::Known(true)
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

/// The `is_saved` value of a row, which every write that changes `color`, `tags` or
/// `has_comment` derives again. `embeddings::db::filter::IS_SAVED_SQL` is the same rule.
pub(crate) fn row_is_saved(
    kind: Kind,
    color: &str,
    has_comment: bool,
    tags: &[String],
    items: &[String],
) -> bool {
    kind == Kind::Annotation
        || !color.is_empty()
        || has_comment
        || !tags.is_empty()
        || !items.is_empty()
}
