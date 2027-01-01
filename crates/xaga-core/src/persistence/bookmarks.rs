use std::{collections::HashMap, path::Path};

use chrono::DateTime;
use scraper::{ElementRef, Html, Selector};
use thiserror::Error;

use crate::{
    domain::TagValues,
    fs::WalkOutcome,
    html_text::{escape_html, html_to_text},
    library_writer::{BookmarkOutcome, LibraryWriter, Tier as WriteTier},
    saved::entry_is_saved,
    tags::{EntryTagChange, Tag, Tags, TagsError},
    types::Entry,
    util::{is_web_url, normalize_url, url_hash12},
};

#[derive(Debug, Error)]
pub enum BookmarksError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
    #[error(transparent)]
    Tags(#[from] TagsError),
    #[error("no article has the exported tag")]
    NoTaggedArticles,
    #[error("no article is Saved")]
    NoSavedArticles,
    #[error("some article files could not be read for the export")]
    ExportIncomplete,
}

impl BookmarksError {
    // Stable code the UI matches on — generated into the UI's `ERROR_CODE`.
    crate::error_codes! {
        pub,
        from { Tags: TagsError }
        BookmarksError::Io(_) => "bookmark:io",
        BookmarksError::InvalidUrl(_) => "bookmark:invalid-url",
        BookmarksError::NoTaggedArticles => "bookmark:no-tagged-articles",
        BookmarksError::NoSavedArticles => "bookmark:no-saved-articles",
        BookmarksError::ExportIncomplete => "bookmark:export-incomplete",
    }

    /// User-safe message. Full detail stays in `Display`.
    pub(crate) fn user_message(&self) -> &'static str {
        match self {
            BookmarksError::Io(_) => "Couldn't read or write bookmark data.",
            BookmarksError::InvalidUrl(_) => "This bookmark's address is invalid.",
            BookmarksError::Tags(error) => error.user_message(),
            BookmarksError::NoTaggedArticles => {
                "No articles have this tag, so no file was saved. Annotations with the tag can’t be exported."
            }
            BookmarksError::NoSavedArticles => {
                "No articles are Saved, so no file was saved. An article is Saved when it has a bookmark, tag, comment, or annotation."
            }
            BookmarksError::ExportIncomplete => {
                "The file was saved, but Xaga couldn’t read some articles. Any of them that belong in the file are missing from it."
            }
        }
    }
}

// ── Serialisation helpers ─────────────────────────────────────────────────────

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

/// Separates tag names in `TAGS`. As in Firefox, nothing escapes one inside a name.
const TAG_SEPARATOR: &str = ",";

struct Bookmark {
    entry: Entry,
    /// The `ADD_DATE` attribute, which is omitted when the date is unknown.
    added_at: Option<i64>,
    /// Names for the `TAGS` attribute, which is omitted when there are none.
    tags: Vec<String>,
}

fn render(bookmarks: &[Bookmark]) -> String {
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

    for Bookmark {
        entry: e,
        added_at,
        tags,
    } in bookmarks
    {
        let mut attrs = format!("HREF=\"{}\"", escape_html(&e.url));

        if let Some(ts) = added_at {
            attrs.push_str(&format!(" ADD_DATE=\"{ts}\""));
        }

        if let Some(color) = &e.color {
            attrs.push_str(&format!(" COLOR=\"{}\"", escape_html(color)));
        }

        if let Some(ts) = e.published_at.as_deref().and_then(rfc3339_to_unix) {
            attrs.push_str(&format!(" PUBLISHED_AT=\"{ts}\""));
        }

        if let Some(ts) = e.updated_at.as_deref().and_then(rfc3339_to_unix) {
            attrs.push_str(&format!(" LAST_MODIFIED=\"{ts}\""));
        }

        if !tags.is_empty() {
            let names: Vec<String> = tags.iter().map(|name| html_to_text(name)).collect();
            let tags = escape_html(&names.join(TAG_SEPARATOR));
            attrs.push_str(&format!(" TAGS=\"{tags}\""));
        }

        out.push_str(&format!(
            "    <DT><A {attrs}>{}</A>\n",
            escape_html(&e.title_text())
        ));

        if let Some(desc) = e.summary.as_deref().map(html_to_text)
            && !desc.is_empty()
        {
            out.push_str(&format!("    <DD>{}\n", escape_html(&desc)));
        }
    }

    out.push_str("</DL><p>\n");
    out
}

// ── Parse ─────────────────────────────────────────────────────────────────────

fn parse(html: &str) -> Vec<Bookmark> {
    let doc = Html::parse_document(html);
    let a_sel = Selector::parse("dl dt a").unwrap();
    let mut bookmarks = Vec::new();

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
                        return (!text.is_empty()).then(|| escape_html(&text));
                    }

                    return None; // Hit the next <DT> or other element — stop.
                }
                next = node.next_sibling(); // Skip text/comment nodes.
            }

            None
        })();

        let tags = a
            .value()
            .attr("tags")
            .unwrap_or_default()
            .split(TAG_SEPARATOR)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(escape_html)
            .collect();

        let entry = Entry {
            resource_reference: Default::default(),
            imported_at: Default::default(),
            tag_ids: Default::default(),
            is_trashed: false,
            has_comment: Default::default(),
            has_annotations: Default::default(),
            tags: TagValues::Unknown,
            id: url_hash12(&normalized),
            url: normalized,
            title,
            created_at,
            published_at,
            updated_at,
            summary,
            is_unread: false,
            is_favorite: false,
            color: a
                .value()
                .attr("color")
                .filter(|color| crate::domain::COLOR_NAMES.contains(color))
                .map(str::to_owned),
        };
        bookmarks.push(Bookmark {
            added_at: rfc3339_to_unix(&entry.created_at),
            entry,
            tags,
        });
    }
    bookmarks
}

// ── Public API ────────────────────────────────────────────────────────────────

pub struct BookmarkImportResult {
    /// [`Entry`] values for Entries newly created by the import, so the caller can enqueue their
    /// indexing without re-reading the files.
    pub added: Vec<Entry>,
    /// Entries that already existed, carrying their committed state for cache updates.
    pub updated: Vec<Entry>,
    /// Tags that the `updated` Entries gained.
    pub tag_changes: Vec<EntryTagChange>,
    /// Tags that the import created.
    pub created_tags: Vec<Tag>,
    /// URLs that could not be processed.
    pub failed: Vec<String>,
}

/// Parses `html` as a Netscape bookmark file and creates or updates Entries.
///
/// For each URL:
/// - If an Entry already exists: apply the supplied palette color, if any, and add the tags.
/// - Otherwise: atomically create a read Entry with its supplied color and tags.
///
/// Every Entry records the time of this import, which is the same for the whole file.
///
/// Each tag name selects the Tag that has it, or creates one. An Entry whose tags cannot
/// be saved is reported as failed and is not changed.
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
    let mut tag_changes: Vec<EntryTagChange> = Vec::new();
    let mut created_tags: Vec<Tag> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    // Tag IDs by name, so each name is looked up in the registry once.
    let mut known_tags: HashMap<String, String> = HashMap::new();
    let imported_at = chrono::Utc::now().to_rfc3339();

    // Bookmarks are user-authored intent (not re-derivable), so imports write on the
    // Interactive tier — the shutdown drain must not drop them. The existing-vs-new
    // decision lives INSIDE the entry lane (one `bookmark_entry` op), so a concurrent
    // create of the same URL can never cause the bookmark color to be silently dropped.
    for Bookmark { entry, tags, .. } in parsed {
        if !seen.insert(entry.url.clone()) {
            continue;
        }

        let tag_ids = match tag_ids(writer, tags, &mut known_tags, &mut created_tags).await {
            Ok(ids) => ids,
            Err(error) => {
                log::warn!("import_bookmarks: failed tags: {}", error.code());
                failed.push(entry.url);
                continue;
            }
        };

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
                tag_ids,
                imported_at.clone(),
            )
            .await
        {
            Ok(BookmarkOutcome::Added(article)) => added.push(*article),
            Ok(BookmarkOutcome::Updated(entry, changes)) => {
                updated.push(*entry);
                tag_changes.extend(changes);
            }
            Err(error) => {
                log::warn!("import_bookmarks: failed entry: {}", error.code());
                failed.push(entry.url);
            }
        }
    }

    Ok(BookmarkImportResult {
        added,
        updated,
        tag_changes,
        created_tags,
        failed,
    })
}

/// The IDs of the Tags with these names. Creates the Tags that do not exist yet.
async fn tag_ids(
    writer: &LibraryWriter,
    names: Vec<String>,
    known: &mut HashMap<String, String>,
    created: &mut Vec<Tag>,
) -> Result<Vec<String>, crate::library_writer::WriterError> {
    let mut ids = Vec::with_capacity(names.len());
    for name in names {
        if let Some(id) = known.get(&name) {
            ids.push(id.clone());
            continue;
        }
        let result = writer.create_tag(name.clone()).await?;
        ids.push(result.tag.id.clone());
        known.insert(name, result.tag.id.clone());
        if result.created {
            created.push(result.tag);
        }
    }
    Ok(ids)
}

/// The articles and stored PDFs that an export includes. Those in Trash never are.
pub enum ExportedArticles {
    /// Every Saved article, as `crate::saved::entry_is_saved` defines it.
    Saved,
    /// Every article that has the Tag with this ID directly.
    Tagged(String),
}

/// Exports `articles` to `dest_path`, each with all of its tags. Reads the saved files, so
/// the result does not depend on the index.
///
/// Writes no file when there is no article to export. When some files cannot be read,
/// writes the others and returns [`BookmarksError::ExportIncomplete`].
pub async fn export_articles(
    library_dir: &Path,
    articles: &ExportedArticles,
    dest_path: &Path,
    writer: Option<&LibraryWriter>,
) -> Result<(), BookmarksError> {
    let registry = Tags::read(library_dir).await?;
    let before = registry.resolver();
    let selected = match articles {
        ExportedArticles::Saved => None,
        ExportedArticles::Tagged(id) => Some(
            registry
                .snapshot()
                .selected(id)
                .ok_or_else(|| TagsError::Invalid("unknown tag ID".into()))?
                .id
                .clone(),
        ),
    };

    let mut entries: Vec<Entry> = Vec::new();
    let mut complete = true;
    let outcome = super::walk::for_each_entry(
        library_dir,
        |(entry, _)| {
            let Some(selected) = &selected else {
                if entry_is_saved(&entry) {
                    entries.push(entry);
                }
                return;
            };
            // The walk leaves the IDs unknown when it cannot read the registry.
            let TagValues::Known(ids) = &entry.tag_ids else {
                complete = false;
                return;
            };
            // A rename or merge can retire a name after the walk reads it from the file and
            // before the walk looks it up, so names also count as they did at the start.
            let labels = entry.tags.as_deref().unwrap_or_default();
            if ids.contains(selected)
                || labels
                    .iter()
                    .any(|label| before.lookup(label) == Some(Some(selected)))
            {
                entries.push(entry);
            }
        },
        writer,
    )
    .await;
    complete &= outcome == WalkOutcome::Enumerated;

    let registry = Tags::read(library_dir).await?;
    let after = registry.resolver();
    let snapshot = registry.snapshot();
    let names: HashMap<&str, &str> = snapshot
        .tags
        .iter()
        .map(|tag| (tag.id.as_str(), tag.name.as_str()))
        .collect();
    let mut bookmarks: Vec<Bookmark> = Vec::with_capacity(entries.len());
    for mut entry in entries {
        let labels = entry.tags.as_deref().unwrap_or_default();
        // The file has the current name by the time a rename or merge retires the old one.
        if labels
            .iter()
            .any(|label| before.lookup(label).is_some() && after.lookup(label).is_none())
        {
            if let Ok(current) = super::entries::read_entry(library_dir, &entry.id).await {
                entry.tags = current.tags;
            }
        }
        let mut tags: Vec<String> = Vec::new();
        for label in entry.tags.as_deref().unwrap_or_default() {
            let name = match after.lookup(label) {
                // A file edited outside Xaga can hold a name that is not registered yet.
                None => label.trim(),
                Some(None) => continue,
                Some(Some(id)) => names.get(id).copied().unwrap_or(label),
            };
            if !tags.iter().any(|tag| tag == name) {
                tags.push(name.to_owned());
            }
        }
        bookmarks.push(Bookmark {
            added_at: rfc3339_to_unix(&entry.created_at),
            entry,
            tags,
        });
    }

    if bookmarks.is_empty() {
        return Err(if complete {
            match articles {
                ExportedArticles::Saved => BookmarksError::NoSavedArticles,
                ExportedArticles::Tagged(_) => BookmarksError::NoTaggedArticles,
            }
        } else {
            std::io::Error::other("article files could not be read").into()
        });
    }
    crate::fs::write_export(dest_path, render(&bookmarks).as_bytes()).await?;
    if complete {
        Ok(())
    } else {
        Err(BookmarksError::ExportIncomplete)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[tokio::test]
    async fn a_failed_import_logs_the_failure_without_naming_the_bookmark() {
        crate::test_log::record();
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(dir.path()), lock);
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
        let lock = crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(dir.path()), lock);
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
    async fn imports_only_the_colors_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let lock = crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(dir.path()), lock);
        let html = "<DL><DT><A HREF='https://example.org/plain'>Plain</A><DT><A HREF='https://example.org/green' COLOR='green'>Green</A></DL>";
        let result = import_bookmarks(&writer, html).await.unwrap();
        assert_eq!(result.added.len(), 2);
        let colors: Vec<_> = result
            .added
            .iter()
            .map(|entry| entry.color.as_deref())
            .collect();
        assert_eq!(colors, [None, Some("green")]);
        // A colorless import keeps the color of an existing Entry.
        let result = import_bookmarks(
            &writer,
            "<DL><DT><A HREF='https://example.org/green'>Again</A></DL>",
        )
        .await
        .unwrap();
        assert_eq!(result.updated[0].color.as_deref(), Some("green"));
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
        let lock = crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(dir.path()), lock);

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
        assert_eq!(result.added[0].color, None);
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
        assert_eq!(added.meta.color, None);
        writer.shutdown().await;
    }

    struct Library {
        dir: tempfile::TempDir,
        writer: LibraryWriter,
    }

    impl Library {
        fn open() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let lock = crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
            let writer = LibraryWriter::start(LibraryLocation::local(dir.path()), lock);
            Self { dir, writer }
        }

        async fn import(&self, html: &str) -> BookmarkImportResult {
            import_bookmarks(&self.writer, html).await.unwrap()
        }

        async fn tag_id(&self, name: &str) -> String {
            let tag = self.writer.create_tag(name.into()).await.unwrap();
            assert!(!tag.created, "{name:?} should exist");
            tag.tag.id
        }

        async fn export(&self, tag_id: &str) -> Result<String, BookmarksError> {
            self.export_articles(ExportedArticles::Tagged(tag_id.into()))
                .await
        }

        async fn export_articles(
            &self,
            articles: ExportedArticles,
        ) -> Result<String, BookmarksError> {
            let path = self.dir.path().join("export.html");
            let result = export_articles(self.dir.path(), &articles, &path, None).await;
            match result {
                Ok(()) => Ok(std::fs::read_to_string(path).unwrap()),
                Err(error) => Err(error),
            }
        }

        /// Exports while `change` runs after `files` articles were read and before their
        /// tags are looked up.
        async fn export_during(
            &self,
            tag_id: &str,
            files: u32,
            change: impl Future<Output = ()>,
        ) -> Result<String, BookmarksError> {
            use super::super::walk::{READ_PAUSE, ReadPause};
            let pause = std::sync::Arc::new(ReadPause {
                read: tokio::sync::Semaphore::new(0),
                resume: tokio::sync::Semaphore::new(0),
            });
            let export = READ_PAUSE.scope(pause.clone(), self.export(tag_id));
            let change = async {
                pause.read.acquire_many(files).await.unwrap().forget();
                change.await;
                pause.resume.add_permits(files as usize);
            };
            let both = async { tokio::join!(export, change).0 };
            tokio::time::timeout(std::time::Duration::from_secs(20), both)
                .await
                .unwrap()
        }

        /// Indexes the article with these Tags, which is how a rename or merge finds it.
        async fn index(&self, url: &str, tag_ids: &[&String]) -> crate::embeddings::EmbeddingsDb {
            let entry = self.entry(url).await;
            let db =
                crate::embeddings::EmbeddingsDb::open(&LibraryLocation::local(self.dir.path()))
                    .await
                    .unwrap();
            let ids = tag_ids.iter().map(|id| (*id).clone()).collect();
            let row = crate::embeddings::EmbeddingEntry::from_entry(&entry, "", None, ids);
            db.upsert(row).await.unwrap();
            db
        }

        /// Waits until no Tag is being renamed.
        async fn renames_end(&self) {
            let renamed = async {
                loop {
                    let tags = Tags::read(self.dir.path()).await.unwrap();
                    if tags.snapshot().renaming.is_empty() {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            };
            tokio::time::timeout(std::time::Duration::from_secs(20), renamed)
                .await
                .unwrap();
        }

        /// The saved Entry and the names of its tags.
        async fn entry(&self, url: &str) -> Entry {
            let id = url_hash12(&normalize_url(url).unwrap());
            super::super::entries::read_entry(self.dir.path(), &id)
                .await
                .unwrap()
        }

        async fn tag_names(&self) -> Vec<String> {
            let tags = Tags::read(self.dir.path()).await.unwrap().tags;
            tags.into_iter().map(|tag| tag.name).collect()
        }
    }

    fn known(names: &[&str]) -> TagValues {
        TagValues::Known(names.iter().map(|name| (*name).to_owned()).collect())
    }

    #[tokio::test]
    async fn tagged_articles_move_to_another_library() {
        let source = Library::open();
        source
            .import(
                "<DL>
                 <DT><A HREF='https://example.org/one' ADD_DATE='1700000000' PUBLISHED_AT='1600000000' LAST_MODIFIED='1650000000' TAGS='research,\"Quotes\" &amp; <more>,研究'>One</A>
                 <DD>First &lt;summary&gt; &amp;amp; more
                 <DT><A HREF='https://example.org/two' COLOR='green' TAGS='research'>Two</A>
                 <DT><A HREF='https://example.org/other' TAGS='other'>Other</A>
                 <DT><A HREF='https://example.org/untagged' COLOR='red'>Untagged</A>
                 <DT><A HREF='https://example.org/trashed' TAGS='research'>Trashed</A>
                 </DL>",
            )
            .await;
        let trashed = url_hash12("https://example.org/trashed");
        source.writer.move_article(trashed, true).await.unwrap();

        let html = source
            .export(&source.tag_id("Research").await)
            .await
            .unwrap();
        for absent in ["Other", "Untagged", "Trashed"] {
            assert!(!html.contains(absent), "{absent} in {html}");
        }

        let target = Library::open();
        let result = target.import(&html).await;
        assert!(result.failed.is_empty());
        assert_eq!(result.added.len(), 2);
        assert_eq!(
            target.tag_names().await.len(),
            3,
            "{:?}",
            target.tag_names().await
        );
        for url in ["https://example.org/one", "https://example.org/two"] {
            let (before, after) = (source.entry(url).await, target.entry(url).await);
            assert_eq!(after.tags, before.tags);
            assert_eq!(after.title, before.title);
            assert_eq!(after.summary, before.summary);
            assert_eq!(after.created_at, before.created_at);
            assert_eq!(after.published_at, before.published_at);
            assert_eq!(after.updated_at, before.updated_at);
            assert_eq!(after.color, before.color);
            assert!(!after.is_unread);
        }
        let one = target.entry("https://example.org/one").await;
        assert_eq!(
            one.tags,
            known(&["research", "&quot;Quotes&quot; &amp; &lt;more&gt;", "研究"])
        );
        assert_eq!(one.color, None);
        let summary = one.summary.unwrap();
        assert_eq!(summary, "First &lt;summary&gt; &amp;amp; more");
        assert_eq!(html_to_text(&summary), "First <summary> &amp; more");
        source.writer.shutdown().await;
        target.writer.shutdown().await;
    }

    #[tokio::test]
    async fn saved_articles_move_to_another_library() {
        let url = |name: &str| format!("https://example.org/{name}");
        let id = |name: &str| url_hash12(&url(name));
        let source = Library::open();
        source
            .import(
                "<DL><DT><A HREF='https://example.org/color' COLOR='green'>Color</A>
                 <DT><A HREF='https://example.org/tag' TAGS='research,later'>Tag</A>
                 <DT><A HREF='https://example.org/comment'>Comment</A>
                 <DT><A HREF='https://example.org/annotation'>Annotation</A>
                 <DT><A HREF='https://example.org/unsaved'>Unsaved</A>
                 <DT><A HREF='https://example.org/trashed' COLOR='red' TAGS='research'>Trashed</A>
                 </DL>",
            )
            .await;
        let writer = &source.writer;
        writer
            .set_article_comment(
                WriteTier::Interactive,
                id("comment"),
                Some("My comment".into()),
            )
            .await
            .unwrap();
        for annotation_id in ["0123456789ab", "0123456789ac"] {
            let annotation = crate::domain::Annotation {
                id: annotation_id.into(),
                title: "Passage".into(),
                reference: id("annotation"),
                text: vec!["Passage".into()],
                occurrence: vec![0],
                color: "yellow".into(),
                comment: Some("My annotation".into()),
                created_at: "2026-01-01T00:00:00Z".into(),
                tag_ids: Default::default(),
                tags: Vec::new(),
            };
            writer
                .add_annotation(WriteTier::Interactive, id("annotation"), annotation)
                .await
                .unwrap();
        }
        for (name, color) in [("paper.pdf", Some("blue")), ("unsaved.pdf", None)] {
            writer
                .save_pdf(url(name), Some(b"%PDF-valid".to_vec()))
                .await
                .unwrap();
            let color = color.map(str::to_owned);
            writer
                .set_entry_color(WriteTier::Interactive, id(name), color)
                .await
                .unwrap();
        }
        writer.move_article(id("trashed"), true).await.unwrap();

        let html = source
            .export_articles(ExportedArticles::Saved)
            .await
            .unwrap();
        let mut exported: Vec<_> = parse(&html).into_iter().map(|b| b.entry.url).collect();
        exported.sort();
        let expected = ["annotation", "color", "comment", "paper.pdf", "tag"];
        assert_eq!(exported, expected.map(url));
        for absent in ["My comment", "My annotation", "Passage"] {
            assert!(!html.contains(absent), "{absent} in {html}");
        }

        let target = Library::open();
        let result = target.import(&html).await;
        assert!(result.failed.is_empty());
        assert_eq!(result.added.len(), 5);
        let tag = target.entry(&url("tag")).await;
        assert_eq!(tag.tags, known(&["research", "later"]));
        let color = target.entry(&url("color")).await;
        assert_eq!(color.color.as_deref(), Some("green"));
        // A comment or annotation does not arrive, so it no longer makes the article Saved.
        let html = target
            .export_articles(ExportedArticles::Saved)
            .await
            .unwrap();
        let mut again: Vec<_> = parse(&html).into_iter().map(|b| b.entry.url).collect();
        again.sort();
        assert_eq!(again, ["color", "paper.pdf", "tag"].map(url));
        source.writer.shutdown().await;
        target.writer.shutdown().await;
    }

    #[tokio::test]
    async fn a_saved_export_reports_what_it_could_not_include() {
        let library = Library::open();
        let export = library.dir.path().join("export.html");
        let saved = async || library.export_articles(ExportedArticles::Saved).await;
        library
            .import("<DL><DT><A HREF='https://example.org/plain'>Plain</A></DL>")
            .await;
        assert!(matches!(
            saved().await,
            Err(BookmarksError::NoSavedArticles)
        ));
        assert!(!export.exists());

        let broken = crate::library::entry_path(library.dir.path(), "0123456789ab");
        std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
        std::fs::write(&broken, "---\ntitle: [unclosed\n---\n").unwrap();
        assert!(matches!(saved().await, Err(BookmarksError::Io(_))));
        assert!(!export.exists());

        library
            .import("<DL><DT><A HREF='https://example.org/a' COLOR='red'>Kept</A></DL>")
            .await;
        assert!(matches!(
            saved().await,
            Err(BookmarksError::ExportIncomplete)
        ));
        let html = std::fs::read_to_string(&export).unwrap();
        assert!(html.contains("Kept") && !html.contains("Plain"), "{html}");
        library.writer.shutdown().await;
    }

    #[tokio::test]
    async fn an_existing_article_gains_tags_and_keeps_everything_else() {
        let library = Library::open();
        let url = "https://example.org/existing";
        let id = url_hash12(url);
        let path = crate::library::entry_path(library.dir.path(), &id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            format!(
                "---\nid: {id}\nsource: {url}\ntitle: Original\nsummary: Mine\ncreated: '2026-01-01T00:00:00+00:00'\ncolor: red\nnote: My comment\nis_unread: true\ntags: [Research, Keep]\nannotations: [{{id: note, text: [passage], occurrence: [0], color: blue, reference: {id}, created_at: '2026-01-01'}}]\n---\n\nA passage.\n"
            ),
        )
        .unwrap();
        for name in ["Research", "Keep"] {
            library.writer.create_tag(name.into()).await.unwrap();
        }
        let html = "<DL><DT><A HREF='https://example.org/existing' ADD_DATE='1' TAGS=' RESEARCH ,, New,new'>Replacement</A><DD>Theirs</DL>";
        let result = library.import(html).await;
        assert!(result.added.is_empty() && result.failed.is_empty());
        assert_eq!(result.updated.len(), 1);
        let created: Vec<_> = result.created_tags.iter().map(|tag| &tag.name).collect();
        assert_eq!(created, ["New"]);
        assert_eq!(
            result
                .tag_changes
                .iter()
                .map(|change| (&change.entry_id, &change.tag_id, change.assigned))
                .collect::<Vec<_>>(),
            [(&id, &result.created_tags[0].id, true)]
        );

        let saved = super::super::articles::read_article(library.dir.path(), &id)
            .await
            .unwrap();
        assert_eq!(saved.meta.tags, known(&["Research", "Keep", "New"]));
        assert_eq!(saved.meta.title, "Original");
        assert_eq!(saved.meta.summary.as_deref(), Some("Mine"));
        assert_eq!(saved.meta.created_at, "2026-01-01T00:00:00+00:00");
        assert_eq!(saved.meta.color.as_deref(), Some("red"));
        assert!(saved.meta.is_unread);
        assert_eq!(saved.annotations.len(), 1);
        assert!(saved.content.contains("A passage."));
        let document = std::fs::read_to_string(&path).unwrap();
        assert!(document.contains("My comment"));

        let result = library.import(html).await;
        assert!(result.tag_changes.is_empty() && result.created_tags.is_empty());
        // Only the import date changes when the same file is imported again.
        let undated = |document: &str| -> Vec<String> {
            let lines = document
                .lines()
                .filter(|line| !line.starts_with("imported:"));
            lines.map(str::to_owned).collect()
        };
        let again = std::fs::read_to_string(&path).unwrap();
        assert_eq!(undated(&again), undated(&document));
        assert_ne!(again, document);
        library.writer.shutdown().await;
    }

    #[tokio::test]
    async fn a_bookmark_without_a_supported_color_gets_none() {
        let library = Library::open();
        library
            .import(
                "<DL>
                 <DT><A HREF='https://example.org/tagged' TAGS='a'>Tagged</A>
                 <DT><A HREF='https://example.org/both' TAGS='a' COLOR='green'>Both</A>
                 <DT><A HREF='https://example.org/neither'>Neither</A>
                 <DT><A HREF='https://example.org/blank' TAGS=' , '>Blank</A>
                 <DT><A HREF='https://example.org/other' COLOR='pink'>Other</A>
                 </DL>",
            )
            .await;
        for (page, color) in [
            ("tagged", None),
            ("both", Some("green")),
            ("neither", None),
            ("blank", None),
            ("other", None),
        ] {
            let entry = library.entry(&format!("https://example.org/{page}")).await;
            assert_eq!(entry.color.as_deref(), color, "{page}");
        }
        library.writer.shutdown().await;
    }

    #[tokio::test]
    async fn a_comma_in_a_tag_name_separates_tags_as_in_firefox() {
        let library = Library::open();
        let result = library
            .import("<DL><DT><A HREF='https://example.org/a' TAGS='paper'>A</A></DL>")
            .await;
        let tag = library
            .writer
            .create_tag("Smith, J".into())
            .await
            .unwrap()
            .tag
            .id;
        library
            .writer
            .set_entry_tag(result.added[0].id.clone(), tag.clone(), true)
            .await
            .unwrap();
        let html = library.export(&tag).await.unwrap();
        assert!(html.contains("TAGS=\"paper,Smith, J\""), "{html}");
        let target = Library::open();
        target.import(&html).await;
        assert_eq!(target.tag_names().await, ["paper", "Smith", "J"]);
        library.writer.shutdown().await;
        target.writer.shutdown().await;
    }

    #[tokio::test]
    async fn imports_a_file_exported_by_firefox() {
        let library = Library::open();
        // The layout and attributes that BookmarkHTMLUtils.sys.mjs writes.
        let result = library
            .import(
                r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<!-- This is an automatically generated file.
     It will be read and overwritten.
     DO NOT EDIT! -->
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>Bookmarks</TITLE>
<H1>Bookmarks Menu</H1>

<DL><p>
    <DT><H3 ADD_DATE="1700000000" LAST_MODIFIED="1700000001">Reading</H3>
    <DL><p>
        <DT><A HREF="https://example.org/a" ADD_DATE="1700000000" LAST_MODIFIED="1700000001" ICON_URI="https://example.org/favicon.ico" ICON="data:image/png;base64,AAAA" TAGS="research,to read">A &amp; B</A>
        <DT><A HREF="place:sort=8&amp;maxResults=10" ADD_DATE="1700000000">Most Visited</A>
    </DL><p>
    <HR>    <DT><A HREF="https://example.org/plain" ADD_DATE="1700000000">Plain</A>
</DL>
"#,
            )
            .await;
        assert!(result.failed.is_empty());
        assert_eq!(result.added.len(), 2);
        let entry = library.entry("https://example.org/a").await;
        assert_eq!(entry.title, "A &amp; B");
        assert_eq!(entry.tags, known(&["research", "to read"]));
        assert_eq!(entry.color, None);
        library.writer.shutdown().await;
    }

    #[tokio::test]
    async fn an_article_whose_tags_cannot_be_saved_fails_alone() {
        let library = Library::open();
        let deleting = library
            .writer
            .create_tag("Going".into())
            .await
            .unwrap()
            .tag
            .id;
        library.writer.delete_tag(deleting).await.unwrap();
        library
            .import("<DL><DT><A HREF='https://example.org/trashed' TAGS='a'>T</A></DL>")
            .await;
        let trashed = url_hash12("https://example.org/trashed");
        library.writer.move_article(trashed, true).await.unwrap();
        let result = library
            .import(
                "<DL>
                 <DT><A HREF='https://example.org/refused' TAGS='a,going'>Refused</A>
                 <DT><A HREF='https://example.org/trashed' TAGS='a'>Trashed</A>
                 <DT><A HREF='https://example.org/kept' TAGS='a'>Kept</A>
                 </DL>",
            )
            .await;
        assert_eq!(
            result.failed,
            ["https://example.org/refused", "https://example.org/trashed"]
        );
        assert_eq!(result.added.len(), 1);
        assert_eq!(result.added[0].url, "https://example.org/kept");
        library.writer.shutdown().await;
    }

    #[tokio::test]
    async fn an_export_uses_current_tag_names_and_leaves_out_deleted_tags() {
        let library = Library::open();
        library
            .import("<DL><DT><A HREF='https://example.org/a' TAGS='old,gone,Unlisted'>A</A></DL>")
            .await;
        let id = library.tag_id("old").await;
        library.index("https://example.org/a", &[&id]).await;
        // Hold the rename before it changes any file.
        let permits = library.writer.rename_permits.clone();
        let held = permits
            .acquire_many_owned(library.writer.rename_permits.available_permits() as u32)
            .await
            .unwrap();
        library
            .writer
            .rename_tag(id.clone(), "New".into())
            .await
            .unwrap();
        let gone = library.tag_id("gone").await;
        library.writer.delete_tag(gone.clone()).await.unwrap();
        let labels = async || library.entry("https://example.org/a").await.tags;
        assert!(
            labels()
                .await
                .as_deref()
                .unwrap()
                .contains(&"old".to_owned())
        );
        let html = library.export(&id).await.unwrap();
        assert!(html.contains("TAGS=\"New,Unlisted\""), "{html}");

        drop(held);
        library.renames_end().await;
        assert!(
            labels()
                .await
                .as_deref()
                .unwrap()
                .contains(&"New".to_owned())
        );
        let html = library.export(&id).await.unwrap();
        assert!(html.contains("TAGS=\"New,Unlisted\""), "{html}");
        assert!(matches!(
            library.export(&gone).await,
            Err(BookmarksError::Tags(_))
        ));
        library.writer.shutdown().await;
    }

    #[tokio::test]
    async fn an_export_includes_articles_whose_rename_ends_before_the_tag_lookup() {
        let library = Library::open();
        library
            .import(
                "<DL><DT><A HREF='https://example.org/a' TAGS='old'>A</A>
                 <DT><A HREF='https://example.org/b' TAGS='Kept,old'>B</A>
                 <DT><A HREF='https://example.org/c' TAGS='Kept'>C</A></DL>",
            )
            .await;
        let id = library.tag_id("old").await;
        for url in ["https://example.org/a", "https://example.org/b"] {
            library.index(url, &[&id]).await;
        }
        let rename = async {
            let renamed = library.writer.rename_tag(id.clone(), "New".into());
            renamed.await.unwrap();
            library.renames_end().await;
        };
        let html = library.export_during(&id, 3, rename).await.unwrap();
        assert!(html.contains("TAGS=\"New\""), "{html}");
        assert!(html.contains("TAGS=\"Kept,New\""), "{html}");
        assert!(!html.contains("https://example.org/c"), "{html}");
        library.writer.shutdown().await;
    }

    #[tokio::test]
    async fn an_export_includes_articles_whose_merge_ends_before_the_tag_lookup() {
        use crate::tags::{Mutation, conversion};
        // Either Tag can survive, and the merge can start before or during the export.
        for (source_count, started) in [(0, false), (9, false), (0, true), (9, true)] {
            let library = Library::open();
            library
                .import(
                    "<DL><DT><A HREF='https://example.org/source' TAGS='Source'>Source</A>
                     <DT><A HREF='https://example.org/both' TAGS='Source,Exported'>Both</A>
                     <DT><A HREF='https://example.org/exported' TAGS='Exported'>Exported</A></DL>",
                )
                .await;
            let source = library.tag_id("Source").await;
            let exported = library.tag_id("Exported").await;
            library
                .index("https://example.org/source", &[&source])
                .await;
            library
                .index("https://example.org/both", &[&source, &exported])
                .await;
            let db = library
                .index("https://example.org/exported", &[&exported])
                .await;
            let start = async || {
                let merge = Mutation::Merge {
                    source: source.clone(),
                    destination: exported.clone(),
                    source_count,
                    destination_count: 5,
                };
                library.writer.mutate_tags(merge).await.unwrap();
            };
            if started {
                start().await;
            }
            let merge = async {
                if !started {
                    start().await;
                }
                while conversion::step(&library.writer, &db, &source)
                    .await
                    .unwrap()
                {}
                let tags = Tags::read(library.dir.path()).await.unwrap();
                assert!(tags.snapshot().merging.is_empty());
            };
            let html = library.export_during(&exported, 3, merge).await.unwrap();
            let case = format!("source_count {source_count}, started {started}: {html}");
            for url in ["https://example.org/both", "https://example.org/exported"] {
                assert!(html.contains(url), "{case}");
            }
            // The article had the exported Tag at the start only if the merge had begun.
            if started {
                assert!(html.contains("https://example.org/source"), "{case}");
            }
            assert!(
                !html.contains("Source\"") && !html.contains("Source,"),
                "{case}"
            );
            library.writer.shutdown().await;
        }
    }

    #[tokio::test]
    async fn an_export_reports_what_it_could_not_include() {
        let library = Library::open();
        let export = library.dir.path().join("export.html");
        let empty = library
            .writer
            .create_tag("Empty".into())
            .await
            .unwrap()
            .tag
            .id;
        assert!(matches!(
            library.export(&empty).await,
            Err(BookmarksError::NoTaggedArticles)
        ));
        assert!(!export.exists());

        library
            .import("<DL><DT><A HREF='https://example.org/a' TAGS='a'>Kept</A></DL>")
            .await;
        let broken = crate::library::entry_path(library.dir.path(), "0123456789ab");
        std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
        std::fs::write(&broken, "---\ntitle: [unclosed\n---\n").unwrap();
        let tag = library.tag_id("a").await;
        assert!(matches!(
            library.export(&tag).await,
            Err(BookmarksError::ExportIncomplete)
        ));
        assert!(std::fs::read_to_string(&export).unwrap().contains("Kept"));

        std::fs::remove_file(&export).unwrap();
        assert!(matches!(
            library.export(&empty).await,
            Err(BookmarksError::Io(_))
        ));
        assert!(!export.exists());
        library.writer.shutdown().await;
    }

    #[tokio::test]
    async fn imported_lists_every_article_of_the_latest_import_first() {
        use crate::{
            embeddings::{EmbeddingsDb, pipeline::update_entry_states},
            query::imported::{list_imported_entries, list_imported_entries_from_files},
            types::EntityFilter,
        };

        let library = Library::open();
        let dir = library.dir.path();
        let page = |name: &str| format!("https://example.org/{name}");
        let html = |names: &[&str]| {
            let items: String = names
                .iter()
                .map(|name| format!("<DT><A HREF='{}'>{name}</A>", page(name)))
                .collect();
            format!("<DL>{items}</DL>")
        };
        let from_files = async || {
            let listed = list_imported_entries_from_files(dir, EntityFilter::All, None).await;
            let titles = listed.into_iter().map(|item| item.entry.title);
            titles.collect::<Vec<_>>()
        };

        // An article saved without an import is not listed.
        let own = crate::util::url_hash12(&page("own"));
        let own_path = crate::library::entry_path(dir, &own);
        std::fs::create_dir_all(own_path.parent().unwrap()).unwrap();
        let own_document = format!(
            "---\nid: {own}\nsource: {}\ntitle: own\ncreated: '2026-01-01T00:00:00Z'\n---\n",
            page("own")
        );
        std::fs::write(&own_path, own_document).unwrap();
        assert!(from_files().await.is_empty());

        let first = library.import(&html(&["a", "b"])).await;
        assert_eq!(from_files().await.len(), 2);
        assert!(first.added.iter().all(|entry| !entry.is_saved()));
        let date = first.added[0].imported_at.clone();
        assert!(matches!(date, crate::domain::Knowable::Known(Some(_))));
        assert_eq!(first.added[1].imported_at, date);

        // The index gets the dates from new rows, and from the saved files for old ones.
        let db = EmbeddingsDb::open(&LibraryLocation::local(dir))
            .await
            .unwrap();
        let index = async |entries: &[Entry]| {
            for entry in entries {
                let row = crate::embeddings::EmbeddingEntry::from_entry(entry, "", None, vec![]);
                db.upsert(row).await.unwrap();
            }
        };
        index(&first.added).await;
        index(&[library.entry(&page("own")).await]).await;
        let from_index = async |filter| {
            let listed = list_imported_entries(&db, filter).await.unwrap();
            let items = listed
                .into_iter()
                .map(|item| (item.entry.title, item.imported_at));
            items.collect::<Vec<_>>()
        };
        assert_eq!(from_index(EntityFilter::All).await.len(), 2);
        assert!(from_index(EntityFilter::Saved).await.is_empty());

        // The second import moves an article it shares with the first, and adds one that
        // was already in the library.
        let second = library.import(&html(&["b", "own"])).await;
        let (unread, _) = flume::unbounded();
        let (bookmarked, _) = flume::unbounded();
        update_entry_states(&db, second.updated, &unread, &bookmarked)
            .await
            .unwrap();
        let listed = from_index(EntityFilter::All).await;
        assert_eq!(listed[2], ("a".into(), date.known().flatten().unwrap()));
        assert_eq!(listed[0].1, listed[1].1);
        let titles: Vec<_> = listed.into_iter().map(|(title, _)| title).collect();
        assert_eq!(titles, from_files().await);

        // Trash hides an article, and restoring it lists it again.
        let id = first.added[0].id.clone();
        for trashed in [true, false] {
            library
                .writer
                .move_article(id.clone(), trashed)
                .await
                .unwrap();
            db.update_article_trash(&id, trashed).await.unwrap();
            let expected = if trashed { 2 } else { 3 };
            assert_eq!(from_files().await.len(), expected);
            assert_eq!(from_index(EntityFilter::All).await.len(), expected);
        }

        // Clearing the date takes the article out of the files' list and the index's.
        library
            .writer
            .clear_import_date(crate::library_writer::Tier::Interactive, id)
            .await
            .unwrap();
        let cleared = library.entry(&page("a")).await;
        update_entry_states(&db, vec![cleared], &unread, &bookmarked)
            .await
            .unwrap();
        assert_eq!(from_files().await, titles[..2]);
        assert_eq!(from_index(EntityFilter::All).await.len(), 2);
        library.writer.shutdown().await;
    }
}
