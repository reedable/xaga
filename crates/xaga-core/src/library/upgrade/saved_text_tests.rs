//! The 0.37 upgrade: what the user typed is escaped once, and saved Feed data is sanitized.
//! Rust cannot run DOMPurify, so a stand-in takes its place, as in `feed_capture_tests.rs`.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{UpgradeReport, faults, upgrade_library};
use crate::atom::FeedHtml;
use crate::embeddings::pipeline::annotation_embedding_entry;
use crate::embeddings::{EmbeddingEntry, EmbeddingsDb, EntityCriteria};
use crate::html_text::html_to_text;
use crate::library::{self, LibraryLocation, LibraryManifest, LibraryVersion};
use crate::persistence::{articles::read_article, topics::read_topic};
use crate::{favorites::Favorites, md, smart_folders, tags::Tags};

const TYPED: [&str; 4] = [
    "Using <canvas>",
    "AT&T",
    "&lt;video&gt;",
    "<script>steal()</script>",
];
const SAVED: [&str; 4] = [
    "Using &lt;canvas&gt;",
    "AT&amp;T",
    "&amp;lt;video&amp;gt;",
    "&lt;script&gt;steal()&lt;/script&gt;",
];

fn old() -> LibraryVersion {
    LibraryVersion::new(0, 36)
}

fn new() -> LibraryVersion {
    LibraryVersion::new(0, 37)
}

fn write(path: &Path, contents: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

fn json(value: &str) -> String {
    serde_json::to_string(value).unwrap()
}

/// An article with every kind of value that the user types in one.
fn article(id: &str, values: [&str; 4]) -> String {
    let [comment, tag, text, note] = values.map(json);
    format!(
        "---\n# kept\nid: {id}\nsource: https://example.test/{id}?a=1&b=2\ntitle: Drawing &amp; shapes\ncreated: '2026-01-01T00:00:00Z'\nsummary: <p>Learn &amp; draw</p>\ncomment: {comment}\ntags: [{tag}, plain]\nannotations:\n  - id: note-{id}\n    text:\n      - {text}\n      - two\n    occurrence: [0, 0]\n    color: blue\n    comment: {note}\n    tags: [{tag}]\n    own: kept <b>\n    created_at: '2026-01-01T00:00:00Z'\n---\n\nBody with <b>markup</b> & more\n"
    )
}

fn topic(values: [&str; 4]) -> String {
    let [title, tag, summary, _] = values.map(json);
    format!(
        "---\nid: topic\ntitle: {title}\ncreated: '2026-01-01T00:00:00Z'\nsummary: {summary}\ntags: [{tag}]\n---\n\n"
    )
}

/// The path and text of every file that holds what the user typed.
fn user_files(dir: &Path, values: [&str; 4]) -> BTreeMap<PathBuf, String> {
    let trash = library::trash_dir(dir);
    let tags: String = values
        .iter()
        .enumerate()
        .map(|(at, name)| {
            format!(
                "- id: 0000000{at}-0000-4000-8000-000000000000\n  name: {}\n",
                json(name)
            )
        })
        .collect();
    let folders: Vec<_> = values
        .iter()
        .enumerate()
        .map(|(at, name)| {
            serde_json::json!({"id": format!("folder-{at}"), "name": name, "criteria": {
                "topicIds": [], "tagIds": [], "topicMatch": "any", "tagMatch": "any",
                "readStatus": null, "colors": ["blue"]}})
        })
        .collect();
    let created = serde_json::json!({"action": "create", "folder": folders[0]});
    let groups: String = values
        .iter()
        .enumerate()
        .map(|(at, title)| {
            format!(
                "- type: group\n  id: group-{at}\n  title: {}\n  children: []\n",
                json(title)
            )
        })
        .collect();
    BTreeMap::from([
        (library::pdf_entry_path(dir, "pdf"), article("pdf", values)),
        (library::entry_path(dir, "one"), article("one", values)),
        (library::entry_path(&trash, "gone"), article("gone", values)),
        (library::topic_path(dir, "topic"), topic(values)),
        (library::tags_path(dir), format!("tags:\n{tags}")),
        (
            library::smart_folders_path(dir),
            serde_json::to_string(&folders).unwrap(),
        ),
        (library::smart_folder_journal_path(dir), created.to_string()),
        (
            library::favorites_path(dir),
            format!("favorites:\n{groups}"),
        ),
    ])
}

/// A 0.36 library that holds `files`.
fn save_library(dir: &Path, files: &BTreeMap<PathBuf, String>) {
    write(
        &library::metadata_manifest_path(dir),
        &format!("format_version: \"{}\"\n", old()),
    );
    for (path, contents) in files {
        write(path, contents);
    }
}

fn version(dir: &Path) -> Option<LibraryVersion> {
    LibraryManifest::read(dir)
        .unwrap()
        .unwrap()
        .format_version()
}

/// Every value that the user typed, as saved, by where it is.
async fn values(dir: &Path) -> BTreeMap<String, Vec<String>> {
    let mut found = BTreeMap::new();
    for path in [
        library::pdf_entry_path(dir, "pdf"),
        library::entry_path(dir, "one"),
        library::entry_path(&library::trash_dir(dir), "gone"),
        library::topic_path(dir, "topic"),
    ] {
        let raw = std::fs::read_to_string(&path).unwrap();
        let (fields, _) = md::parse_document(&raw).unwrap();
        let mut values = vec![fields.title, fields.summary.unwrap()];
        values.extend(fields.comment);
        values.extend(fields.tags);
        for annotation in fields.annotations {
            values.extend(annotation.text);
            values.extend(annotation.comment);
            values.extend(annotation.tags);
        }
        found.insert(path.display().to_string(), values);
    }
    let tags = Tags::read(dir).await.unwrap().tags;
    let names = tags.into_iter().map(|tag| tag.name).collect();
    found.insert("tags".into(), names);
    let folders = serde_json::to_value(smart_folders::list(dir).await.unwrap()).unwrap();
    let names = folders.as_array().unwrap().iter();
    let names = names.map(|folder| folder["name"].as_str().unwrap().to_owned());
    found.insert("smart folders".into(), names.collect());
    let journal = std::fs::read(library::smart_folder_journal_path(dir)).unwrap();
    let journal: serde_json::Value = serde_json::from_slice(&journal).unwrap();
    let name = journal["folder"]["name"].as_str().unwrap().to_owned();
    found.insert("interrupted smart folder".into(), vec![name]);
    let favorites = serde_json::to_value(Favorites::read(dir).await.unwrap()).unwrap();
    let groups = favorites["favorites"].as_array().unwrap().iter();
    let titles = groups.map(|group| group["title"].as_str().unwrap().to_owned());
    found.insert("favorite folders".into(), titles.collect());
    found
}

/// The library that the upgrade must give, whatever interrupted it.
async fn expected() -> BTreeMap<String, Vec<String>> {
    let dir = tempfile::tempdir().unwrap();
    save_library(dir.path(), &user_files(dir.path(), SAVED));
    let root = dir.path().display().to_string();
    let values = values(dir.path()).await.into_iter();
    values.map(|(at, v)| (at.replace(&root, ""), v)).collect()
}

async fn actual(dir: &Path) -> BTreeMap<String, Vec<String>> {
    let root = dir.display().to_string();
    let values = values(dir).await.into_iter();
    values.map(|(at, v)| (at.replace(&root, ""), v)).collect()
}

async fn upgrade(dir: &Path) -> UpgradeReport {
    let lock = library::acquire_lock(&LibraryLocation::local(dir)).unwrap();
    upgrade_library(
        &LibraryLocation::local(dir),
        &lock,
        new(),
        &async |html| Ok(html),
        |_| {},
    )
    .await
}

#[tokio::test]
async fn everything_that_the_user_typed_is_escaped_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = user_files(root, TYPED);
    save_library(root, &files);

    let report = upgrade(root).await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(version(root), Some(new()));
    assert_eq!(actual(root).await, expected().await);
    assert!(!library::upgrade_staging_dir(root).exists());

    // Nothing but the user's text changes, down to comments and unknown fields.
    for id in ["one", "pdf"] {
        let path = match id {
            "pdf" => library::pdf_entry_path(root, id),
            _ => library::entry_path(root, id),
        };
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            article(id, SAVED)
                .replace(
                    "tags: [\"AT&amp;T\", plain]",
                    "tags: [\"AT&amp;T\",\"plain\"]"
                )
                .replace(
                    "text:\n      - \"&amp;lt;video&amp;gt;\"\n      - two\n",
                    "text: [\"&amp;lt;video&amp;gt;\",\"two\"]\n"
                ),
            "{}",
            path.display()
        );
    }

    // What each reader shows is what the user typed.
    for (saved, typed) in SAVED.into_iter().zip(TYPED) {
        assert_eq!(html_to_text(saved), typed);
    }

    let once = actual(root).await;
    let again = upgrade(root).await;
    assert!(again.errors.is_empty(), "{again:?}");
    assert_eq!(actual(root).await, once);
}

#[tokio::test]
async fn an_interrupted_upgrade_escapes_everything_once() {
    let expected = expected().await;
    let one = |dir: &Path| library::entry_path(dir, "one");
    let phases: [(&str, fn(&Path) -> PathBuf); 9] = [
        ("user_text_stage", |dir| library::entry_path(dir, "one")),
        ("user_text_stage", library::favorites_path),
        ("user_text_staged", Path::to_owned),
        ("user_text_replace", |dir| library::entry_path(dir, "one")),
        ("user_text_replace", library::tags_path),
        ("user_text_replace", library::smart_folders_path),
        ("user_text_replace", |dir| library::topic_path(dir, "topic")),
        ("manifest_complete", Path::to_owned),
        ("feed_html", |dir| library::entry_path(dir, "scripted")),
    ];
    for (phase, path) in phases {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut files = user_files(root, TYPED);
        // A summary that the stand-in changes.
        files.insert(
            library::entry_path(root, "scripted"),
            article("scripted", ["a", "b", "c", "d"]).replace("<p>Learn", "<i>unsafe</i><p>Learn"),
        );
        save_library(root, &files);
        faults().lock().unwrap().insert((path(root), phase.into()));

        let lock = library::acquire_lock(&LibraryLocation::local(root)).unwrap();
        let failed = upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            new(),
            &stand_in,
            |_| {},
        )
        .await;
        assert_eq!(failed.errors.len(), 1, "{phase}: {failed:?}");
        assert_eq!(version(root), Some(old()), "{phase}");
        if phase.starts_with("user_text_stage") {
            for (path, contents) in &files {
                let now = std::fs::read_to_string(path).unwrap();
                assert_eq!(&now, contents, "{phase} changed {}", path.display());
            }
        }
        let finished = upgrade_library(
            &LibraryLocation::local(root),
            &lock,
            new(),
            &stand_in,
            |_| {},
        )
        .await;
        assert!(finished.errors.is_empty(), "{phase}: {finished:?}");
        assert_eq!(actual(root).await, expected, "{phase}");
        assert!(one(root).is_file());
        assert!(!library::upgrade_staging_dir(root).exists());
    }
}

#[tokio::test]
async fn a_file_deleted_while_the_upgrade_is_interrupted_stays_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save_library(root, &user_files(root, TYPED));
    let deleted = library::entry_path(root, "one");
    let fault = (library::tags_path(root), "user_text_replace".into());
    faults().lock().unwrap().insert(fault);
    assert_eq!(upgrade(root).await.errors.len(), 1);
    std::fs::remove_file(&deleted).unwrap();

    let report = upgrade(root).await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert!(!deleted.exists());
}

#[tokio::test]
async fn text_in_any_yaml_layout_is_escaped() {
    for (saved, shown) in [
        ("comment: See <canvas> & more", "See <canvas> & more"),
        ("comment: 'It''s <b>'", "It's <b>"),
        (
            "comment: |\n  one <b>\n  two & three\n",
            "one <b>\ntwo & three\n",
        ),
        ("comment: >-\n  one <b>\n  two\n", "one <b> two"),
        ("comment:\n  See <b>", "See <b>"),
    ] {
        let raw = format!(
            "---\nid: a\nsource: https://example.test/a\ntitle: T\n{}\ncreated: '2026-01-01T00:00:00Z'\n---\n\nBody\n",
            saved.trim_end()
        );
        let rendered = super::user_text::escape_document(&raw, &["comment"]);
        let rendered = rendered.unwrap().unwrap();
        let comment = md::parse_document(&rendered).unwrap().0.comment.unwrap();
        let shown = crate::html_text::escape_text(shown);
        assert_eq!(comment.trim_end(), shown.trim_end(), "{saved}");
    }
}

/// Markup, so that the stand-in finds it only in HTML that nothing has changed yet.
fn replace(html: Vec<String>) -> Vec<String> {
    let each = html.into_iter();
    each.map(|html| html.replace("<i>unsafe</i>", "safe"))
        .collect()
}

async fn stand_in(feed: FeedHtml) -> Result<FeedHtml, String> {
    Ok(FeedHtml {
        text: replace(feed.text),
        html: replace(feed.html),
    })
}

const FEED: &str = r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>feed</id><title>News &amp;lt;local&amp;gt;</title><updated>2026-01-01T00:00:00Z</updated><link rel="self" href="https://example.test/feed.xml?a=1&amp;b=2"/><entry><id>urn:1?a&amp;b</id><title>One</title><updated>2026-01-01T00:00:00Z</updated><author><name>&lt;i&gt;unsafe&lt;/i&gt; Name</name><email>a@example.test (&lt;i&gt;unsafe&lt;/i&gt; Name)</email></author><link rel="alternate" href="https://example.test/1?a=1&amp;b=2"/><summary>&lt;i&gt;unsafe&lt;/i&gt; summary &lt;b&gt;kept&lt;/b&gt;</summary><content type="html">&lt;i&gt;unsafe&lt;/i&gt; content &lt;b&gt;kept&lt;/b&gt;</content></entry></feed>"#;

fn with_summary(id: &str, summary: &str) -> String {
    format!(
        "---\nid: {id}\nsource: https://example.test/{id}?a=1&b=2\ntitle: T\ncreated: '2026-01-01T00:00:00Z'\nsummary: {}\nown: kept\n---\n\nBody <i>unsafe</i>\n",
        json(summary)
    )
}

fn feed_files(dir: &Path) -> BTreeMap<PathBuf, String> {
    let summary = "<i>unsafe</i> <b>kept</b>";
    let trash = library::trash_dir(dir);
    BTreeMap::from([
        (
            library::entry_path(dir, "one"),
            with_summary("one", summary),
        ),
        (
            library::entry_path(dir, "clean"),
            with_summary("clean", "<b>kept</b>"),
        ),
        (
            library::entry_path(&trash, "gone"),
            with_summary("gone", summary),
        ),
        (library::feed_path(dir, "feed"), FEED.into()),
    ])
}

#[tokio::test]
async fn saved_feed_data_is_sanitized_and_nothing_else_changes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = feed_files(root);
    save_library(root, &files);
    let before: atom_syndication::Feed = FEED.parse().unwrap();

    let lock = library::acquire_lock(&LibraryLocation::local(root)).unwrap();
    let report = upgrade_library(
        &LibraryLocation::local(root),
        &lock,
        new(),
        &stand_in,
        |_| {},
    )
    .await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(report.converted, 3, "an unchanged file is not written");
    for (path, contents) in &files {
        if path.extension().is_some_and(|kind| kind == "md") {
            let expected = contents.replace("summary: \"<i>unsafe</i>", "summary: \"safe");
            assert_eq!(std::fs::read_to_string(path).unwrap(), expected);
        }
    }
    let raw = std::fs::read_to_string(library::feed_path(root, "feed")).unwrap();
    let after: atom_syndication::Feed = raw.parse().unwrap();
    let (was, now) = (&before.entries[0], &after.entries[0]);
    assert_eq!(
        now.summary.as_ref().unwrap().value,
        "safe summary <b>kept</b>"
    );
    let content = now.content.as_ref().unwrap().value.as_deref();
    assert_eq!(content, Some("safe content <b>kept</b>"));
    assert_eq!(now.authors[0].name, "safe Name");
    let email = now.authors[0].email.as_deref();
    assert_eq!(email, Some("a@example.test (safe Name)"));
    assert_eq!((&now.id, &now.links), (&was.id, &was.links));
    assert_eq!((&after.id, &after.links), (&before.id, &before.links));
    assert_eq!(after.title, before.title);

    // An interrupted upgrade starts again from the old version.
    let read = || -> Vec<String> {
        let paths = files.keys();
        paths
            .map(|path| std::fs::read_to_string(path).unwrap())
            .collect()
    };
    let once = read();
    write(
        &library::metadata_manifest_path(root),
        &format!("format_version: \"{}\"\n", old()),
    );
    let again = upgrade_library(
        &LibraryLocation::local(root),
        &lock,
        new(),
        &stand_in,
        |_| {},
    )
    .await;
    assert_eq!((again.converted, again.errors.len()), (0, 0));
    assert_eq!(read(), once);
}

#[tokio::test]
async fn a_failed_dompurify_leaves_the_files_and_the_upgrade_pending() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let files = feed_files(root);
    save_library(root, &files);
    let lock = library::acquire_lock(&LibraryLocation::local(root)).unwrap();
    // The last one loses a value, as a broken window would.
    let fails = async |_: FeedHtml| Err("timed out".to_owned());
    let loses = async |feed: FeedHtml| {
        Ok(FeedHtml {
            text: feed.text,
            html: vec![],
        })
    };
    for report in [
        upgrade_library(&LibraryLocation::local(root), &lock, new(), &fails, |_| {}).await,
        upgrade_library(&LibraryLocation::local(root), &lock, new(), &loses, |_| {}).await,
    ] {
        assert_eq!(report.errors.len(), 1, "{report:?}");
        assert_eq!(version(root), Some(old()));
        for (path, contents) in &files {
            assert_eq!(&std::fs::read_to_string(path).unwrap(), contents);
        }
    }
    let report = upgrade_library(
        &LibraryLocation::local(root),
        &lock,
        new(),
        &stand_in,
        |_| {},
    )
    .await;
    assert!(report.errors.is_empty(), "{report:?}");
}

#[tokio::test]
async fn html_is_sent_in_requests_that_the_window_can_finish() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let long = "x".repeat(700 * 1024);
    let mut files: BTreeMap<_, _> = (0..5)
        .map(|at| {
            let id = format!("article-{at}");
            (library::entry_path(root, &id), with_summary(&id, &long))
        })
        .collect();
    let entry = &FEED[FEED.find("<entry>").unwrap()..FEED.find("</feed>").unwrap()];
    let entry = entry.replace("content &lt;b&gt;", &long);
    files.insert(
        library::feed_path(root, "feed"),
        FEED.replace("</feed>", &format!("{entry}{entry}</feed>")),
    );
    save_library(root, &files);
    let sizes = std::sync::Mutex::new(Vec::new());
    let sanitize = async |feed: FeedHtml| {
        let size: usize = feed.html.iter().chain(&feed.text).map(String::len).sum();
        sizes.lock().unwrap().push(size);
        Ok(feed)
    };
    let lock = library::acquire_lock(&LibraryLocation::local(root)).unwrap();
    let report = upgrade_library(
        &LibraryLocation::local(root),
        &lock,
        new(),
        &sanitize,
        |_| {},
    )
    .await;
    assert!(report.errors.is_empty(), "{report:?}");
    let sizes = sizes.into_inner().unwrap();
    assert!(sizes.len() >= 7, "{sizes:?}");
    assert!(sizes.iter().all(|size| *size <= 1024 * 1024), "{sizes:?}");
}

#[tokio::test]
async fn the_index_gains_the_text_and_keeps_its_vectors() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut files = user_files(root, TYPED);
    files.append(&mut BTreeMap::from([(
        library::entry_path(root, "scripted"),
        with_summary("scripted", "<i>unsafe</i> <b>shapes</b>"),
    )]));
    save_library(root, &files);
    let vector = || Some(vec![0.5; 384]);
    let mut rows = Vec::new();
    for id in ["one", "scripted"] {
        let article = read_article(root, id).await.unwrap();
        rows.push(EmbeddingEntry::from_article(&article, vector(), vec![]));
        for annotation in &article.annotations {
            let row = annotation_embedding_entry(&article.meta, annotation, vec![], vector());
            rows.push(row);
        }
    }
    let topic = read_topic(root, "topic").await.unwrap();
    rows.push(EmbeddingEntry::from_topic(&topic, vector()));
    let db = EmbeddingsDb::open(&LibraryLocation::local(root))
        .await
        .unwrap();
    db.create_batch(rows).await.unwrap();
    drop(db);
    // 0.36 kept no text of an article's summary. The next writer adds the columns, empty.
    let path = library::index_path(&LibraryLocation::local(root));
    let index = lancedb::connect(path.to_str().unwrap()).execute();
    let table = index.await.unwrap().open_table("documents").execute();
    let columns = ["title_text", "summary_text"];
    table.await.unwrap().drop_columns(&columns).await.unwrap();

    let lock = library::acquire_lock(&LibraryLocation::local(root)).unwrap();
    let report = upgrade_library(
        &LibraryLocation::local(root),
        &lock,
        new(),
        &stand_in,
        |_| {},
    )
    .await;
    assert!(report.errors.is_empty(), "{report:?}");

    let db = EmbeddingsDb::open_readonly(&LibraryLocation::local(root))
        .await
        .unwrap();
    let note = format!("{} two", SAVED[2]);
    for (id, title, summary) in [
        ("one", "Drawing &amp; shapes", "<p>Learn &amp; draw</p>"),
        ("scripted", "T", "safe <b>shapes</b>"),
        ("note-one", &note, ""),
        ("topic", SAVED[0], SAVED[2]),
    ] {
        let row = db.find_entry_by_id(id).await.unwrap().unwrap();
        assert_eq!((row.title.as_str(), row.summary.as_str()), (title, summary));
        assert!(row.vector.is_some(), "{id} lost its vector");
    }
    for (text, found) in [
        ("learn & draw", vec!["one"]),
        ("safe shapes", vec!["scripted"]),
        ("&lt;video&gt; two", vec!["note-one"]),
        ("<p>", vec![]),
        ("<b>", vec![]),
        ("&amp;", vec![]),
    ] {
        let criteria = EntityCriteria {
            text: text.into(),
            ..Default::default()
        };
        let rows = db.list_embedded_matching(&criteria).await.unwrap();
        let rows =
            serde_json::to_value(rows.iter().map(|row| &row.row.entry.id).collect::<Vec<_>>());
        assert_eq!(rows.unwrap(), serde_json::json!(found), "{text}");
    }
}
