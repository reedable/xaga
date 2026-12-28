//! What Xaga saves, finds, exports and upgrades for titles, Feed names and Feed
//! descriptions. Every check reads the saved files or a public result, so it does not
//! depend on which function does the work.
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::embeddings::pipeline::annotation_embedding_entry;
use crate::embeddings::{EmbeddingEntry, EmbeddingsDb};
use crate::library::{self, LibraryManifest, LibraryVersion};
use crate::library_writer::{LibraryWriter, Tier};
use crate::persistence::articles::read_article;
use crate::persistence::bookmarks::{ExportedArticles, export_articles, import_bookmarks};
use crate::persistence::feeds::{FeedStateIds, list_feeds, refresh_saved_feed};
use crate::persistence::topics::read_topic;
use crate::query::library_filter::{LibraryFilter, list_matching_entry_ids, match_library};
use crate::types::EntityFilter;

const SHOWN: &str = "Using the <canvas> element";
const SAVED: &str = "Using the &lt;canvas&gt; element";

/// The last library version without escaped titles, and the one that introduces them.
fn versions() -> (LibraryVersion, LibraryVersion) {
    (LibraryVersion::new(0, 35), LibraryVersion::new(0, 36))
}

fn start(dir: &Path) -> LibraryWriter {
    LibraryWriter::start(dir.into(), library::acquire_lock(dir).unwrap())
}

/// The `title` in an article file, exactly as saved.
fn article_title(path: &Path) -> String {
    let raw = std::fs::read_to_string(path).unwrap();
    crate::md::parse_document(&raw).unwrap().0.title
}

fn saved_feed(dir: &Path, id: &str) -> atom_syndication::Feed {
    let raw = std::fs::read_to_string(library::feed_path(dir, id)).unwrap();
    raw.parse().unwrap()
}

/// Serves `body` once and returns the address to fetch it from.
fn serve(body: &str, address: &str) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut head = Vec::new();
        let mut buffer = [0u8; 1024];
        while !head.windows(4).any(|window| window == b"\r\n\r\n") {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => head.extend_from_slice(&buffer[..count]),
            }
        }
        let _ = stream.write_all(response.as_bytes());
    });
    format!("http://127.0.0.1:{port}/{address}")
}

/// Refreshes a new Feed from `xml` and returns its ID. It starts from a saved file because
/// adding a Feed fetches it over HTTPS, which the local server does not speak.
async fn add(dir: &Path, writer: &LibraryWriter, xml: &str, address: &str) -> String {
    let link = serve(xml, address).replace('&', "&amp;");
    write(
        &library::feed_path(dir, "feed"),
        &format!(
            "<feed xmlns=\"http://www.w3.org/2005/Atom\"><id>feed</id><title></title><updated>1970-01-01T00:00:00Z</updated><link rel=\"self\" href=\"{link}\"/></feed>"
        ),
    );
    refresh_saved_feed(
        &reqwest::Client::new(),
        dir,
        writer,
        "feed",
        &FeedStateIds::default(),
        10,
        1 << 20,
        &async |html| Ok(html),
    )
    .await
    .unwrap();
    "feed".into()
}

fn rss(channel: &str) -> String {
    format!(
        r#"<rss version="2.0"><channel><link>https://example.test/</link>{channel}</channel></rss>"#
    )
}

async fn save(dir: &Path, writer: &LibraryWriter, url: &str, title: &str) -> PathBuf {
    let article = writer
        .create_article(
            Tier::Interactive,
            url.into(),
            title.into(),
            None,
            None,
            None,
            None,
            "Body".into(),
            HashMap::new(),
        )
        .await
        .unwrap();
    library::entry_path(dir, &article.meta.id)
}

// ── Saving ──────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_typed_feed_name_is_escaped_once_however_often_it_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let writer = start(dir.path());
    let id = add(dir.path(), &writer, &rss("<title>News</title>"), "feed.xml").await;
    // Edit Feed sends the name as the user sees it, each time it saves.
    for _ in 0..2 {
        writer
            .update_feed_settings(
                Tier::Interactive,
                id.clone(),
                "News <local>".into(),
                None,
                FeedStateIds::default(),
            )
            .await
            .unwrap();
        assert_eq!(
            saved_feed(dir.path(), &id).title().value,
            "News &lt;local&gt;"
        );
    }
    writer.shutdown().await;
}

#[tokio::test]
async fn a_website_title_is_saved_escaped() {
    let dir = tempfile::tempdir().unwrap();
    let writer = start(dir.path());
    let url = "https://example.test/canvas";
    // Saving the same article again, as a reload does, escapes the new title once.
    for _ in 0..2 {
        let path = save(dir.path(), &writer, url, SHOWN).await;
        assert_eq!(article_title(&path), SAVED);
    }
    writer.shutdown().await;
}

#[tokio::test]
async fn a_publishers_escaped_title_is_saved_as_supplied() {
    let dir = tempfile::tempdir().unwrap();
    let writer = start(dir.path());
    let id = add(
        dir.path(),
        &writer,
        &rss(
            "<title>Feed</title><item><title>Using the &amp;lt;canvas&amp;gt; element</title>
            <link>https://example.test/canvas</link><guid>canvas</guid></item>",
        ),
        "feed.xml",
    )
    .await;
    assert_eq!(
        saved_feed(dir.path(), &id).entries()[0].title().value,
        SAVED
    );
    let article = library::entry_path(
        dir.path(),
        &crate::util::url_hash12("https://example.test/canvas"),
    );
    assert_eq!(article_title(&article), SAVED);
    writer.shutdown().await;
}

#[tokio::test]
async fn a_feed_description_is_saved_as_one_escaped_line() {
    let dir = tempfile::tempdir().unwrap();
    let writer = start(dir.path());
    let id = add(
        dir.path(),
        &writer,
        &rss("<title>Feed</title><description><![CDATA[<p>Q&amp;A for &lt;curious&gt; readers</p><p>Weekly</p>]]></description>"),
        "feed.xml",
    )
    .await;
    assert_eq!(
        saved_feed(dir.path(), &id).subtitle().unwrap().value,
        "Q&amp;A for &lt;curious&gt; readers Weekly"
    );
    writer.shutdown().await;
}

#[tokio::test]
async fn an_address_or_identifier_saved_as_a_title_is_escaped() {
    let dir = tempfile::tempdir().unwrap();
    let writer = start(dir.path());

    let id = add(
        dir.path(),
        &writer,
        &rss("<item><link>https://example.test/untitled</link>
            <guid isPermaLink=\"false\">item?a=1&amp;copy=2</guid></item>"),
        "feed.xml?a=1&copy=2",
    )
    .await;
    let feed = saved_feed(dir.path(), &id);
    assert!(
        feed.title().value.ends_with("?a=1&amp;copy=2"),
        "unnamed Feed: {}",
        feed.title().value
    );
    assert_eq!(feed.entries()[0].title().value, "item?a=1&amp;copy=2");
    let untitled = library::entry_path(
        dir.path(),
        &crate::util::url_hash12("https://example.test/untitled"),
    );
    assert_eq!(article_title(&untitled), "item?a=1&amp;copy=2");

    let pdf = "https://example.test/paper?a=1&copy=2";
    writer
        .save_pdf(pdf.into(), Some(b"%PDF-paper".to_vec()))
        .await
        .unwrap();
    let companion = library::pdf_entry_path(dir.path(), &crate::util::url_hash12(pdf));
    assert_eq!(
        article_title(&companion),
        "https://example.test/paper?a=1&amp;copy=2"
    );
    writer.shutdown().await;
}

// ── Bookmarks ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn an_exported_title_is_escaped_once_and_imports_as_the_same_title() {
    let source = tempfile::tempdir().unwrap();
    let writer = start(source.path());
    let bookmark =
        format!("<DL><DT><A HREF='https://example.test/canvas' COLOR='green'>{SAVED}</A></DL>");
    let imported = import_bookmarks(&writer, &bookmark).await.unwrap();
    let id = imported.added[0].id.clone();
    assert_eq!(
        article_title(&library::entry_path(source.path(), &id)),
        SAVED
    );

    let file = source.path().join("export.html");
    export_articles(
        source.path(),
        &ExportedArticles::Saved,
        &file,
        Some(&writer),
    )
    .await
    .unwrap();
    writer.shutdown().await;
    let exported = std::fs::read_to_string(&file).unwrap();
    assert!(exported.contains(&format!(">{SAVED}</A>")), "{exported}");

    let copy = tempfile::tempdir().unwrap();
    let writer = start(copy.path());
    import_bookmarks(&writer, &exported).await.unwrap();
    assert_eq!(article_title(&library::entry_path(copy.path(), &id)), SAVED);
    writer.shutdown().await;
}

// ── Text filter ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_text_filter_matches_titles_as_the_user_sees_them() {
    let dir = tempfile::tempdir().unwrap();
    // The files hold saved titles, whatever saved them.
    for (id, title) in [("canvas", SAVED), ("company", "AT&amp;T")] {
        write_article(dir.path(), id, title, "");
    }
    let db = EmbeddingsDb::open(dir.path()).await.unwrap();
    let mut rows = Vec::new();
    for id in ["canvas", "company"] {
        let article = read_article(dir.path(), id).await.unwrap();
        rows.push(EmbeddingEntry::from_article(&article, None, Vec::new()));
    }
    db.create_batch(rows).await.unwrap();

    for (typed, expected) in [
        ("<canvas>", vec!["canvas"]),
        ("AT&T", vec!["company"]),
        // The saved form is not what the user sees.
        ("&lt;", vec![]),
        ("&amp;", vec![]),
    ] {
        let filter = LibraryFilter {
            tag_ids: Vec::new(),
            text: typed.into(),
        };
        let found = list_matching_entry_ids(dir.path(), &db, &filter)
            .await
            .unwrap();
        let expected: HashSet<String> = expected.into_iter().map(Into::into).collect();
        assert_eq!(found, expected, "typed {typed}");
    }
}

// ── Library upgrade ─────────────────────────────────────────────────────────

fn write(path: &Path, contents: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

fn article(id: &str, title: &str, fields: &str) -> String {
    format!(
        "---\nid: {id}\nsource: https://example.test/{id}\ntitle: {}\ncreated: '2026-01-01T00:00:00Z'\n{fields}---\n\nBody with <b>markup</b> & more\n",
        serde_json::to_string(title).unwrap()
    )
}

fn write_article(dir: &Path, id: &str, title: &str, fields: &str) {
    write(&library::entry_path(dir, id), &article(id, title, fields));
}

/// Every file in the library except the manifest, by path.
fn files(dir: &Path) -> HashMap<PathBuf, Vec<u8>> {
    let mut found = HashMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for item in std::fs::read_dir(folder).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                // The index is derived and holds no user files.
                if path != library::index_path(dir) {
                    folders.push(path);
                }
            } else if path
                .extension()
                .is_some_and(|kind| kind == "md" || kind == "atom")
                || path == library::tags_path(dir)
            {
                found.insert(path.clone(), std::fs::read(path).unwrap());
            }
        }
    }
    found
}

fn mark_as_not_upgraded(dir: &Path) {
    let version = versions().0;
    let path = dir.join("metadata/library.yaml");
    write(&path, &format!("format_version: \"{version}\"\n"));
    assert_eq!(
        LibraryManifest::read(dir)
            .unwrap()
            .unwrap()
            .format_version(),
        Some(version)
    );
}

async fn upgrade(dir: &Path) {
    let lock = library::acquire_lock(dir).unwrap();
    let report = library::upgrade_library(dir, &lock, versions().1, |_| {}).await;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
}

#[tokio::test]
async fn the_upgrade_escapes_only_what_is_not_escaped_yet() {
    let titles = [
        ("plain", "No markup", "No markup"),
        ("unescaped", SHOWN, SAVED),
        (
            "escaped",
            "Drawing with &lt;canvas&gt;",
            "Drawing with &lt;canvas&gt;",
        ),
        ("mixed", "R&amp;D <beta>", "R&amp;D &lt;beta&gt;"),
        ("ampersand", "AT&T", "AT&amp;T"),
        (
            "address",
            "https://example.test/?a=1&copy=2",
            "https://example.test/?a=1&amp;copy=2",
        ),
        ("numeric", "It&#8217;s <new>", "It&#8217;s &lt;new&gt;"),
    ];
    let library = tempfile::tempdir().unwrap();
    let dir = library.path();
    let trash = library::trash_dir(dir);
    mark_as_not_upgraded(dir);
    for (id, title, _) in titles {
        write_article(dir, id, title, "");
        write(
            &library::entry_path(&trash, &format!("{id}-trash")),
            &article(&format!("{id}-trash"), title, ""),
        );
        write(
            &library::pdf_entry_path(dir, &format!("{id}-pdf")),
            &article(&format!("{id}-pdf"), title, ""),
        );
    }
    let xml = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let entries: String = titles
        .iter()
        .map(|(id, title, _)| {
            format!(
                "<entry><id>{id}</id><title>{}</title><updated>2026-01-01T00:00:00Z</updated><link rel=\"alternate\" href=\"https://example.test/{id}\"/></entry>",
                xml(title)
            )
        })
        .collect();
    let feed = "https://example.test/feed.xml";
    let feed_id = "feed";
    write(
        &library::feed_path(dir, feed_id),
        &format!(
            "<?xml version=\"1.0\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\"><id>{feed_id}</id><title>{}</title><subtitle>{}</subtitle><updated>2026-01-01T00:00:00Z</updated><link rel=\"self\" href=\"{feed}\"/>{entries}</feed>",
            xml("News <local>"),
            xml("Q&A for <curious> readers"),
        ),
    );

    upgrade(dir).await;

    for (id, _, expected) in titles {
        let article = library::entry_path(dir, id);
        let trashed = library::entry_path(&trash, &format!("{id}-trash"));
        let companion = library::pdf_entry_path(dir, &format!("{id}-pdf"));
        for path in [article, trashed, companion] {
            assert_eq!(article_title(&path), expected, "{}", path.display());
            // Nothing but the title changes.
            let raw = std::fs::read_to_string(&path).unwrap();
            assert!(raw.ends_with("Body with <b>markup</b> & more\n"), "{raw}");
        }
    }
    let saved = saved_feed(dir, feed_id);
    assert_eq!(saved.title().value, "News &lt;local&gt;");
    assert_eq!(
        saved.subtitle().unwrap().value,
        "Q&amp;A for &lt;curious&gt; readers"
    );
    let entry_titles: HashMap<_, _> = saved
        .entries()
        .iter()
        .map(|entry| (entry.id().to_owned(), entry.title().value.clone()))
        .collect();
    for (id, _, expected) in titles {
        assert_eq!(entry_titles[id], expected, "Feed article {id}");
    }

    // An interrupted upgrade starts again from the old version.
    let once = files(dir);
    mark_as_not_upgraded(dir);
    upgrade(dir).await;
    assert_eq!(files(dir), once, "a second run must change nothing");
}

#[tokio::test]
async fn the_upgrade_corrects_the_titles_already_in_the_index() {
    let library = tempfile::tempdir().unwrap();
    let dir = library.path();
    mark_as_not_upgraded(dir);
    let marked = "a marked <canvas> & more";
    write_article(
        dir,
        "unescaped",
        SHOWN,
        &format!(
            "annotations:\n- id: note\n  text: ['{marked}']\n  occurrence: [0]\n  color: blue\n  created_at: '2026-01-01T00:00:00Z'\n"
        ),
    );
    // An interrupted upgrade wrote this file, but not its row in the index.
    write_article(dir, "interrupted", SAVED, "");
    let trash = library::entry_path(&library::trash_dir(dir), "trashed");
    write(&trash, &article("trashed", SHOWN, ""));
    write(
        &library::feed_path(dir, "feed"),
        "<feed xmlns=\"http://www.w3.org/2005/Atom\"><id>feed</id><title>News &lt;local&gt;</title><subtitle>Q&amp;A for &lt;curious&gt; readers</subtitle><updated>2026-01-01T00:00:00Z</updated></feed>",
    );
    let own = "Topic <canvas> & more";
    write(
        &library::topic_path(dir, "topic"),
        &format!("---\nid: topic\ntitle: '{own}'\ncreated: '2026-01-01T00:00:00Z'\n---\n\n"),
    );

    let vector = || Some(vec![0.5; 384]);
    let mut rows = Vec::new();
    for id in ["unescaped", "interrupted", "trashed"] {
        let mut article = read_article(dir, "unescaped").await.unwrap();
        article.meta.id = id.into();
        article.meta.is_trashed = id == "trashed";
        rows.push(EmbeddingEntry::from_article(&article, vector(), Vec::new()));
        if id == "unescaped" {
            rows.push(annotation_embedding_entry(
                &article.meta,
                &article.annotations[0],
                Vec::new(),
                vector(),
            ));
        }
    }
    let feeds = list_feeds(dir, &FeedStateIds::default()).await.unwrap();
    rows.push(EmbeddingEntry::from_feed(&feeds[0], vector()));
    let topic = read_topic(dir, "topic").await.unwrap();
    rows.push(EmbeddingEntry::from_topic(&topic, vector()));
    let db = EmbeddingsDb::open(dir).await.unwrap();
    db.create_batch(rows).await.unwrap();
    drop(db);

    upgrade(dir).await;

    let db = EmbeddingsDb::open_readonly(dir).await.unwrap();
    for (id, title) in [
        ("unescaped", SAVED),
        ("interrupted", SAVED),
        ("trashed", SAVED),
        ("feed", "News &lt;local&gt;"),
        ("topic", own),
        ("note", marked),
    ] {
        let row = db.find_entry_by_id(id).await.unwrap().unwrap();
        assert_eq!(row.title, title, "{id}");
        assert!(row.vector.is_some(), "{id} lost its vector");
        if id == "feed" {
            assert_eq!(row.summary, "Q&amp;A for &lt;curious&gt; readers");
        }
    }
    let filter = LibraryFilter {
        tag_ids: Vec::new(),
        text: "<canvas>".into(),
    };
    let found = match_library(
        dir,
        &db,
        &filter,
        EntityFilter::All,
        Vec::new(),
        "2026-01-02T00:00:00Z",
        None,
    )
    .await
    .unwrap()
    .ids;
    for id in ["unescaped", "interrupted", "note"] {
        assert!(
            found.iter().any(|item| item == id),
            "{id} is not found by its text"
        );
    }
}

#[tokio::test]
async fn the_upgrade_leaves_the_users_own_text_alone() {
    let library = tempfile::tempdir().unwrap();
    let dir = library.path();
    mark_as_not_upgraded(dir);
    write_article(
        dir,
        "annotated",
        "No markup",
        "comment: See <canvas> & more\nannotations:\n- id: note\n  text: ['the <canvas> & more']\n  occurrence: [0]\n  color: blue\n  comment: Try <canvas> & more\n  created_at: '2026-01-01T00:00:00Z'\n",
    );
    write(
        &library::topic_path(dir, "topic"),
        "---\nid: topic\ntitle: 'Topic <canvas> & more'\ncreated: '2026-01-01T00:00:00Z'\nsummary: About <canvas> & more\n---\n\n",
    );
    let writer = start(dir);
    writer
        .create_tag("Tag <canvas> & more".into())
        .await
        .unwrap();
    writer.shutdown().await;
    drop(writer);
    let before = files(dir);
    assert_eq!(before.len(), 3);

    upgrade(dir).await;

    assert_eq!(files(dir), before);
}

#[tokio::test]
async fn an_annotation_topic_and_tag_are_saved_as_typed() {
    let library = tempfile::tempdir().unwrap();
    let dir = library.path();
    let writer = start(dir);
    let article = save(dir, &writer, "https://example.test/a", "No markup").await;
    let id = article.file_stem().unwrap().to_str().unwrap().to_owned();
    let annotation = serde_json::from_value(serde_json::json!({
        "id": "note",
        "title": "the <canvas> & more",
        "text": ["the <canvas> & more"],
        "occurrence": [0],
        "color": "blue",
        "reference": id,
        "createdAt": "2026-01-01T00:00:00Z",
        "tagIds": [],
    }))
    .unwrap();
    writer
        .add_annotation(Tier::Interactive, id.clone(), annotation)
        .await
        .unwrap();
    let saved = read_article(dir, &id).await.unwrap();
    assert_eq!(saved.annotations[0].title, "the <canvas> & more");
    let raw = std::fs::read_to_string(&article).unwrap();
    assert!(raw.contains("the <canvas> & more"), "{raw}");

    let topic = writer
        .create_topic(
            Tier::Interactive,
            "Topic <canvas> & more".into(),
            "About <canvas>".into(),
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        article_title(&library::topic_path(dir, &topic.id)),
        "Topic <canvas> & more"
    );

    let tag = writer
        .create_tag("Tag <canvas> & more".into())
        .await
        .unwrap();
    assert_eq!(tag.tag.name, "Tag <canvas> & more");
    let registry = std::fs::read_to_string(library::tags_path(dir)).unwrap();
    assert!(registry.contains("Tag <canvas> & more"), "{registry}");
    writer.shutdown().await;
}
