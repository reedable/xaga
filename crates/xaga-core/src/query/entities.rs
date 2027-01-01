use std::{collections::HashSet, path::Path};

use thiserror::Error;

use crate::{
    embeddings::EmbeddingsDb,
    query::filter,
    types::{
        EmbeddedEntity, EmbeddedEntry, EmbeddedFeed, EmbeddedTopic, EntityFilter, Kind, ListEntity,
        Topic,
    },
};

/// Kinds the Inspector's Related view lists. Topics and Feeds have their own views, so they
/// are excluded before the result limit applies.
const RELATED_KINDS: &[Kind] = &[Kind::Entry, Kind::Annotation, Kind::Note];

// ── EmbeddedEntitySource ──────────────────────────────────────────────────────────

/// Describes the source for an embedding similarity query.
pub enum EmbeddedEntitySource {
    /// Entities related to a given entity, ranked by embedding similarity.
    RelatedTo {
        id: String,
        limit: Option<usize>,
        min_similarity: Option<f32>,
        max_similarity: Option<f32>,
    },
    /// Entities related to an arbitrary pre-computed query vector (e.g. from embedded search text).
    RelatedToVector {
        vector: Vec<f32>,
        limit: Option<usize>,
        min_similarity: Option<f32>,
        max_similarity: Option<f32>,
    },
}

// ── Error ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Error)]
pub enum EntityError {
    #[error(transparent)]
    Embeddings(#[from] crate::embeddings::EmbeddingsError),
    #[error(transparent)]
    Topics(#[from] crate::persistence::topics::TopicsError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl EntityError {
    // Stable code the UI matches on. Embeddings and Topic failures delegate to the
    // inner code. Generated into the UI's `ERROR_CODE`.
    crate::error_codes! {
        pub,
        from {
            Embeddings: crate::embeddings::EmbeddingsError,
            Topics: crate::persistence::topics::TopicsError,
        }
        EntityError::Io(_) => "entity:io",
    }

    /// User-safe message. Full detail stays in `Display`.
    pub(crate) fn user_message(&self) -> &'static str {
        match self {
            EntityError::Embeddings(e) => e.user_message(),
            EntityError::Topics(e) => e.user_message(),
            EntityError::Io(_) => "Couldn't read this item.",
        }
    }
}

pub(crate) type Result<T> = std::result::Result<T, EntityError>;

// ── Public API ────────────────────────────────────────────────────────────────

/// Fetch embedded entities from `source`, preserving similarity rank, then filter.
/// Reading state and color are projected directly from LanceDB.
pub async fn list_embedded_entities(
    db: &EmbeddingsDb,
    source: EmbeddedEntitySource,
    entity_filter: EntityFilter,
) -> Result<Vec<EmbeddedEntry>> {
    match source {
        EmbeddedEntitySource::RelatedTo {
            id,
            limit,
            min_similarity,
            max_similarity,
        } => {
            let entries = db
                .search_related(
                    &id,
                    limit,
                    min_similarity,
                    max_similarity,
                    Some(RELATED_KINDS),
                )
                .await?;
            filter::filter_entities(entries, &entity_filter)
                .await
                .map_err(EntityError::Io)
        }
        EmbeddedEntitySource::RelatedToVector {
            vector,
            limit,
            min_similarity,
            max_similarity,
        } => {
            let entries = db
                .search_by_vector(vector, limit, min_similarity, max_similarity, None)
                .await?;
            filter::filter_entities(entries, &entity_filter)
                .await
                .map_err(EntityError::Io)
        }
    }
}

/// Search indexed Topics by draft similarity, using the default cutoff.
pub async fn search_similar_topics(
    library_dir: &Path,
    db: &EmbeddingsDb,
    vector: Vec<f32>,
) -> Result<Vec<Topic>> {
    let entries = db
        .search_by_vector(vector, Some(5), None, None, Some(Kind::Topic))
        .await?;
    let mut topics = Vec::with_capacity(entries.len());
    for entry in entries {
        if let Ok(topic) =
            crate::persistence::topics::read_topic(library_dir, &entry.entry.id).await
        {
            topics.push(topic);
        }
    }
    Ok(topics)
}

/// Lists every entity in the library — entry rows and annotation rows — read entirely from
/// LanceDB, filtered by `entity_filter` and sorted newest first. Returns the flat
/// `ListEntity` the entities list renders (annotations carry `reference`/`color`).
pub async fn list_all_entities(
    db: &EmbeddingsDb,
    entity_filter: EntityFilter,
) -> Result<Vec<ListEntity>> {
    let mut entities = db.filter_entities(entity_filter).await?;

    filter::sort_entities(&mut entities);
    Ok(entities)
}

/// List saved articles and annotations without opening the index.
pub async fn list_entities_from_files(
    library_dir: &Path,
    entity_filter: EntityFilter,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Vec<ListEntity> {
    let mut entities = Vec::new();
    crate::persistence::walk::for_each_entry(
        library_dir,
        |(entry, annotations)| {
            let include_entry = match entity_filter {
                EntityFilter::All => true,
                EntityFilter::Unread => entry.is_unread,
                EntityFilter::Bookmarked => entry.color.is_some(),
                EntityFilter::Saved => entry.is_saved(),
            };
            let include_annotations = match entity_filter {
                EntityFilter::All => true,
                EntityFilter::Saved => crate::saved::ANNOTATION_IS_SAVED,
                EntityFilter::Unread | EntityFilter::Bookmarked => false,
            };
            if include_annotations {
                entities.extend(annotations.into_iter().map(|annotation| ListEntity {
                    is_saved: crate::saved::ANNOTATION_IS_SAVED,
                    tag_ids: annotation.tag_ids.clone(),
                    id: annotation.id,
                    title: annotation.title,
                    created_at: annotation.created_at,
                    url: entry.url.clone(),
                    is_unread: false,
                    is_favorite: false,
                    reference: Some(entry.id.clone()),
                    color: Some(annotation.color),
                    published_at: None,
                    updated_at: None,
                }));
            }
            if include_entry {
                entities.push(ListEntity::from(entry));
            }
        },
        writer,
    )
    .await;
    // The walk has no fixed order, so order equal dates by id first.
    entities.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    filter::sort_entities(&mut entities);
    entities
}

/// Enriches raw LanceDB results from their authoritative files while preserving rank.
/// Feed dates come from the index. Feed rows whose source `.atom` file cannot be read are
/// omitted. Rows with no URL are
/// resolved as topics and fall back to entries when they cannot be resolved.
pub async fn enrich_embedded(
    library_dir: &Path,
    entries: Vec<EmbeddedEntry>,
    ids: &crate::persistence::feeds::FeedStateIds,
    bookmarked: &HashSet<String>,
) -> Vec<EmbeddedEntity> {
    let mut result = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.kind == Kind::Feed {
            if let Ok(mut feed) =
                crate::persistence::feeds::read_feed(library_dir, &entry.entry.id, ids, bookmarked)
                    .await
            {
                feed.created_at = entry.entry.created_at;
                feed.updated_at = entry.entry.updated_at;
                result.push(EmbeddedEntity::Feed(EmbeddedFeed {
                    feed,
                    kind: entry.kind,
                    similarity: entry.similarity,
                }));
            }
            continue;
        }
        if entry.entry.url.is_empty() {
            if let Ok(topic) =
                crate::persistence::topics::read_topic(library_dir, &entry.entry.id).await
            {
                result.push(EmbeddedEntity::Topic(EmbeddedTopic {
                    topic,
                    kind: Kind::Topic,
                    similarity: entry.similarity,
                }));
                continue;
            }
        }
        result.push(EmbeddedEntity::Entry(entry));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use crate::types::Entry;

    #[tokio::test]
    async fn entries_listed_from_files_are_dated_and_ordered_by_publication() {
        let dir = tempfile::tempdir().unwrap();
        // Saved in the opposite order to publication.
        for (url, created, published) in [
            ("https://example.com/older", "2026-12-02", "2026-01-01"),
            ("https://example.com/newer", "2026-12-01", "2026-11-01"),
        ] {
            let id = crate::util::url_hash12(url);
            let path = crate::library::entry_path(dir.path(), &id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                path,
                format!("---\nsource: {url}\ntitle: Saved\ncreated: {created}T00:00:00Z\npublished: {published}T00:00:00Z\n---\nBody\n"),
            )
            .unwrap();
        }

        let listed = list_entities_from_files(dir.path(), EntityFilter::All, None).await;

        let urls: Vec<_> = listed.iter().map(|entity| entity.url.as_str()).collect();
        assert_eq!(
            urls,
            ["https://example.com/newer", "https://example.com/older"]
        );
    }

    #[tokio::test]
    #[ignore = "creates two million saved articles and a feed membership fixture"]
    async fn file_backed_browsing_at_design_scale() {
        use std::io::Write;

        const ENTRY_COUNT: usize = 2_000_000;
        const FEED_COUNT: usize = 10_000;
        let existing = std::env::var_os("XAGA_FILE_BROWSING_FIXTURE").map(std::path::PathBuf::from);
        let scratch = existing.is_none().then(|| tempfile::tempdir().unwrap());
        let path = existing
            .as_deref()
            .unwrap_or_else(|| scratch.as_ref().unwrap().path());
        let feed_url = "https://example.com/feed";
        if scratch.is_some() {
            let example = crate::library::entry_path(path, "fixture");
            std::fs::create_dir_all(example.parent().unwrap()).unwrap();

            let mut registry = crate::tags::Tags::default();
            registry.discover(&["Benchmark".into()]).unwrap();
            let lock = crate::library::acquire_lock(&LibraryLocation::local(path)).unwrap();
            registry.write_upgrade(path, &lock).await.unwrap();

            let fixture_start = std::time::Instant::now();
            for index in 0..ENTRY_COUNT {
                let url = format!("https://example.com/{index}");
                let id = crate::util::url_hash12(&url);
                std::fs::write(
                crate::library::entry_path(path, &id),
                format!("---\nid: \"{id}\"\nsource: {url}\ntitle: Article {index}\ncreated_at: 2026-01-01T12:00:00Z\ntags: [Benchmark]\n---\nSaved article\n"),
            ).unwrap();
            }
            eprintln!(
                "Created {ENTRY_COUNT} article files in {:?}",
                fixture_start.elapsed()
            );

            let feed_id = crate::persistence::feeds::url_to_feed_id(feed_url).unwrap();
            let feed_path = crate::library::feed_path(path, &feed_id);
            std::fs::create_dir_all(feed_path.parent().unwrap()).unwrap();
            let mut feed = std::io::BufWriter::new(std::fs::File::create(feed_path).unwrap());
            writeln!(feed, r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>Fixture</title><id>{feed_id}</id><updated>2026-01-01T12:00:00Z</updated><link rel="self" href="{feed_url}"/>"#).unwrap();
            for index in 0..FEED_COUNT {
                writeln!(feed, r#"<entry><id>fixture-{index}</id><title>Article {index}</title><updated>2026-01-01T12:00:00Z</updated><link rel="alternate" href="https://example.com/{index}"/></entry>"#).unwrap();
            }
            writeln!(feed, "</feed>").unwrap();
            feed.flush().unwrap();
        }

        let start = std::time::Instant::now();
        let all = list_entities_from_files(path, EntityFilter::All, None).await;
        assert_eq!(all.len(), ENTRY_COUNT);
        eprintln!("Listed {ENTRY_COUNT} articles in {:?}", start.elapsed());
        let start = std::time::Instant::now();
        let payload = serde_json::to_vec(&all).unwrap();
        eprintln!(
            "Serialized {} bytes in {:?}",
            payload.len(),
            start.elapsed()
        );
        drop(payload);
        drop(all);

        let start = std::time::Instant::now();
        let ids = crate::persistence::feeds::list_entry_ids_with_writer(path, Some(feed_url), None)
            .await
            .unwrap();
        let entries = crate::persistence::entries::list_entries_from_files(path, ids, None).await;
        assert_eq!(entries.len(), FEED_COUNT);
        assert!(
            entries
                .iter()
                .all(|entry| entry.tag_ids.as_deref().is_some_and(|ids| !ids.is_empty()))
        );
        eprintln!(
            "Resolved {FEED_COUNT} feed articles in {:?}",
            start.elapsed()
        );
        assert!(!crate::library::index_path(&LibraryLocation::local(path)).exists());
    }

    fn embedded_entry(id: &str, kind: Kind, similarity: f32) -> EmbeddedEntry {
        EmbeddedEntry {
            entry: Entry {
                resource_reference: Default::default(),
                imported_at: Default::default(),
                tag_ids: Default::default(),
                is_trashed: false,
                has_comment: Default::default(),
                has_annotations: Default::default(),
                tags: crate::domain::TagValues::Unknown,
                id: id.to_string(),
                url: format!("https://index.example/{id}"),
                title: format!("Indexed {id}"),
                created_at: "2025-01-01T00:00:00+00:00".to_string(),
                published_at: None,
                updated_at: None,
                summary: None,
                is_unread: false,
                is_favorite: false,
                color: None,
            },
            kind,
            similarity,
            reference: String::new(),
        }
    }

    #[tokio::test]
    async fn a_commented_article_is_saved_when_listed_from_files() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        for (id, comment) in [
            ("commented", "comment: Mine\n"),
            ("empty", "comment: ''\n"),
            ("plain", ""),
        ] {
            let path = crate::library::entry_path(library, id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let raw = format!(
                "---\nsource: https://example.org/{id}\ntitle: {id}\ncreated: 2026-01-01T00:00:00Z\n{comment}---\n"
            );
            std::fs::write(path, raw).unwrap();
        }
        let saved = list_entities_from_files(library, EntityFilter::Saved, None).await;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].id, "commented");
        assert!(saved[0].is_saved);
    }

    #[tokio::test]
    async fn enriches_feeds_from_atom_and_omits_missing_feeds_without_reordering() {
        let directory = tempfile::tempdir().unwrap();
        let library_dir = directory.path();
        tokio::fs::create_dir_all(crate::library::feeds_dir(library_dir))
            .await
            .unwrap();

        let feed_xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Authoritative feed</title>
  <id>stored-feed-id</id>
  <updated>2026-10-23T12:00:00Z</updated>
  <link href="https://example.com/feed.xml" rel="self" />
  <category term="pinned" scheme="https://xaga.app/ns/tag" />
  <entry>
    <title>One</title>
    <id>one</id>
    <updated>2026-10-23T11:00:00Z</updated>
    <link href="https://example.com/one" rel="alternate" />
  </entry>
  <entry>
    <title>Two</title>
    <id>two</id>
    <updated>2026-10-23T10:00:00Z</updated>
    <link href="https://example.com/two" rel="alternate" />
  </entry>
</feed>"#;
        tokio::fs::write(crate::library::feed_path(library_dir, "feed"), feed_xml)
            .await
            .unwrap();

        crate::favorites::Favorites::set(
            library_dir,
            crate::favorites::FavoriteTarget::Feed { id: "feed".into() },
            true,
            None,
            crate::library_writer::WriteToken::for_test(),
        )
        .await
        .unwrap();
        let ids = crate::persistence::feeds::FeedStateIds {
            unread: HashSet::from([crate::util::url_hash12("https://example.com/one")]),
            saved: HashSet::from([crate::util::url_hash12("https://example.com/two")]),
            unknown: false,
        };
        let bookmarked = HashSet::from([crate::util::url_hash12("https://example.com/two")]);
        let mut feed_result = embedded_entry("feed", Kind::Feed, 0.8);
        let indexed_created_at = "2026-01-02T00:00:00Z".to_owned();
        let indexed_updated_at = Some("2026-10-24T00:00:00Z".to_owned());
        feed_result.entry.created_at = indexed_created_at.clone();
        feed_result.entry.updated_at = indexed_updated_at.clone();
        let entries = vec![
            embedded_entry("first", Kind::Entry, 0.9),
            feed_result,
            embedded_entry("missing", Kind::Feed, 0.7),
            embedded_entry("last", Kind::Entry, 0.6),
        ];

        let enriched = enrich_embedded(library_dir, entries, &ids, &bookmarked).await;

        assert_eq!(enriched.len(), 3);
        assert!(matches!(
            &enriched[0],
            EmbeddedEntity::Entry(entry) if entry.entry.id == "first" && entry.similarity == 0.9
        ));
        match &enriched[1] {
            EmbeddedEntity::Feed(feed) => {
                assert_eq!(feed.feed.id, "feed");
                assert_eq!(feed.feed.title, "Authoritative feed");
                assert_eq!(feed.feed.created_at, indexed_created_at);
                assert_eq!(feed.feed.updated_at, indexed_updated_at);
                assert_eq!(feed.feed.url, "https://example.com/feed.xml");
                assert_eq!(feed.feed.entry_count, 2);
                assert_eq!(feed.feed.unread_count, 1);
                assert_eq!(feed.feed.saved_count, 1);
                assert!(feed.feed.is_favorite);
                assert_eq!(feed.similarity, 0.8);
            }
            _ => panic!("second result should be the authoritative feed"),
        }
        assert!(matches!(
            &enriched[2],
            EmbeddedEntity::Entry(entry) if entry.entry.id == "last" && entry.similarity == 0.6
        ));
    }
}
