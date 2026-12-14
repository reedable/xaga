use std::{collections::HashSet, path::Path};

use crate::{library, persistence::topics::TopicsError};

/// Lists the Topic’s semantic matches with the given filter and sort.
pub async fn list_topic_entities(
    library_dir: &Path,
    id: &str,
    entity_filter: crate::types::EntityFilter,
    sort: crate::types::EntitySort,
) -> Result<Vec<crate::types::ListEntity>, TopicsError> {
    list_topic_entities_with_writer(library_dir, id, entity_filter, sort, None).await
}

pub async fn list_topic_entities_with_writer(
    library_dir: &Path,
    id: &str,
    entity_filter: crate::types::EntityFilter,
    sort: crate::types::EntitySort,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Vec<crate::types::ListEntity>, TopicsError> {
    if !crate::persistence::entries::is_safe_id(id) {
        return Err(crate::md::MdError::Frontmatter("invalid lookup identity".into()).into());
    }
    let path = library::topic_path(library_dir, id);
    if !tokio::fs::try_exists(&path).await? {
        return Err(TopicsError::NotFound);
    }
    let raw = crate::persistence::identity::read_markdown(
        &path,
        writer,
        crate::persistence::identity::Record::Topic,
    )
    .await
    .map_err(crate::persistence::topics::document_error)?;
    let (fm, _body) = crate::md::parse_indexed(&raw, &path)?;
    let threshold = fm.threshold.unwrap_or(0.8);

    let matches = crate::query::entities::list_embedded_entities(
        library_dir,
        crate::query::entities::EmbeddedEntitySource::RelatedTo {
            id: id.to_string(),
            limit: None,
            // The vector query's distance ceiling is exclusive. Apply the saved
            // threshold below so exact-threshold matches are included.
            min_similarity: Some(-1.0),
            max_similarity: None,
        },
        entity_filter,
    )
    .await
    .unwrap_or_default();

    let mut seen = HashSet::new();
    let mut entities: Vec<_> = matches
        .into_iter()
        .filter(|entity| {
            matches!(
                entity.kind,
                crate::types::Kind::Entry | crate::types::Kind::Annotation
            ) && entity.similarity >= threshold
                && seen.insert(entity.entry.id.clone())
        })
        .map(|entity| crate::types::ListEntity {
            reference: (!entity.reference.is_empty()).then_some(entity.reference),
            ..entity.entry.into()
        })
        .collect();
    if sort == crate::types::EntitySort::Timestamp {
        crate::query::filter::sort_entities(&mut entities);
    }
    Ok(entities)
}
