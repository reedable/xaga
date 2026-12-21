use crate::domain::effective_at_as;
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
        crate::saved::embedded_is_saved(self.kind, &self.entry, &self.reference)
    }
}

/// Filter `entities` according to `entity_filter` — predicate only, no sorting.
pub async fn filter_entities<T: Filterable>(
    mut entities: Vec<T>,
    entity_filter: &EntityFilter,
) -> std::io::Result<Vec<T>> {
    entities.retain(|entity| matches_filter(entity, entity_filter));
    Ok(entities)
}

pub(crate) fn matches_filter(entity: &impl Filterable, filter: &EntityFilter) -> bool {
    match filter {
        EntityFilter::All => true,
        EntityFilter::Unread => entity.url().is_some() && entity.is_unread(),
        EntityFilter::Bookmarked => entity.color().is_some(),
        EntityFilter::Saved => entity.is_saved(),
    }
}

/// Sorts `entities` newest first by [`effective_at_as`], evaluated once at the
/// time of the call. Undated entities go last, and entities with the same date
/// keep their order.
pub fn sort_entities<T: ManagedEntity>(entities: &mut Vec<T>) {
    let now = chrono::Utc::now();
    entities.sort_by_cached_key(|entity| std::cmp::Reverse(effective_at_as(entity, now)));
}
