//! Every feature that takes a Tag selection resolves it by the same rule.
use super::*;
use crate::embeddings::EmbeddingEntry;
use crate::library::LibraryLocation;
use crate::query::library_filter::{LibraryFilter, list_matching_entry_ids, match_library};
use crate::smart_folders::{self, SmartFolderError};
use crate::tags::{Progress, Tag, Transition};
use crate::types::Kind;
use std::path::Path;

const LOSER: &str = "00000000-0000-4000-8000-000000000001";
const SURVIVOR: &str = "00000000-0000-4000-8000-000000000002";
const DELETING: &str = "00000000-0000-4000-8000-000000000003";
const OTHER: &str = "00000000-0000-4000-8000-000000000004";
const UNKNOWN: &str = "00000000-0000-4000-8000-000000000005";

fn row(id: &str, tags: &[&str]) -> EmbeddingEntry {
    EmbeddingEntry {
        id: id.into(),
        kind: Kind::Entry,
        source: format!("https://example.org/{id}"),
        title: id.into(),
        created_at: "2026-01-01".into(),
        published_at: String::new(),
        updated_at: String::new(),
        reference: String::new(),
        color: String::new(),
        summary: String::new(),
        tags: tags.iter().map(ToString::to_string).collect(),
        feed_details: None,
        imported_at: String::new(),
        has_comment: false,
        is_unread: true,
        is_favorite: false,
        is_trashed: false,
        topics: vec![],
        entities: vec![],
        feeds: vec![],
        checksum: String::new(),
        vector: None,
    }
}

/// A library with an unfinished merge and an unfinished deletion.
async fn library(dir: &Path) -> (Tags, EmbeddingsDb) {
    let tag = |id: &str, name: &str| Tag {
        id: id.into(),
        name: name.into(),
    };
    let registry = Tags {
        tags: vec![
            tag(LOSER, "Old name"),
            tag(SURVIVOR, "Current name"),
            tag(DELETING, "Deleting"),
            tag(OTHER, "Other"),
        ],
        transitions: vec![
            Transition::Merge {
                revision: 0,
                source_id: LOSER.into(),
                destination_id: SURVIVOR.into(),
                survivor_id: SURVIVOR.into(),
                destination_name: "Current name".into(),
                files: Progress::default(),
                index: Progress::default(),
            },
            Transition::Delete {
                revision: 0,
                id: DELETING.into(),
                files: Progress::default(),
                index: Progress::default(),
            },
        ],
    };
    let path = crate::library::tags_path(dir);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, registry.serialize().unwrap()).unwrap();
    let db = EmbeddingsDb::open(&LibraryLocation::local(dir))
        .await
        .unwrap();
    db.create_batch(vec![
        row("deleting", &[DELETING]),
        row("loser", &[LOSER]),
        row("loser-other", &[LOSER, OTHER]),
        row("other", &[OTHER]),
        row("plain", &[]),
        row("survivor", &[SURVIVOR]),
    ])
    .await
    .unwrap();
    (registry, db)
}

fn sorted(ids: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut ids: Vec<_> = ids.into_iter().collect();
    ids.sort();
    ids
}

/// What a Smart Folder with these Tags lists, or the Tag IDs it reports missing.
async fn folder(
    dir: &Path,
    db: &EmbeddingsDb,
    tag_ids: &[&str],
    tag_match: &str,
) -> Result<(Vec<String>, serde_json::Value), Vec<String>> {
    let folder = serde_json::from_value(serde_json::json!({
        "id": "folder",
        "name": "Folder",
        "criteria": { "tagIds": tag_ids, "tagMatch": tag_match },
    }))
    .unwrap();
    match smart_folders::evaluate(dir, folder, true, None, db).await {
        Ok(found) => Ok((
            sorted(found.entities().iter().map(|item| item.id.clone())),
            serde_json::to_value(&found).unwrap()["tagNames"].clone(),
        )),
        Err(SmartFolderError::MissingCriteria { topic_ids, tag_ids }) => {
            assert!(topic_ids.is_empty());
            Err(tag_ids)
        }
        Err(error) => panic!("{error}"),
    }
}

#[tokio::test]
async fn every_caller_resolves_a_selection_by_the_same_rule() {
    let directory = tempfile::tempdir().unwrap();
    let dir = directory.path();
    let (registry, db) = library(dir).await;
    let path = crate::library::tags_path(dir);
    let before = std::fs::read(&path).unwrap();
    let merged = ["loser", "loser-other", "survivor"].as_slice();
    let everything = [
        "deleting",
        "loser",
        "loser-other",
        "other",
        "plain",
        "survivor",
    ]
    .as_slice();
    let either = ["loser", "loser-other", "other", "survivor"].as_slice();

    // Each selection, the items with every Tag, and the items with at least one.
    // `None` marks a selection that has an unusable Tag.
    for (selection, all, any) in [
        (vec![], Some(everything), Some(everything)),
        (vec![SURVIVOR], Some(merged), Some(merged)),
        (vec![LOSER], Some(merged), Some(merged)),
        (vec![LOSER, SURVIVOR], Some(merged), Some(merged)),
        (vec![SURVIVOR, LOSER], Some(merged), Some(merged)),
        (
            vec![LOSER, OTHER],
            Some(["loser-other"].as_slice()),
            Some(either),
        ),
        (vec![DELETING], None, None),
        (vec![UNKNOWN], None, None),
        (vec![SURVIVOR, DELETING], None, None),
        (vec![UNKNOWN, LOSER], None, None),
    ] {
        let ids: Vec<String> = selection.iter().map(ToString::to_string).collect();
        let expected = all.unwrap_or_default();

        let browsed = list_tag_entities(&registry, &db, &ids, EntityFilter::All)
            .await
            .unwrap();
        assert_eq!(
            sorted(browsed.into_iter().map(|item| item.id)),
            expected,
            "browsing {selection:?}"
        );
        assert_eq!(
            count_tag_unread(&registry, &db, &ids).await.unwrap(),
            expected.len(),
            "unread {selection:?}"
        );

        let filter = LibraryFilter {
            tag_ids: ids,
            text: String::new(),
        };
        let listed = list_matching_entry_ids(dir, &db, &filter).await.unwrap();
        assert_eq!(sorted(listed), expected, "filter {selection:?}");

        for (tag_match, expected) in [("all", all), ("any", any)] {
            let found = folder(dir, &db, &selection, tag_match).await;
            let Some(expected) = expected else {
                let unusable: Vec<_> = selection
                    .iter()
                    .copied()
                    .filter(|id| [DELETING, UNKNOWN].contains(id))
                    .collect();
                assert_eq!(found.unwrap_err(), unusable, "{tag_match} {selection:?}");
                continue;
            };
            let (items, names) = found.unwrap();
            assert_eq!(items, expected, "{tag_match} {selection:?}");
            for id in &selection {
                let name = if *id == OTHER {
                    "Other"
                } else {
                    "Current name"
                };
                assert_eq!(names[*id], name);
            }
        }
    }
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[tokio::test]
async fn counts_combine_merging_tags_under_the_survivor() {
    let directory = tempfile::tempdir().unwrap();
    let dir = directory.path();
    let (registry, db) = library(dir).await;
    let counts = count_tags(&registry, &db).await.unwrap();
    assert!(counts.iter().all(|count| count.id != LOSER));
    let survivor = counts.iter().find(|count| count.id == SURVIVOR).unwrap();
    assert_eq!((survivor.unread_count, survivor.saved_count), (3, 3));

    let matches = match_library(
        dir,
        &db,
        &LibraryFilter::default(),
        EntityFilter::All,
        vec![],
        "2026-01-01T00:00:00Z",
        None,
    )
    .await
    .unwrap();
    assert!(matches.tags.iter().all(|tag| tag.id != LOSER));
    let survivor = matches.tags.iter().find(|tag| tag.id == SURVIVOR).unwrap();
    assert_eq!(survivor.count, 3);
}
