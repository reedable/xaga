//! Tag browsing: the items that carry every selected Tag, and the counts of each Tag.

use crate::{
    embeddings::{EmbeddingsDb, EmbeddingsError, TagCounts},
    tags::Tags,
    types::{EntityFilter, ListEntity},
};

/// Lists the items that carry every Tag in `tag_ids`, or none when one cannot be used.
pub async fn list_tag_entities(
    registry: &Tags,
    db: &EmbeddingsDb,
    tag_ids: &[String],
    entity_filter: EntityFilter,
) -> Result<Vec<ListEntity>, EmbeddingsError> {
    let Ok(selection) = registry.snapshot().select(tag_ids) else {
        return Ok(Vec::new());
    };
    db.reload().await?;
    db.list_tag_entity_groups(&selection.groups, entity_filter)
        .await
}

/// Counts the unread Entries that carry every Tag in `tag_ids`, or zero when one
/// cannot be used.
pub async fn count_tag_unread(
    registry: &Tags,
    db: &EmbeddingsDb,
    tag_ids: &[String],
) -> Result<usize, EmbeddingsError> {
    let Ok(selection) = registry.snapshot().select(tag_ids) else {
        return Ok(0);
    };
    db.reload().await?;
    db.count_tag_group_unread(&selection.groups).await
}

/// The unread and Saved counts of every Tag with an assignment. Tags being merged
/// are counted together under the surviving ID.
pub async fn count_tags(
    registry: &Tags,
    db: &EmbeddingsDb,
) -> Result<Vec<TagCounts>, EmbeddingsError> {
    db.reload().await?;
    db.count_tags(&registry.snapshot().survivors()).await
}

#[cfg(test)]
mod tests;
