//! Generates the UI's copies of what Rust sends it: event names, error codes, and
//! payload types, plus one serialized sample of each payload.
//!
//! `npm run types:generate` writes the files under `src/platform`. Payload schemas
//! stay in `native/`, which only the native adapter may import. A normal test run fails when they differ from what this module produces.

use std::path::Path;

use serde_json::json;
use ts_rs::{Config, TS};
use xaga_core::domain::{ArticleView, Feed, Reference};
use xaga_core::embeddings::RebuildEstimate;
use xaga_core::events::DomainEvent;
use xaga_core::tags::{AnnotationTagChange, EntryTagChange, Tag, TagMerge, TagSnapshot};

use crate::commands::index_rebuild::RebuildState;
use crate::error::AppError;
use crate::events::AppEvent;
use crate::library_index::{IndexStatus, MissingPart};

const HEADER: &str = "// Generated from Rust by `npm run types:generate`. Do not edit.\n";

fn names() -> String {
    let list = |name: &str, kind: &str, values: &[&str]| {
        let values: String = values.iter().map(|v| format!("  {v:?},\n")).collect();
        format!(
            "\nexport const {name} = [\n{values}] as const;\n\
             export type {kind} = (typeof {name})[number];\n"
        )
    };
    let codes: Vec<_> = AppError::all_codes().into_iter().collect();
    [
        HEADER.to_string(),
        list("DOMAIN_EVENT", "DomainEvent", DomainEvent::NAMES),
        list("APP_EVENT", "AppEvent", AppEvent::NAMES),
        list("ERROR_CODE", "ErrorCode", &codes),
    ]
    .concat()
}

fn types() -> String {
    // JSON numbers reach the UI as `number`, including 64-bit integers.
    let config = Config::new().with_large_int("number");
    let declarations = [
        ArticleView::decl(&config),
        Reference::decl(&config),
        Feed::decl(&config),
        MissingPart::decl(&config),
        IndexStatus::decl(&config),
        RebuildState::decl(&config),
        RebuildEstimate::decl(&config),
        Tag::decl(&config),
        TagMerge::decl(&config),
        TagSnapshot::decl(&config),
        EntryTagChange::decl(&config),
        AnnotationTagChange::decl(&config),
    ];
    let body: String = declarations
        .iter()
        .map(|declaration| format!("\nexport {declaration}\n"))
        .collect();
    format!("{HEADER}{body}")
}

/// What serde sends for each type, including omitted optional fields. The UI tests
/// parse these with the generated schemas, so a schema that rejects Rust's real
/// output fails there.
fn samples() -> String {
    let id = |digit: char| {
        format!(
            "{}-0000-4000-8000-000000000000",
            digit.to_string().repeat(8)
        )
    };
    let feed = |article_view, updated_at: Option<&str>| Feed {
        id: "feed".into(),
        article_view,
        url: "https://example.com/feed".into(),
        title: "Feed".into(),
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: updated_at.map(Into::into),
        summary: None,
        is_favorite: true,
        entry_count: 3,
        unread_count: 2,
        saved_count: 1,
        count_pending: article_view.is_none(),
        members: vec![
            Reference::Entry { id: "entry".into() },
            Reference::Annotation {
                id: "annotation".into(),
                article_id: None,
            },
            Reference::Annotation {
                id: "annotation".into(),
                article_id: Some("entry".into()),
            },
            Reference::Note { id: "note".into() },
        ],
        member_ids: Some(vec!["never sent".into()]),
        file: None,
    };
    let samples = json!({
        "feed": [
            feed(None, None),
            feed(Some(ArticleView::Reader), Some("2026-01-02T00:00:00Z")),
        ],
        "indexStatus": [
            IndexStatus::Off,
            IndexStatus::Preparing,
            IndexStatus::NotBuilt,
            IndexStatus::Ready { missing: MissingPart::Nothing },
            IndexStatus::Ready { missing: MissingPart::Rows },
            IndexStatus::Ready { missing: MissingPart::Vectors },
            IndexStatus::Failed,
        ],
        "rebuildState": [
            RebuildState::Idle,
            RebuildState::Preparing,
            RebuildState::Rows { done: 1, total: 2 },
            RebuildState::Vectors { done: 1, total: 2 },
            RebuildState::Failed,
        ],
        "rebuildEstimate": [RebuildEstimate {
            records: 2,
            row_seconds: 0.5,
            vector_seconds: 1.5,
        }],
        "tagSnapshot": [TagSnapshot {
            tags: vec![Tag { id: id('1'), name: "Tag".into() }],
            renaming: vec![id('1')],
            deleting: vec![id('2')],
            merging: vec![TagMerge {
                source_id: id('3'),
                destination_id: id('4'),
                survivor_id: id('4'),
                destination_name: "Merged".into(),
            }],
        }],
        "entryTagChange": [EntryTagChange {
            entry_id: "entry".into(),
            tag_id: id('1'),
            assigned: true,
        }],
        "annotationTagChange": [AnnotationTagChange {
            entry_id: "entry".into(),
            annotation_id: "annotation".into(),
            tag_id: id('1'),
            assigned: false,
        }],
    });
    serde_json::to_string_pretty(&samples).unwrap() + "\n"
}

#[test]
fn generated_typescript_is_current() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/platform");
    let update = std::env::var_os("XAGA_UPDATE_TYPES").is_some();
    for (file, expected) in [
        ("generated/names.ts", names()),
        ("native/generated/types.ts", types()),
        ("native/generated/samples.json", samples()),
    ] {
        let path = directory.join(file);
        if update {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, expected).unwrap();
        } else {
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(
                current == expected,
                "src/platform/{file} does not match Rust. Run `npm run types:generate`."
            );
        }
    }
}
