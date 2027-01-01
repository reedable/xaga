use std::{
    collections::{BTreeMap, BTreeSet},
    io::ErrorKind,
    path::{Path, PathBuf},
};

use futures::StreamExt;

use super::{
    Error, FileLock, UpgradeReport, checkpoint, patch_migration_fields, read_capped, write_atomic,
};
use crate::{library, md, persistence::documents, tags::Tags, types::Reference};

#[derive(Default)]
struct Assignments {
    entry: BTreeSet<String>,
    annotations: BTreeMap<String, BTreeSet<String>>,
}

async fn markdown_paths(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    match tokio::fs::symlink_metadata(dir).await {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Err(format!("{} is not a directory", dir.display()).into()),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    }
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut paths = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "md") {
            paths.push(path);
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

async fn read_source(path: &Path) -> Result<String, Error> {
    if !tokio::fs::symlink_metadata(path).await?.is_file() {
        return Err(format!("{} is not a regular file", path.display()).into());
    }
    read_capped(path).map_err(|error| format!("{}: {error}", path.display()).into())
}

pub(super) async fn migrate(
    dir: &Path,
    lock: &FileLock,
    report: &mut UpgradeReport,
) -> Result<(), Error> {
    let mut topics_by_entry = BTreeMap::<String, Assignments>::new();
    let mut topics_by_annotation = BTreeMap::<String, BTreeSet<String>>::new();
    for path in markdown_paths(&library::topics_dir(dir)).await? {
        let raw = read_source(&path).await?;
        let (topic, _) = md::parse_indexed(&raw, &path)?;
        let title = if topic.title.trim().is_empty() {
            format!("Topic {}", crate::util::entity_id(&path))
        } else {
            topic.title
        };
        for member in topic.entities {
            match member {
                Reference::Entry { id } => {
                    topics_by_entry
                        .entry(id)
                        .or_default()
                        .entry
                        .insert(title.clone());
                }
                Reference::Annotation {
                    id,
                    article_id: Some(parent),
                } if !parent.is_empty() => {
                    topics_by_entry
                        .entry(parent)
                        .or_default()
                        .annotations
                        .entry(id)
                        .or_default()
                        .insert(title.clone());
                }
                Reference::Annotation { id, .. } => {
                    topics_by_annotation
                        .entry(id)
                        .or_default()
                        .insert(title.clone());
                }
                Reference::Note { .. } => {}
            }
        }
    }
    if topics_by_entry.is_empty() && topics_by_annotation.is_empty() {
        return Ok(());
    }

    library::check_trash_entry_roots(dir)?;
    let pending_deletions: BTreeSet<_> = library::trash::pending_deletions(dir)?
        .into_iter()
        .collect();
    let mut plan = Vec::new();
    let mut used_names = BTreeSet::new();
    let paths = library::scan_entry_paths(dir).chain(futures::stream::iter(
        markdown_paths(&library::trash_dir(dir))
            .await?
            .into_iter()
            .map(Ok),
    ));
    futures::pin_mut!(paths);
    while let Some(path) = paths.next().await {
        let path = path?;
        let id = crate::util::entity_id(&path);
        if pending_deletions.contains(&id) {
            continue;
        }
        let direct = topics_by_entry.get(&id);
        if direct.is_none() && topics_by_annotation.is_empty() {
            continue;
        }
        let raw = read_source(&path).await?;
        let (entry, _) = md::parse_indexed(&raw, &path)?;
        let mut assignments = Assignments::default();
        if let Some(direct) = direct {
            assignments.entry.clone_from(&direct.entry);
        }
        for annotation in entry.annotations {
            let explicit = direct.and_then(|entry| entry.annotations.get(&annotation.id));
            let legacy = topics_by_annotation.get(&annotation.id);
            if explicit.is_some() || legacy.is_some() {
                assignments.annotations.insert(
                    annotation.id,
                    explicit
                        .into_iter()
                        .chain(legacy)
                        .flatten()
                        .cloned()
                        .collect(),
                );
            }
        }
        if assignments.entry.is_empty() && assignments.annotations.is_empty() {
            continue;
        }
        used_names.extend(
            assignments
                .entry
                .iter()
                .chain(assignments.annotations.values().flatten())
                .cloned(),
        );
        plan.push((path, assignments));
    }

    let mut registry = Tags::read(dir).await?;
    let names: Vec<_> = used_names.into_iter().collect();
    let mut registry_changed = registry.discover(&names)?;
    let resolver = registry.resolver();
    let mut canonical_tags = BTreeMap::new();
    for name in names {
        let mut id = resolver.resolve(std::slice::from_ref(&name))?.pop();
        // A deletion already in progress reserves its label. Give the migration
        // a separate surviving label so recovery can complete the original deletion.
        if id.is_none() {
            let mut fallback = format!("{} (from Topic)", name.trim());
            loop {
                registry_changed |= registry.discover(std::slice::from_ref(&fallback))?;
                id = registry
                    .resolver()
                    .resolve(std::slice::from_ref(&fallback))?
                    .pop();
                if id.is_some() {
                    break;
                }
                fallback.push_str(" (from Topic)");
            }
        }
        let id = id.ok_or("migrated tag has no identity")?;
        canonical_tags.insert(name, registry.assignment(&id)?);
    }
    if registry_changed {
        registry.write_upgrade(dir, lock).await?;
    }
    checkpoint(dir, "topic_tags_registry")?;
    let resolver = registry.resolver();

    for (path, assignments) in plan {
        let raw = read_source(&path).await?;
        let (entry, _) = md::parse_indexed(&raw, &path)?;
        let mut rendered = raw.clone();
        let mut tags = entry.tags.clone();
        add_tags(&resolver, &canonical_tags, &mut tags, &assignments.entry);
        if tags != entry.tags {
            rendered = render_entry_tags(&rendered, &tags)?;
        }
        for (index, annotation) in entry.annotations.into_iter().enumerate() {
            if let Some(names) = assignments.annotations.get(&annotation.id) {
                let mut tags = annotation.tags.clone();
                add_tags(&resolver, &canonical_tags, &mut tags, names);
                if tags != annotation.tags {
                    rendered = documents::render_annotation_field(
                        &rendered,
                        index,
                        "tags",
                        Some(serde_json::json!(tags)),
                    )?;
                }
            }
        }
        if rendered != raw {
            write_atomic(&path, &rendered, lock)?;
            report.converted += 1;
        }
    }
    Ok(())
}

fn add_tags(
    resolver: &crate::tags::TagResolver,
    canonical_tags: &BTreeMap<String, (String, String)>,
    labels: &mut Vec<String>,
    names: &BTreeSet<String>,
) {
    for name in names {
        let (id, display_name) = &canonical_tags[name];
        if !resolver.matches_all(labels, std::slice::from_ref(id)) {
            labels.push(display_name.clone());
        }
    }
}

fn render_entry_tags(raw: &str, tags: &[String]) -> Result<String, Error> {
    let trimmed = raw.trim_start();
    let prefix = &raw[..raw.len() - trimmed.len()];
    let rest = trimmed
        .strip_prefix("---\n")
        .ok_or(md::MdError::Delimiter)?;
    let end = rest.find("\n---\n").ok_or(md::MdError::Delimiter)?;
    let fields = BTreeMap::from([("tags".into(), noyalib::to_value(tags)?)]);
    let rendered = patch_migration_fields(&rest[..end], &fields, &["tags"])?;
    Ok(format!(
        "{prefix}---\n{}{}",
        rendered.trim_end_matches('\n'),
        &rest[end..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[test]
    fn entry_tags_follow_a_trailing_sequence_written_at_its_key_column() {
        let raw = "---\nid: \"entry\"\ntitle: T\nannotations:\n- id: a\n  text:\n  - t\n  occurrence:\n  - 0\n  color: yellow\n  created_at: c\n  tags: [\"C\"]\n---\n\nbody\n";
        let rendered = render_entry_tags(raw, &["Work".into()]).unwrap();
        let (entry, body) = md::parse_document(&rendered).unwrap();
        assert_eq!(entry.tags, ["Work"]);
        assert_eq!(entry.annotations.len(), 1);
        assert_eq!(entry.annotations[0].id, "a");
        assert_eq!(entry.annotations[0].tags, ["C"]);
        assert_eq!(body, "body");
        assert!(rendered.ends_with("\n---\n\nbody\n"));
    }

    #[tokio::test]
    async fn topic_tags_resume_and_reuse_existing_tag_identity() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let lock = library::acquire_lock(&LibraryLocation::local(dir)).unwrap();
        std::fs::create_dir_all(dir.join("metadata")).unwrap();
        let old = library::LibraryVersion::new(0, 25);
        let new = library::LibraryVersion::new(0, 26);
        library::LibraryManifest::begin_upgrade(dir, old, &lock)
            .unwrap()
            .unwrap()
            .complete()
            .unwrap();

        let mut registry = Tags::default();
        registry
            .discover(&["Security".into(), "Work".into()])
            .unwrap();
        registry.write_upgrade(dir, &lock).await.unwrap();
        let security = registry.resolver().resolve(&["security".into()]).unwrap();

        let topic = library::topic_path(dir, "topic");
        std::fs::create_dir_all(topic.parent().unwrap()).unwrap();
        let legacy_topic = "---\nid: topic\ntitle: SECURITY\nitems:\n  - {type: entry, id: ad}\n  - {type: annotation, id: passage}\n  - {type: entry, id: missing}\n---\n";
        std::fs::write(&topic, legacy_topic).unwrap();
        std::fs::write(
            library::topic_path(dir, "iot"),
            "---\nid: iot\ntitle: IoT\nitems: [{type: entry, id: ad}]\n---\n",
        )
        .unwrap();

        let ad = library::entry_path(dir, "ad");
        std::fs::create_dir_all(ad.parent().unwrap()).unwrap();
        std::fs::write(
            &ad,
            "---\nid: ad\nsource: https://example.org/ad\ntags: [Work]\n---\nExact ad bytes\n",
        )
        .unwrap();
        let article = library::entry_path(dir, "article");
        std::fs::write(&article, "---\nid: article\nsource: https://example.org/article\nannotations:\n  - id: passage\n    text: [Example]\n    occurrence: [0]\n    color: blue\n    created_at: '2026-01-01'\n    custom: untouched # comment\n---\nExact article bytes\n").unwrap();

        super::super::faults()
            .lock()
            .unwrap()
            .insert((dir.to_owned(), "manifest_complete".into()));
        let report = super::super::upgrade_library(
            &LibraryLocation::local(dir),
            &lock,
            new,
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert_eq!(report.converted, 2, "{report:?}");
        assert_eq!(report.errors.len(), 1, "{report:?}");
        let ad_upgraded = std::fs::read_to_string(&ad).unwrap();
        let article_upgraded = std::fs::read_to_string(&article).unwrap();
        let manifest = library::LibraryManifest::read(dir).unwrap().unwrap();
        assert_eq!(manifest.format_version(), Some(old));

        let report = super::super::upgrade_library(
            &LibraryLocation::local(dir),
            &lock,
            new,
            &async |html| Ok(html),
            |_| {},
        )
        .await;
        assert!(report.errors.is_empty(), "{report:?}");
        assert_eq!(report.converted, 0);
        assert_eq!(std::fs::read_to_string(&ad).unwrap(), ad_upgraded);
        assert_eq!(std::fs::read_to_string(&article).unwrap(), article_upgraded);
        assert_eq!(std::fs::read_to_string(&topic).unwrap(), legacy_topic);
        assert!(article_upgraded.contains("custom: untouched # comment"));
        assert!(article_upgraded.ends_with("---\nExact article bytes\n"));
        assert!(ad_upgraded.ends_with("---\nExact ad bytes\n"));
        let (ad, _) = md::parse_document(&ad_upgraded).unwrap();
        assert_eq!(ad.tags, ["Work", "IoT", "Security"]);
        let (article, _) = md::parse_document(&article_upgraded).unwrap();
        assert!(article.tags.is_empty());
        assert_eq!(article.annotations[0].tags, ["Security"]);
        assert_eq!(
            Tags::read(dir)
                .await
                .unwrap()
                .resolver()
                .resolve(&["security".into()])
                .unwrap(),
            security
        );
        assert_eq!(
            library::LibraryManifest::read(dir)
                .unwrap()
                .unwrap()
                .format_version(),
            Some(new)
        );

        use crate::embeddings::{EmbeddingsDb, db::EmbeddingEntry};
        use crate::types::{EntityFilter, EntitySort};

        let db = EmbeddingsDb::open_writer(&LibraryLocation::local(dir), &lock)
            .await
            .unwrap();
        let mut topic_vector = vec![0.0; 384];
        topic_vector[0] = 1.0;
        let mut ad_vector = vec![0.0; 384];
        ad_vector[1] = 1.0;
        let topic = crate::persistence::topics::read_topic(dir, "topic")
            .await
            .unwrap();
        let ad = crate::persistence::articles::read_article(dir, "ad")
            .await
            .unwrap();
        let article = crate::persistence::articles::read_article(dir, "article")
            .await
            .unwrap();
        let registry = Tags::read(dir).await.unwrap();
        let ad_tags = registry
            .resolver()
            .resolve(ad.meta.tags.as_deref().unwrap())
            .unwrap();
        db.create_batch(vec![EmbeddingEntry::from_topic(
            &topic,
            Some(topic_vector.clone()),
        )])
        .await
        .unwrap();
        db.load_library_topics(dir).await.unwrap();
        db.create_batch(vec![
            EmbeddingEntry::from_article(&ad, Some(ad_vector), ad_tags),
            EmbeddingEntry::from_article(&article, Some(topic_vector), vec![]),
        ])
        .await
        .unwrap();
        let matches = crate::query::topics::list_topic_entities(
            dir,
            &db,
            "topic",
            EntityFilter::All,
            EntitySort::Similarity,
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            matches
                .into_iter()
                .map(|entry| entry.id)
                .collect::<Vec<_>>(),
            ["article"]
        );
        let tagged = db
            .list_tag_entities(&security, EntityFilter::Saved)
            .await
            .unwrap();
        assert_eq!(
            tagged.into_iter().map(|entry| entry.id).collect::<Vec<_>>(),
            ["ad"]
        );
    }
}
