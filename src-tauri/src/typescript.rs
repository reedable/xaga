//! Generates the UI's copies of what Rust sends it: event names, error codes, and
//! payload types, plus one serialized sample of each payload.
//!
//! `npm run types:generate` writes the files under `src/platform`. Payload schemas
//! stay in `native/`, which only the native adapter may import. A normal test run fails when they differ from what this module produces.

use std::path::Path;

use serde_json::{Value, json};
use ts_rs::{Config, TS};
use xaga_core::atom::FeedHtml;
use xaga_core::domain::{
    Annotation, AnnotationPayload, Article, ArticlePayload, ArticleView, Entry, EntryPayload, Feed,
    Kind, Knowable, Reference, ResourceReference, TagValues, Topic, capabilities_typescript,
};
use xaga_core::embeddings::{
    AllEntitiesCounts, EmbeddingStartupState, EmbeddingStartupStatus, RebuildEstimate, TagCounts,
};
use xaga_core::events::{AnnotationReplacement, DomainEvent, FavoriteStatusChange};
use xaga_core::favorites::{
    FavoriteEdit, FavoriteNode, FavoriteNodeRef, FavoriteTarget, Favorites,
};
use xaga_core::library::reading_history::{
    VisitTime, VisitedEntry,
    navigation::{HistoryDestination, NavigationPosition, NavigationResult, SavedDestination},
};
use xaga_core::library::{
    LibraryReadOnlyCause, LibraryStatus, LibraryVersion, UpgradePhase, UpgradeProgress,
    UpgradeReport,
};
use xaga_core::query::folders::FolderCounts;
use xaga_core::query::imported::ImportedEntry;
use xaga_core::query::library_filter::{CollectionMatches, LibraryMatches};
use xaga_core::query::topics::SimilarTopic;
use xaga_core::smart_folders::{Evaluation, SmartFolder};
use xaga_core::tags::{AnnotationTagChange, EntryTagChange, Tag, TagMerge, TagSnapshot};
use xaga_core::types::{
    EmbeddedEntry, EmbeddedEntryPayload, EmbeddedFeed, EmbeddedTopic, ListEntity,
    ListEntityPayload, SiteSummary,
};

use crate::article_diagnostics::{ArticleDiagnostic, ArticleDiagnosticOutcome, DownloadDiagnostic};
use crate::article_processor::{ProcessedArticle, ProcessorCapture, ProcessorInput};
use crate::collection_filter::CollectionFilter;
use crate::commands::articles::LoadArticleResult;
use crate::commands::bookmarks::BookmarkResult;
use crate::commands::entries::EntryFailure;
use crate::commands::feeds::{AddFeedError, AddedFeed, FeedRefreshFailure, FeedRefreshOutcome};
use crate::commands::index_rebuild::RebuildState;
use crate::commands::library::UpgradeState;
use crate::commands::settings::{FetchSettings, HtmlReaderPrefs};
use crate::error::{AppError, SerializedError};
use crate::error_console::Snapshot;
use crate::events::{AppEvent, LoaderClosed, LoaderPageLoaded, Outcome};
use crate::library_index::{IndexStatus, MissingPart};
use crate::library_switch::{CopiedLibrary, CopiedLibraryContents};
use crate::native::bookmarks::BookmarkImportResult;
use crate::native::feeds::ImportResult;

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

fn capabilities() -> String {
    let config = Config::new().with_large_int("number");
    format!("{HEADER}{}", capabilities_typescript(&config))
}

fn types() -> String {
    // JSON numbers reach the UI as `number`, including 64-bit integers.
    let config = Config::new().with_large_int("number");
    let codes: Vec<_> = AppError::all_codes()
        .into_iter()
        .map(|code| format!("{code:?}"))
        .collect();
    macro_rules! declarations {
        ($($payload:ty),* $(,)?) => { vec![$(<$payload>::decl(&config)),*] };
    }
    let mut declarations = declarations![
        ArticleView,
        Reference,
        Kind,
        Feed,
        Topic,
        EntryPayload,
        Annotation,
        AnnotationPayload,
        ArticlePayload,
        ListEntityPayload,
        AnnotationReplacement,
        SiteSummary,
        EmbeddedTopic,
        EmbeddedFeed,
        EmbeddedEntryPayload,
        SimilarTopic,
        AllEntitiesCounts,
        TagCounts,
        FolderCounts,
        CollectionMatches,
        LibraryMatches,
        FavoriteTarget,
        FavoriteNode,
        Favorites,
        FavoriteStatusChange,
        FavoriteNodeRef,
        FavoriteEdit,
        SmartFolder,
        Evaluation,
        HistoryDestination,
        SavedDestination,
        NavigationPosition,
        NavigationResult,
        VisitedEntry,
        ImportedEntry,
        EmbeddingStartupState,
        EmbeddingStartupStatus,
        LibraryReadOnlyCause,
        LibraryStatus,
        CopiedLibraryContents,
        CopiedLibrary,
        UpgradePhase,
        UpgradeProgress,
        UpgradeReport,
        UpgradeState,
        MissingPart,
        IndexStatus,
        RebuildState,
        RebuildEstimate,
        Tag,
        TagMerge,
        TagSnapshot,
        EntryTagChange,
        AnnotationTagChange,
        SerializedError,
        ArticleDiagnosticOutcome,
        DownloadDiagnostic,
        ArticleDiagnostic,
        Snapshot,
        ProcessorCapture,
        FeedHtml,
        ProcessorInput,
        ProcessedArticle,
        LoadArticleResult,
        LoaderPageLoaded,
        LoaderClosed,
        CollectionFilter,
        BookmarkResult,
        EntryFailure,
        AddFeedError,
        AddedFeed,
        FeedRefreshFailure,
        FeedRefreshOutcome,
        FetchSettings,
        HtmlReaderPrefs,
        ImportResult,
        BookmarkImportResult,
    ];
    declarations.push(format!("type ErrorCode = {};", codes.join(" | ")));
    // `ts-to-zod` cannot read a generic type, so each outcome has its own name.
    for (name, outcome) in [
        (
            "FeedImportOutcome",
            Outcome::<ImportResult>::inline(&config),
        ),
        (
            "BookmarkImportOutcome",
            Outcome::<BookmarkImportResult>::inline(&config),
        ),
        (
            "ExportOutcome",
            // `ts-to-zod` turns a repeated `null` into an empty union.
            Outcome::<()>::inline(&config).replace("null | null", "null"),
        ),
    ] {
        declarations.push(format!("type {name} = {outcome};"));
    }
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
        member_ids: Knowable::Known(vec!["never sent".into()]),
        file: Default::default(),
    };
    let entry = || Entry::sample("entry");
    let known_entry = || {
        let mut entry = entry();
        entry.is_trashed = true;
        entry.resource_reference = ResourceReference::Stored("../pdfs/entry".into());
        entry.tags = TagValues::Known(vec!["Tag".into()]);
        entry.tag_ids = TagValues::Known(vec![id('1')]);
        entry.published_at = Some("2026-01-01T00:00:00Z".into());
        entry.updated_at = Some("2026-01-02T00:00:00Z".into());
        entry.summary = Some("Summary".into());
        entry.color = Some("red".into());
        entry
    };
    let no_resource = || {
        let mut entry = entry();
        entry.resource_reference = ResourceReference::None;
        entry
    };
    let annotation = |tag_ids, tags| Annotation {
        tag_ids,
        tags,
        id: "annotation".into(),
        title: "Text".into(),
        reference: "entry".into(),
        text: vec!["Text".into()],
        occurrence: vec![0],
        color: "yellow".into(),
        comment: None,
        created_at: "2026-01-01T00:00:00Z".into(),
    };
    let plain_annotation = || annotation(TagValues::Unknown, vec![]);
    let topic = |count_pending| Topic {
        id: "topic".into(),
        title: "Topic".into(),
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: None,
        summary: None,
        threshold: Some(0.5),
        is_favorite: false,
        entry_count: 3,
        unread_count: 2,
        saved_count: 1,
        count_pending,
        members: vec![Reference::Entry { id: "entry".into() }],
    };
    let list_annotation =
        || ListEntity::from_annotation(&plain_annotation(), "https://example.com/");
    let highlighted = || {
        let mut entry = entry();
        entry.color = Some("yellow".into());
        entry
    };
    let embedded = |entry, kind, reference: &str| EmbeddedEntry {
        entry,
        kind,
        similarity: 0.5,
        reference: reference.into(),
    };
    let matches = || {
        vec![CollectionMatches {
            id: "id".into(),
            count: 1,
        }]
    };
    let error = || AppError::Message("Message".into()).serialized();
    let report = || UpgradeReport {
        converted: 1,
        unchanged: 2,
        reconciled: 3,
        skipped: vec!["skipped.md".into()],
        errors: vec!["Error".into()],
    };
    let status = |read_only_cause: Option<LibraryReadOnlyCause>| LibraryStatus {
        path: "/library".into(),
        app_version: LibraryVersion::new(0, 34),
        stored_version: read_only_cause.as_ref().map(|_| LibraryVersion::new(0, 33)),
        pending_target: None,
        read_only_cause,
        metadata_error: None,
        open_blocked: false,
    };
    let smart_folder = |criteria: Value| -> SmartFolder {
        serde_json::from_value(json!({ "id": "folder", "name": "Folder", "criteria": criteria }))
            .unwrap()
    };
    let target = |kind: &str| -> FavoriteTarget {
        serde_json::from_value(json!({ "type": kind, "id": "id" })).unwrap()
    };
    let visits = [None, Some(ArticleView::Summary)].map(|article_view| VisitedEntry {
        entry: entry(),
        visited_at: VisitTime::UNIX_EPOCH,
        article_view,
    });
    let library = json!({
        "entry": [entry(), known_entry(), no_resource()],
        "article": [
            Article {
                comment: None,
                meta: entry(),
                content: "Text".into(),
                annotations: vec![],
                favicon: None,
            },
            Article {
                comment: Some("Comment".into()),
                meta: known_entry(),
                content: "Text".into(),
                annotations: vec![
                    plain_annotation(),
                    annotation(TagValues::Known(vec![id('1')]), vec!["Tag".into()]),
                ],
                favicon: Some("data:,".into()),
            },
        ],
        "topic": [topic(false), topic(true)],
        "listEntity": [ListEntity::from(entry()), ListEntity::from(known_entry()), list_annotation()],
        "annotationReplacement": [AnnotationReplacement {
            old_id: "old".into(),
            entity: list_annotation(),
        }],
        "siteSummary": [SiteSummary {
            hostname: "example.com".into(),
            entry_count: 3,
            unread_count: 2,
            saved_count: 1,
        }],
        "embeddedTopic": [EmbeddedTopic { topic: topic(false), kind: Kind::Topic, similarity: 0.5 }],
        "embeddedFeed": [EmbeddedFeed { feed: feed(None, None), kind: Kind::Feed, similarity: 0.5 }],
        "embeddedEntry": [
            embedded(entry(), Kind::Entry, ""),
            embedded(highlighted(), Kind::Annotation, "parent"),
        ],
        "similarTopic": [SimilarTopic::sample()],
        "allEntitiesCounts": [AllEntitiesCounts { entry_count: 3, unread_count: 2, saved_count: 1 }],
        "tagCounts": [TagCounts { id: id('1'), entry_count: 3, unread_count: 2, saved_count: 1 }],
        "folderCounts": [FolderCounts {
            id: "group".into(),
            entry_count: 3,
            unread_count: 2,
            saved_count: 1,
        }],
        "libraryMatches": [LibraryMatches {
            ids: vec!["entry".into()],
            all: 1,
            feeds: matches(),
            sites: matches(),
            topics: matches(),
            tags: matches(),
            smart_folders: matches(),
            folders: matches(),
            history: vec![0, 1],
        }],
        "favorites": [Favorites {
            favorites: vec![
                FavoriteNode::Group {
                    id: "group".into(),
                    title: "Group".into(),
                    children: ["entry", "feed", "topic", "tag", "history", "smart-folder"]
                        .map(|kind| FavoriteNode::Target(target(kind)))
                        .into(),
                },
                FavoriteNode::Target(FavoriteTarget::Site { hostname: "example.com".into() }),
            ],
        }],
        "favoriteStatusChange": [FavoriteStatusChange { target: target("entry"), favorited: true }],
        "favoriteEdit": [
            FavoriteEdit::CreateGroup { id: "group".into(), title: "Group".into(), parent: None },
            FavoriteEdit::RenameGroup { id: "group".into(), title: "Group".into() },
            FavoriteEdit::DeleteGroup { id: "group".into() },
            FavoriteEdit::Move {
                node: FavoriteNodeRef::Group { id: "group".into() },
                parent: Some("parent".into()),
            },
            FavoriteEdit::Move { node: FavoriteNodeRef::Target(target("feed")), parent: None },
        ],
        "smartFolder": [
            smart_folder(json!({})),
            smart_folder(json!({
                "topicIds": ["topic"],
                "tagIds": [id('1')],
                "topicMatch": "any",
                "tagMatch": "all",
                "readStatus": "unread",
                "colors": ["red"],
            })),
        ],
        "smartFolderEvaluation": [Evaluation::sample(vec![entry().into(), list_annotation()])],
        "navigationPosition": [NavigationPosition::default()],
        "navigationResult": NavigationResult::samples(),
        "savedHistoryDestination": SavedDestination::samples(),
        "visitedEntry": visits,
        "importedEntry": [ImportedEntry {
            entry: entry(),
            imported_at: "2026-01-01T00:00:00Z".into(),
        }],
    });
    let app = json!({
        "embeddingStartupStatus": [
            EmbeddingStartupStatus::default(),
            EmbeddingStartupStatus {
                state: EmbeddingStartupState::Downloading,
                filename: Some("model.onnx".into()),
                bytes_received: 1,
                total_bytes: Some(2),
                error: Some("Error".into()),
                diagnostic_id: Some("diagnostic".into()),
            },
        ],
        "libraryStatus": [status(None), status(Some(LibraryReadOnlyCause::Older))],
        "libraryUpgrade": [
            UpgradeState::Idle,
            UpgradeState::Running { progress: None },
            UpgradeState::Running {
                progress: Some(UpgradeProgress {
                    phase: UpgradePhase::BackingUp,
                    converted: 1,
                    unchanged: 2,
                    reconciled: 3,
                }),
            },
            UpgradeState::Failed {
                message: "Message".into(),
                errors: vec!["Error".into()],
                read_error: Some("Error".into()),
            },
            UpgradeState::Succeeded { report: report(), restarting: true, read_error: None },
        ],
        "serializedError": [
            error(),
            SerializedError { diagnostic_id: Some("diagnostic".into()), ..error() },
        ],
        "articleDiagnostic": ArticleDiagnostic::samples(),
        "errorConsoleSnapshot": Snapshot::samples(),
        "processorInput": ProcessorInput::samples(),
        "loadArticleResult": LoadArticleResult::samples(ProcessedArticle::sample()),
        "loaderPageLoaded": [LoaderPageLoaded { url: "https://example.com/".into() }],
        "loaderClosed": [
            LoaderClosed {
                loader_url: "https://example.com/".into(),
                page_url: "https://example.com/".into(),
                same_page: true,
                capture_id: Some("capture".into()),
                processing: false,
                article: Some(ProcessedArticle::sample()),
                error: None,
            },
            LoaderClosed {
                loader_url: "https://example.com/".into(),
                page_url: "https://example.com/other".into(),
                same_page: false,
                capture_id: None,
                processing: false,
                article: None,
                error: Some(error()),
            },
        ],
        "collectionFilter": [
            CollectionFilter::Unread,
            CollectionFilter::Saved,
            CollectionFilter::All,
        ],
        "bookmarkResult": [BookmarkResult::sample(entry())],
        "entryFailure": [EntryFailure::sample()],
        "addFeedError": AddFeedError::samples(),
        "addedFeed": AddedFeed::samples(feed(None, None), vec![entry()]),
        "feedRefreshOutcome": [FeedRefreshOutcome {
            feeds: vec![feed(None, None)],
            failures: vec![FeedRefreshFailure {
                id: "feed".into(),
                title: "Feed".into(),
                code: "app:error".into(),
                message: "Message".into(),
            }],
        }],
        "fetchSettings": [FetchSettings::sample()],
        "htmlReaderPrefs": [HtmlReaderPrefs {
            font_family: "serif".into(),
            font_size: 16.0,
            line_height: 1.5,
        }],
    });
    let outcomes = json!({
        "feedImportOutcome": [
            Outcome {
                result: Some(ImportResult {
                    added: vec![feed(None, None)],
                    skipped: vec!["https://example.com/feed".into()],
                    failed: 1,
                }),
                error: None,
            },
            Outcome::<ImportResult> { result: None, error: Some(error()) },
        ],
        "bookmarkImportOutcome": [
            Outcome {
                result: Some(BookmarkImportResult {
                    added: vec!["entry".into()],
                    updated: vec![],
                    failed: 1,
                }),
                error: None,
            },
            Outcome::<BookmarkImportResult> { result: None, error: Some(error()) },
        ],
        "exportOutcome": [
            Outcome { result: Some(()), error: None },
            Outcome::<()> { result: None, error: Some(error()) },
        ],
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
    let samples: serde_json::Map<_, _> = [library, app, outcomes]
        .into_iter()
        .flat_map(|group| group.as_object().cloned().unwrap_or_default())
        .collect();
    serde_json::to_string_pretty(&samples).unwrap() + "\n"
}

#[test]
fn generated_typescript_is_current() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/platform");
    let update = std::env::var_os("XAGA_UPDATE_TYPES").is_some();
    for (file, expected) in [
        ("generated/names.ts", names()),
        ("generated/capabilities.ts", capabilities()),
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
