use std::path::Path;

use chrono::DateTime;
use scraper::{ElementRef, Html, Selector};
use thiserror::Error;

use crate::{
    library_writer::{BookmarkOutcome, LibraryWriter, Tier as WriteTier},
    types::Entry,
    util::{is_web_url, normalize_url, url_hash12},
};

#[derive(Debug, Error)]
pub enum BookmarksError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
}

impl BookmarksError {
    /// Stable code the UI matches on — mirrored in `src/platform/errors.ts`.
    pub fn code(&self) -> &'static str {
        match self {
            BookmarksError::Io(_) => "bookmark:io",
            BookmarksError::InvalidUrl(_) => "bookmark:invalid-url",
        }
    }

    /// User-safe message. Full detail stays in `Display`.
    pub fn user_message(&self) -> &'static str {
        match self {
            BookmarksError::Io(_) => "Couldn't read or write bookmark data.",
            BookmarksError::InvalidUrl(_) => "This bookmark's address is invalid.",
        }
    }
}

// ── Serialisation helpers ─────────────────────────────────────────────────────

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn rfc3339_to_unix(s: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.timestamp())
}

fn unix_to_rfc3339(ts: i64) -> String {
    DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default()
}

// ── Render ────────────────────────────────────────────────────────────────────

fn render(entries: &[Entry]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <!-- This is an automatically generated file.\n\
              It will be read and overwritten.\n\
              DO NOT EDIT! -->\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Bookmarks</TITLE>\n\
         <H1>Bookmarks</H1>\n\
         <DL><p>\n",
    );

    for e in entries {
        let add_date = rfc3339_to_unix(&e.created_at).unwrap_or(0);
        let mut attrs = format!("HREF=\"{}\" ADD_DATE=\"{add_date}\"", escape_html(&e.url));

        if let Some(color) = &e.color {
            attrs.push_str(&format!(" COLOR=\"{}\"", escape_html(color)));
        }

        if let Some(ts) = e.published_at.as_deref().and_then(rfc3339_to_unix) {
            attrs.push_str(&format!(" PUBLISHED_AT=\"{ts}\""));
        }

        if let Some(ts) = e.updated_at.as_deref().and_then(rfc3339_to_unix) {
            attrs.push_str(&format!(" LAST_MODIFIED=\"{ts}\""));
        }

        out.push_str(&format!(
            "    <DT><A {attrs}>{}</A>\n",
            escape_html(&e.title)
        ));

        if let Some(ref desc) = e.summary {
            out.push_str(&format!("    <DD>{}\n", escape_html(desc)));
        }
    }

    out.push_str("</DL><p>\n");
    out
}

// ── Parse ─────────────────────────────────────────────────────────────────────

fn parse(html: &str) -> Vec<Entry> {
    let doc = Html::parse_document(html);
    let a_sel = Selector::parse("dl dt a").unwrap();
    let mut entries = Vec::new();

    for a in doc.select(&a_sel) {
        let href = match a.value().attr("href") {
            Some(h) => h,
            None => continue,
        };

        let normalized = match normalize_url(href) {
            Ok(n) if is_web_url(&n) => n,
            _ => continue,
        };

        let title = a.text().collect::<String>();

        let created_at = a
            .value()
            .attr("add_date")
            .and_then(|s| s.parse::<i64>().ok())
            .map(unix_to_rfc3339)
            .unwrap_or_default();

        let published_at = a
            .value()
            .attr("published_at")
            .and_then(|s| s.parse::<i64>().ok())
            .map(unix_to_rfc3339);

        let updated_at = a
            .value()
            .attr("last_modified")
            .and_then(|s| s.parse::<i64>().ok())
            .map(unix_to_rfc3339);

        // Description: the <DD> immediately following the parent <DT>
        let summary = (|| -> Option<String> {
            let dt_node = a.parent()?;
            let mut next = dt_node.next_sibling();

            while let Some(node) = next {
                if let Some(elem) = ElementRef::wrap(node) {
                    if elem.value().name() == "dd" {
                        let text = elem.text().collect::<String>().trim().to_string();
                        return if text.is_empty() { None } else { Some(text) };
                    }

                    return None; // Hit the next <DT> or other element — stop.
                }
                next = node.next_sibling(); // Skip text/comment nodes.
            }

            None
        })();

        entries.push(Entry {
            resource_reference: Default::default(),
            tag_ids: Default::default(),
            is_trashed: false,
            has_annotations: None,
            tags: crate::domain::TagValues::Unknown,
            id: url_hash12(&normalized),
            url: normalized,
            title,
            created_at,
            published_at,
            updated_at,
            summary,
            is_unread: false,
            is_pinned: false,
            color: a
                .value()
                .attr("color")
                .filter(|color| crate::domain::COLOR_NAMES.contains(color))
                .map(str::to_owned),
        });
    }
    entries
}

// ── Public API ────────────────────────────────────────────────────────────────

pub struct BookmarkImportResult {
    /// [`Entry`] values for Entries newly created by the import, so the caller can enqueue their
    /// indexing without re-reading the files.
    pub added: Vec<Entry>,
    /// Entries that already existed, carrying their committed color for cache updates.
    pub updated: Vec<Entry>,
    /// URLs that could not be processed.
    pub failed: Vec<String>,
}

/// Parses `html` as a Netscape bookmark file and creates or updates Entries.
///
/// For each URL:
/// - If an Entry already exists: apply the supplied palette color, otherwise use Blue.
/// - Otherwise: atomically create a read Entry with its supplied color or Blue.
///
/// Duplicate URLs within the file are skipped after the first occurrence.
/// The caller is responsible for queuing embed messages for the returned ids.
pub async fn import_bookmarks(
    writer: &LibraryWriter,
    html: &str,
) -> Result<BookmarkImportResult, BookmarksError> {
    let parsed = parse(html);
    let mut seen = std::collections::HashSet::new();
    let mut added: Vec<Entry> = Vec::new();
    let mut updated: Vec<Entry> = Vec::new();
    let mut failed: Vec<String> = Vec::new();

    // Bookmarks are user-authored intent (not re-derivable), so imports write on the
    // Interactive tier — the shutdown drain must not drop them. The existing-vs-new
    // decision lives INSIDE the entry lane (one `bookmark_entry` op), so a concurrent
    // create of the same URL can never cause the bookmark color to be silently dropped.
    for entry in parsed {
        if !seen.insert(entry.url.clone()) {
            continue;
        }

        match writer
            .bookmark_entry(
                WriteTier::Interactive,
                entry.url.clone(),
                entry.title,
                entry.created_at,
                entry.published_at,
                entry.updated_at,
                entry.summary,
                entry.color,
            )
            .await
        {
            Ok(BookmarkOutcome::Added(article)) => added.push(*article),
            Ok(BookmarkOutcome::Updated(id)) => updated.push(id),
            Err(error) => {
                log::warn!("import_bookmarks: failed entry: {}", error.code());
                failed.push(entry.url);
            }
        }
    }

    Ok(BookmarkImportResult {
        added,
        updated,
        failed,
    })
}

/// Exports all bookmarked entries as a Netscape bookmark file to `dest_path`.
pub async fn export_bookmarks(library_dir: &Path, dest_path: &Path) -> Result<(), BookmarksError> {
    export_bookmarks_with_writer(library_dir, dest_path, None).await
}

pub async fn export_bookmarks_with_writer(
    library_dir: &Path,
    dest_path: &Path,
    writer: Option<&LibraryWriter>,
) -> Result<(), BookmarksError> {
    let mut entries: Vec<Entry> = Vec::new();

    super::walk::for_each_entry(library_dir, |(entry, _)| entries.push(entry), writer).await;

    entries.retain(|e| e.color.is_some());

    tokio::fs::write(dest_path, render(&entries).as_bytes()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_failed_import_logs_the_failure_without_naming_the_bookmark() {
        crate::test_log::record();
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::library::acquire_lock(dir.path()).unwrap();
        let writer = LibraryWriter::start(dir.path().to_owned(), lock);
        // A file in place of the folder makes the write fail.
        let folder = crate::library::entry_path(dir.path(), "0123456789ab");
        std::fs::write(folder.parent().unwrap(), "").unwrap();
        let url = "https://example.org/private-bookmark";
        let html = format!("<DL><DT><A HREF='{url}'>Private title</A></DL>");
        let result = import_bookmarks(&writer, &html).await.unwrap();
        // The user can still be told which bookmark failed.
        assert_eq!(result.failed, [url]);
        let warnings = crate::test_log::warnings(module_path!().trim_end_matches("::tests"));
        assert!(
            warnings
                .iter()
                .any(|line| line.starts_with("import_bookmarks: failed entry: entry:")),
            "{warnings:?}"
        );
        assert!(
            warnings
                .iter()
                .all(|line| !line.to_lowercase().contains("private")),
            "{warnings:?}"
        );
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn skips_addresses_that_are_not_web_pages() {
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::library::acquire_lock(dir.path()).unwrap();
        let writer = LibraryWriter::start(dir.path().to_owned(), lock);
        let result = import_bookmarks(
            &writer,
            "<DL>
             <DT><A HREF='javascript:void(0)'>Bookmarklet</A>
             <DT><A HREF='http://example.org/page'>Page</A>
             <DT><A HREF='file:///private/notes.html'>Local file</A>
             <DT><A HREF='not an address'>Malformed</A>
             </DL>",
        )
        .await
        .unwrap();
        assert!(result.failed.is_empty());
        assert!(result.updated.is_empty());
        assert_eq!(result.added.len(), 1);
        assert_eq!(result.added[0].url, "https://example.org/page");
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn imports_fallback_and_export_all_marked_articles() {
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::library::acquire_lock(dir.path()).unwrap();
        let writer = LibraryWriter::start(dir.path().to_owned(), lock);
        let html = "<DL><DT><A HREF='https://example.org/blue'>Blue fallback</A><DT><A HREF='https://example.org/green' COLOR='green'>Green</A></DL>";
        let result = import_bookmarks(&writer, html).await.unwrap();
        assert_eq!(result.added.len(), 2);
        let colors: Vec<_> = result
            .added
            .iter()
            .map(|entry| entry.color.as_deref().unwrap())
            .collect();
        assert_eq!(colors, ["blue", "green"]);
        let exported = dir.path().join("bookmarks.html");
        export_bookmarks(dir.path(), &exported).await.unwrap();
        let html = tokio::fs::read_to_string(exported).await.unwrap();
        assert_eq!(parse(&html).len(), 2);
        assert!(html.contains("COLOR=\"green\""));
        // A colorless import uses the specified Blue fallback for existing Entries too.
        let result = import_bookmarks(
            &writer,
            "<DL><DT><A HREF='https://example.org/green'>Again</A></DL>",
        )
        .await
        .unwrap();
        assert_eq!(result.updated[0].color.as_deref(), Some("blue"));
        writer.shutdown().await;
    }

    #[tokio::test]
    async fn imports_first_normalized_url_and_preserves_existing_article() {
        use super::super::articles::read_article;

        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.org/existing";
        let id = crate::util::url_hash12(url);
        let path = crate::library::entry_path(dir.path(), &id);
        let original = format!(
            "---\nid: {id}\nsource: {url}\ntitle: Original title\nannotations: [{{id: note, text: [passage], occurrence: [0], color: blue, reference: {id}, created_at: '2026-01-01'}}]\n---\n\nAn annotated passage.\n"
        );
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, original).unwrap();
        let before = read_article(dir.path(), &id).await.unwrap();
        assert_eq!(before.annotations.len(), 1);
        let lock = crate::library::acquire_lock(dir.path()).unwrap();
        let writer = LibraryWriter::start(dir.path().to_owned(), lock);

        let result = import_bookmarks(
            &writer,
            "<DL>
             <DT><A HREF='https://example.org/new#first'>First title</A>
             <DT><A HREF='https://example.org/new' COLOR='green'>Second title</A>
             <DT><A HREF='https://example.org/existing' COLOR='green'>Replacement title</A>
             </DL>",
        )
        .await
        .unwrap();
        assert!(result.failed.is_empty());
        assert_eq!(result.added.len(), 1);
        assert_eq!(result.added[0].title, "First title");
        assert_eq!(result.added[0].color.as_deref(), Some("blue"));
        assert_eq!(result.updated.len(), 1);
        assert_eq!(result.updated[0].id, id);
        assert_eq!(result.updated[0].color.as_deref(), Some("green"));
        let saved = read_article(dir.path(), &id).await.unwrap();
        assert_eq!(saved.meta.color.as_deref(), Some("green"));
        assert_eq!(saved.meta.title, before.meta.title);
        assert_eq!(saved.content, before.content);
        assert_eq!(
            serde_json::to_value(saved.annotations).unwrap(),
            serde_json::to_value(before.annotations).unwrap()
        );
        let added = read_article(dir.path(), &result.added[0].id).await.unwrap();
        assert_eq!(added.meta.title, "First title");
        assert_eq!(added.meta.color.as_deref(), Some("blue"));
        writer.shutdown().await;
    }
}
