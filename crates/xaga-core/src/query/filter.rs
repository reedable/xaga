use crate::domain::effective_at;
use crate::types::{EmbeddedEntry, EntityFilter, Entry, ManagedEntity};

/// The read/bookmark/reference state the list filters need. Implemented by the URL-bearing,
/// stateful entity types (`Entry` and its embedded form) — these are query-layer accessors, not
/// part of the domain `ManagedEntity` contract.
pub trait Filterable {
    fn is_unread(&self) -> bool;
    fn color(&self) -> Option<&str>;
    fn url(&self) -> Option<&str>;
    fn is_saved(&self) -> bool;
}

impl Filterable for Entry {
    fn is_unread(&self) -> bool {
        self.is_unread
    }
    fn color(&self) -> Option<&str> {
        self.color.as_deref()
    }
    fn url(&self) -> Option<&str> {
        Some(&self.url)
    }
    fn is_saved(&self) -> bool {
        Entry::is_saved(self)
    }
}

impl Filterable for EmbeddedEntry {
    fn is_unread(&self) -> bool {
        self.entry.is_unread
    }
    fn color(&self) -> Option<&str> {
        (self.kind == crate::types::Kind::Entry)
            .then_some(self.entry.color.as_deref())
            .flatten()
    }
    fn url(&self) -> Option<&str> {
        Some(&self.entry.url)
    }
    fn is_saved(&self) -> bool {
        match self.kind {
            crate::types::Kind::Entry => self.entry.is_saved(),
            _ => !self.reference.is_empty(),
        }
    }
}

/// Filter `entities` according to `entity_filter` — predicate only, no sorting.
pub async fn filter_entities<T: Filterable>(
    mut entities: Vec<T>,
    entity_filter: &EntityFilter,
) -> std::io::Result<Vec<T>> {
    match entity_filter {
        EntityFilter::All => {}

        EntityFilter::Unread => {
            entities.retain(|i| i.url().is_some() && i.is_unread());
        }

        EntityFilter::Bookmarked => {
            entities.retain(|i| i.color().is_some());
        }

        EntityFilter::Saved => {
            entities.retain(Filterable::is_saved);
        }
    }

    Ok(entities)
}

/// Sorts `entities` newest first by [`effective_at`]. Undated entities go last,
/// and entities with the same date keep their order.
pub fn sort_entities<T: ManagedEntity>(entities: &mut Vec<T>) {
    entities.sort_by_cached_key(|entity| std::cmp::Reverse(effective_at(entity)));
}
