//! What a refresh saves from a Feed. Rust cannot run DOMPurify, so a stand-in takes its
//! place here. `capturedFeedHtml.test.ts` covers what DOMPurify returns.
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::atom::FeedHtml;
use crate::library::{self, LibraryLocation};
use crate::library_writer::LibraryWriter;
use crate::persistence::feeds::{FeedStateIds, refresh_all_feeds, refresh_saved_feed};

/// What takes the place of DOMPurify.
#[derive(Clone, Copy)]
enum StandIn {
    /// Returns the HTML with each [`UNSAFE`] replaced by [`SAFE`].
    Replaces,
    /// Returns the HTML as it is, as before capture sanitized it.
    Keeps,
    /// Returns an error, as when DOMPurify fails or times out.
    Fails,
}

impl StandIn {
    fn sanitize(self, html: &str) -> Result<String, String> {
        match self {
            Self::Replaces => Ok(html.replace(UNSAFE, SAFE)),
            Self::Keeps => Ok(html.to_owned()),
            Self::Fails => Err("the stand-in failed".into()),
        }
    }

    fn sanitize_feed(self, feed: FeedHtml) -> Result<FeedHtml, String> {
        let all = |values: Vec<String>| {
            let each = values.iter().map(|html| self.sanitize(html));
            each.collect::<Result<Vec<_>, _>>()
        };
        Ok(FeedHtml {
            text: all(feed.text)?,
            html: all(feed.html)?,
        })
    }
}

/// Markup, so that the stand-in finds it only in HTML that nothing has changed yet.
const UNSAFE: &str = "<i>unsafe</i>";
const SAFE: &str = "safe";

/// The two ways a saved Feed is refreshed.
#[derive(Clone, Copy, Debug)]
enum Refresh {
    One,
    All,
}

/// Refreshes the saved Feed, with `stand_in` in the place of DOMPurify.
async fn refresh(
    dir: &Path,
    writer: &LibraryWriter,
    way: Refresh,
    stand_in: StandIn,
) -> Result<(), String> {
    let sanitize = async |feed: FeedHtml| stand_in.sanitize_feed(feed);
    let client = reqwest::Client::new();
    let ids = FeedStateIds::default();
    match way {
        Refresh::One => {
            refresh_saved_feed(&client, dir, writer, FEED, &ids, 10, 1 << 20, &sanitize)
                .await
                .map(drop)
                .map_err(|error| error.to_string())
        }
        Refresh::All => {
            let none = HashSet::new();
            refresh_all_feeds(&client, dir, writer, &ids, &none, 10, 1 << 20, &sanitize)
                .await
                .into_iter()
                .try_for_each(|(_, _, result)| result.map(drop))
                .map_err(|error| error.to_string())
        }
    }
}

const FEED: &str = "feed";

/// Serves `bodies` in order, one for each request, and saves a Feed that fetches them.
fn save_feed(dir: &Path, bodies: Vec<String>) -> LibraryWriter {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for body in bodies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut head = Vec::new();
            let mut buffer = [0u8; 1024];
            while !head.windows(4).any(|window| window == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => head.extend_from_slice(&buffer[..count]),
                }
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let path = library::feed_path(dir, FEED);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        format!(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>{FEED}</id><title></title><updated>1970-01-01T00:00:00Z</updated><link rel="self" href="http://127.0.0.1:{port}/"/></feed>"#
        ),
    )
    .unwrap();
    LibraryWriter::start(
        LibraryLocation::local(dir),
        library::acquire_lock(&LibraryLocation::local(dir)).unwrap(),
    )
}

fn saved_feed(dir: &Path) -> atom_syndication::Feed {
    let raw = std::fs::read_to_string(library::feed_path(dir, FEED)).unwrap();
    raw.parse().unwrap()
}

fn article_path(dir: &Path, url: &str) -> PathBuf {
    library::entry_path(dir, &crate::util::url_hash12(url))
}

/// Every Feed and article file in the library, by path.
fn files(dir: &Path) -> HashMap<PathBuf, String> {
    let mut found = HashMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for item in std::fs::read_dir(folder).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|kind| kind == "md" || kind == "atom")
            {
                found.insert(path.clone(), std::fs::read_to_string(path).unwrap());
            }
        }
    }
    found
}

/// An Atom Feed whose every HTML value holds [`UNSAFE`], with one article for each name.
fn atom(articles: &[&str]) -> String {
    let html = "&lt;i&gt;unsafe&lt;/i&gt;";
    let entries: String = articles
        .iter()
        .map(|name| {
            format!(
                r#"<entry><id>urn:{name}</id><title type="html">Title {html}</title>
                <updated>2026-01-02T00:00:00Z</updated>
                <link rel="alternate" href="https://example.test/{name}?a=1&amp;copy=2"/>
                <author><name>Author {html}</name></author>
                <summary type="html">&lt;p&gt;Summary {html}&lt;/p&gt;</summary>
                <content type="html">&lt;p&gt;Content {html}&lt;/p&gt;</content></entry>"#
            )
        })
        .collect();
    format!(
        r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>publisher</id>
        <title type="html">Name {html}</title>
        <subtitle type="html">&lt;p&gt;Description {html}&lt;/p&gt;</subtitle>
        <updated>2026-01-02T00:00:00Z</updated>{entries}</feed>"#
    )
}

#[tokio::test]
async fn everything_a_feed_sends_as_html_is_sanitized_before_it_is_saved() {
    for way in [Refresh::One, Refresh::All] {
        let library = tempfile::tempdir().unwrap();
        let dir = library.path();
        let writer = save_feed(dir, vec![atom(&["article"])]);
        refresh(dir, &writer, way, StandIn::Replaces).await.unwrap();
        writer.shutdown().await;

        let feed = saved_feed(dir);
        let entry = &feed.entries()[0];
        let raw =
            std::fs::read_to_string(article_path(dir, "https://example.test/article?a=1&copy=2"))
                .unwrap();
        let article = crate::md::parse_document(&raw).unwrap().0;
        let saved = [
            feed.title().value.as_str(),
            &feed.subtitle().unwrap().value,
            &entry.title().value,
            entry.authors()[0].name(),
            &entry.summary().unwrap().value,
            entry.content().unwrap().value().unwrap(),
            &article.title,
            article.summary.as_deref().unwrap(),
        ];
        assert_eq!(
            saved,
            [
                "Name safe",
                "Description safe",
                "Title safe",
                "Author safe",
                "<p>Summary safe</p>",
                "<p>Content safe</p>",
                "Title safe",
                "<p>Summary safe</p>",
            ],
            "{way:?}"
        );
    }
}

#[tokio::test]
async fn an_rss_author_is_sanitized_before_it_is_saved() {
    let library = tempfile::tempdir().unwrap();
    let dir = library.path();
    let rss = r#"<rss version="2.0"><channel><title>Feed</title><link>https://example.test/</link>
        <item><title>Article</title><guid>a</guid><link>https://example.test/a</link>
        <author>jane@example.test (Jane &lt;i&gt;unsafe&lt;/i&gt;)</author></item></channel></rss>"#;
    let writer = save_feed(dir, vec![rss.into()]);
    refresh(dir, &writer, Refresh::One, StandIn::Replaces)
        .await
        .unwrap();
    writer.shutdown().await;

    let names = crate::atom::entry_author_names(
        &saved_feed(dir),
        &crate::util::url_hash12("https://example.test/a"),
    );
    assert_eq!(names.unwrap(), ["Jane safe"]);
}

#[tokio::test]
async fn a_refresh_whose_sanitizing_fails_saves_nothing() {
    for way in [Refresh::One, Refresh::All] {
        let library = tempfile::tempdir().unwrap();
        let dir = library.path();
        let writer = save_feed(dir, vec![atom(&["first"]), atom(&["first", "second"])]);
        refresh(dir, &writer, way, StandIn::Replaces).await.unwrap();
        let before = files(dir);
        assert_eq!(before.len(), 2, "the Feed and its article");

        let result = refresh(dir, &writer, way, StandIn::Fails).await;
        writer.shutdown().await;

        assert!(result.is_err(), "{way:?}: the refresh must fail");
        assert_eq!(files(dir), before, "{way:?}");
    }
}

#[tokio::test]
async fn refreshing_twice_adds_no_article_twice() {
    for way in [Refresh::One, Refresh::All] {
        let library = tempfile::tempdir().unwrap();
        let dir = library.path();
        let body = atom(&["first", "second"]);
        let writer = save_feed(dir, vec![body.clone(), body]);
        for _ in 0..2 {
            refresh(dir, &writer, way, StandIn::Replaces).await.unwrap();
            let feed = saved_feed(dir);
            let mut saved: Vec<_> = feed
                .entries()
                .iter()
                .map(|entry| (entry.id(), entry.links()[0].href()))
                .collect();
            saved.sort_unstable();
            // Identifiers and links are saved as the Feed sent them.
            assert_eq!(
                saved,
                [
                    ("urn:first", "https://example.test/first?a=1&copy=2"),
                    ("urn:second", "https://example.test/second?a=1&copy=2"),
                ],
                "{way:?}"
            );
            assert_eq!(files(dir).len(), 3, "{way:?}: the Feed and two articles");
        }
        writer.shutdown().await;
    }
}

#[tokio::test]
async fn a_refresh_after_the_upgrade_adds_no_article_twice() {
    let library = tempfile::tempdir().unwrap();
    let dir = library.path();
    let body = atom(&["first", "second"]);
    let writer = save_feed(dir, vec![body.clone(), body]);
    // Before capture sanitized a Feed, it was saved as the publisher sent it.
    refresh(dir, &writer, Refresh::One, StandIn::Keeps)
        .await
        .unwrap();
    writer.shutdown().await;
    std::fs::create_dir_all(library::metadata_dir(dir)).unwrap();
    std::fs::write(
        library::metadata_dir(dir).join("library.yaml"),
        "format_version: \"0.36\"\n",
    )
    .unwrap();
    let paths = |files: HashMap<PathBuf, String>| files.into_keys().collect::<HashSet<_>>();
    let before = paths(files(dir));
    let articles = |feed: atom_syndication::Feed| -> Vec<_> {
        let entries = feed.entries().iter();
        entries
            .map(|entry| (entry.id().to_owned(), entry.links().to_vec()))
            .collect()
    };
    let saved = articles(saved_feed(dir));
    assert_eq!(saved.len(), 2);

    let lock = library::acquire_lock(&LibraryLocation::local(dir)).unwrap();
    let target = library::LibraryVersion::new(0, 37);
    let sanitize = async |feed: FeedHtml| StandIn::Replaces.sanitize_feed(feed);
    let report = library::upgrade_library(
        &LibraryLocation::local(dir),
        &lock,
        target,
        &sanitize,
        |_| {},
    )
    .await;
    assert!(report.errors.is_empty(), "{report:?}");
    let content = |feed: atom_syndication::Feed| {
        let content = feed.entries()[0].content().unwrap();
        content.value().unwrap().to_owned()
    };
    assert_eq!(content(saved_feed(dir)), "<p>Content safe</p>");

    let writer = LibraryWriter::start(LibraryLocation::local(dir), lock);
    refresh(dir, &writer, Refresh::One, StandIn::Replaces)
        .await
        .unwrap();
    writer.shutdown().await;
    assert_eq!(articles(saved_feed(dir)), saved);
    assert_eq!(paths(files(dir)), before);
}
