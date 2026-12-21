use std::{collections::HashSet, path::Path};

use crate::{library, persistence::topics::TopicsError};

/// How far below a Topic's threshold the vector query reaches. It exceeds f32 rounding
/// in the stored distance; the exact threshold is applied to the results.
const THRESHOLD_QUERY_MARGIN: f32 = 1e-3;

/// A Topic the Inspector can display and select by identity.
#[derive(serde::Serialize)]
pub struct SimilarTopic {
    id: String,
    title: String,
}

/// Returns all Topics at or above the threshold in similarity order.
pub async fn list_similar_topics(
    library_dir: &Path,
    id: &str,
    threshold: f32,
) -> Result<Option<Vec<SimilarTopic>>, crate::query::entities::EntityError> {
    let db = crate::embeddings::EmbeddingsDb::open_readonly(library_dir).await?;
    let matches = db
        .search_related_if_available(
            id,
            None,
            Some(threshold - THRESHOLD_QUERY_MARGIN),
            None,
            Some(&[crate::types::Kind::Topic]),
        )
        .await?;
    let mut seen = HashSet::new();
    Ok(matches.map(|matches| {
        matches
            .into_iter()
            .filter(|row| row.similarity >= threshold && seen.insert(row.entry.id.clone()))
            .map(|row| SimilarTopic {
                id: row.entry.id,
                title: row.entry.title,
            })
            .collect()
    }))
}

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
    require_topic(library_dir, id, writer).await?;
    let matches = match crate::embeddings::EmbeddingsDb::open_readonly(library_dir).await {
        Ok(db) => db.topic_members(id, None).await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    let mut entities: Vec<_> = matches
        .into_iter()
        .filter(|entity| crate::query::filter::matches_filter(entity, &entity_filter))
        .map(topic_list_entity)
        .collect();
    if sort == crate::types::EntitySort::Timestamp {
        crate::query::filter::sort_entities(&mut entities);
    }
    Ok(entities)
}

pub(crate) fn topic_list_entity(entity: crate::types::EmbeddedEntry) -> crate::types::ListEntity {
    crate::types::ListEntity {
        is_saved: crate::saved::embedded_is_saved(entity.kind, &entity.entry, &entity.reference),
        reference: (!entity.reference.is_empty()).then_some(entity.reference),
        ..entity.entry.into()
    }
}

/// How many items outside Trash belong to a Topic, and how many of them are
/// unread articles and Saved.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TopicCounts {
    pub entry_count: usize,
    pub unread_count: usize,
    pub saved_count: usize,
}

/// The counts of every Topic some item belongs to, by Topic ID, read in one pass.
pub async fn topic_counts(
    db: &crate::embeddings::EmbeddingsDb,
) -> Result<std::collections::HashMap<String, TopicCounts>, crate::embeddings::EmbeddingsError> {
    db.reload().await?;
    let mut counts = std::collections::HashMap::<String, TopicCounts>::new();
    for item in db.list_topic_members().await? {
        let row = topic_list_entity(item.row);
        for id in item.topic_ids {
            let counts = counts.entry(id).or_default();
            counts.entry_count += 1;
            counts.unread_count += usize::from(row.reference.is_none() && row.is_unread);
            counts.saved_count += usize::from(row.is_saved);
        }
    }
    Ok(counts)
}

/// Fails unless the Topic `id` has a file.
async fn require_topic(
    library_dir: &Path,
    id: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<(), TopicsError> {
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
    crate::md::parse_indexed(&raw, &path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::embeddings::{EmbeddingsDb, db::EmbeddingEntry};
    use crate::library;
    use crate::types::{EntityFilter, EntitySort};

    fn vector(x: f32, y: f32) -> Vec<f32> {
        let mut vector = vec![0.0; 384];
        vector[0] = x;
        vector[1] = y;
        vector
    }

    #[tokio::test]
    async fn inspector_topics_include_all_matches_at_or_above_the_threshold() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let lock = library::acquire_lock(dir).unwrap();
        let path = library::entry_path(dir, "article");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "---\nid: article\nsource: https://example.org/article\n---\nBody\n",
        )
        .unwrap();
        let article = crate::persistence::articles::read_article(dir, "article")
            .await
            .unwrap();
        let db = EmbeddingsDb::open_writer(dir, &lock).await.unwrap();
        let mut rows = vec![EmbeddingEntry::from_article(
            &article,
            Some(vector(1.0, 0.0)),
            vec![],
        )];
        for i in 0..16 {
            let id = format!("topic-{i:02}");
            let path = library::topic_path(dir, &id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                &path,
                format!("---\nid: {id}\ntitle: Topic {i}\nthreshold: 1.0\n---\n"),
            )
            .unwrap();
            let topic = crate::persistence::topics::read_topic(dir, &id)
                .await
                .unwrap();
            let embedding = match i {
                0 => Some(vector(0.0, 1.0)),
                14 => Some(vector(-0.1, 1.0)),
                15 => None,
                _ => Some(vector(1.0, 0.0)),
            };
            rows.push(EmbeddingEntry::from_topic(&topic, embedding));
        }
        db.add_batch(rows).await.unwrap();

        let topics = super::list_similar_topics(dir, "article", 0.0)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(topics.len(), 14);
        assert_eq!(topics.last().unwrap().title, "Topic 0");
        assert!(topics[..13].iter().all(|topic| topic.id != "topic-00"));
        assert!(
            super::list_similar_topics(dir, "missing", 0.0)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn topic_members_include_the_exact_threshold_and_exclude_rows_below_it() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let lock = library::acquire_lock(dir).unwrap();
        let topic = library::topic_path(dir, "topic");
        std::fs::create_dir_all(topic.parent().unwrap()).unwrap();
        std::fs::write(
            &topic,
            "---\nid: topic\ntitle: Topic\nthreshold: 0.0\n---\n",
        )
        .unwrap();
        for id in ["exact", "below", "close"] {
            let path = library::entry_path(dir, id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                &path,
                format!("---\nid: {id}\nsource: https://example.org/{id}\n---\nBody\n"),
            )
            .unwrap();
        }
        let topic = crate::persistence::topics::read_topic(dir, "topic")
            .await
            .unwrap();
        let article = |id: &'static str| async move {
            crate::persistence::articles::read_article(dir, id)
                .await
                .unwrap()
        };
        let db = EmbeddingsDb::open_writer(dir, &lock).await.unwrap();
        // Orthogonal vectors have cosine similarity exactly 0.0, the saved threshold.
        db.add_batch(vec![EmbeddingEntry::from_topic(
            &topic,
            Some(vector(1.0, 0.0)),
        )])
        .await
        .unwrap();
        db.load_library_topics(dir).await.unwrap();
        db.add_batch(vec![
            EmbeddingEntry::from_article(&article("exact").await, Some(vector(0.0, 1.0)), vec![]),
            EmbeddingEntry::from_article(&article("below").await, Some(vector(-0.1, 1.0)), vec![]),
            EmbeddingEntry::from_article(&article("close").await, Some(vector(1.0, 0.1)), vec![]),
        ])
        .await
        .unwrap();

        let matches =
            super::list_topic_entities(dir, "topic", EntityFilter::All, EntitySort::Similarity)
                .await
                .unwrap();
        assert_eq!(
            matches
                .into_iter()
                .map(|entry| entry.id)
                .collect::<Vec<_>>(),
            ["close", "exact"]
        );
    }
}
