//! The Rust predicates define Saved. The LanceDB predicate mirrors them for
//! indexed queries without materializing rows in Rust.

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
pub(crate) fn index_predicate(kind: Option<Kind>) -> String {
    const ENTRY: &str = "(color != '' OR array_length(tags) > 0 OR array_length(items) > 0)";
    match kind {
        None => format!("(kind = 'annotation' OR {ENTRY})"),
        Some(Kind::Annotation) => ANNOTATION_IS_SAVED.to_string(),
        Some(_) => ENTRY.into(),
    }
}
