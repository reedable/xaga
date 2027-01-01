use std::path::{Path, PathBuf};

use chrono::Utc;
use thiserror::Error;

use crate::{
    html_text::escape_html,
    library_writer::WriteToken,
    md::{Markdown, md_to_entry},
    types::Entry,
    util::{is_web_url, normalize_url, url_hash12},
};

#[derive(Debug, Error)]
pub enum EntryError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
    #[error("the address is not HTTP or HTTPS")]
    UnsupportedScheme,
    #[error("Invalid id")]
    InvalidId,
    #[error("Article is in Trash")]
    InTrash,
    #[error("a Restore destination is occupied")]
    RestoreConflict,
    #[error("Entry not found")]
    NotFound,
    #[error("Annotation not found")]
    AnnotationNotFound,
    #[error("malformed frontmatter: {0}")]
    Malformed(#[from] crate::md::MdError),
    #[error("file too large (max {max_bytes} bytes)")]
    TooLarge { max_bytes: u64 },
    #[error("a color change is delete/create — use replace_annotation")]
    ColorChangeRequiresReplace,
    #[error("document changed outside Xaga")]
    ExternalEdit,
    #[error("unknown article color")]
    InvalidColor,
}

impl From<crate::fs::ReadMdError> for EntryError {
    fn from(e: crate::fs::ReadMdError) -> Self {
        match e {
            crate::fs::ReadMdError::TooLarge { max_bytes } => EntryError::TooLarge { max_bytes },
            crate::fs::ReadMdError::Io(e) => EntryError::Io(e),
        }
    }
}

impl EntryError {
    // Stable code the UI matches on — generated into the UI's `ERROR_CODE`.
    // See `crate::error::DomainError` for the funnel that carries it.
    crate::error_codes! {
        pub,
        EntryError::ExternalEdit => "entry:external-edit",
        EntryError::InvalidColor => "entry:invalid-color",
        EntryError::Io(_) => "entry:io",
        EntryError::InvalidUrl(_) | EntryError::UnsupportedScheme => "entry:invalid-url",
        EntryError::InvalidId => "entry:invalid-id",
        EntryError::NotFound => "entry:not-found",
        EntryError::InTrash => "entry:in-trash",
        EntryError::RestoreConflict => "entry:restore-conflict",
        EntryError::AnnotationNotFound => "annotation:not-found",
        EntryError::Malformed(_) => "entry:malformed",
        EntryError::TooLarge { .. } => "entry:too-large",
        EntryError::ColorChangeRequiresReplace => "entry:color-change-requires-replace",
    }

    /// User-safe message (no file fragments, ids, or URLs). The full technical
    /// text stays in `Display`, which the funnel logs as the error's detail.
    pub(crate) fn user_message(&self) -> &'static str {
        match self {
            EntryError::ExternalEdit => "This item changed outside Xaga. Your change wasn’t saved.",
            EntryError::InvalidColor => "Choose a color from the swatch palette.",
            EntryError::Io(_) => "Couldn't read or write this item.",
            EntryError::InvalidUrl(_) | EntryError::UnsupportedScheme => {
                "This item's address is invalid."
            }
            EntryError::InvalidId => "This item's identifier is invalid.",
            EntryError::NotFound => "This item could not be found.",
            EntryError::InTrash => "Restore this article from Trash before changing it.",
            EntryError::RestoreConflict => {
                "A file already occupies the restore destination. The article remains in Trash."
            }
            EntryError::AnnotationNotFound => "This annotation no longer exists.",
            EntryError::Malformed(_) => "This item's file is malformed and couldn't be read.",
            EntryError::TooLarge { .. } => "This item's file is too large to open.",
            EntryError::ColorChangeRequiresReplace => "Couldn't update the highlight color.",
        }
    }
}

/// Returns true when `id` is safe to interpolate into a file path: a single
/// path component with no separators or parent-directory references. Entry and
/// article ids are URL hashes (`url_hash12`) or Atom ids — never paths — so a
/// value containing `/`, `\`, `..` or a NUL byte is an attempted traversal.
pub(crate) fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && !id.contains('/')
        && !id.contains('\\')
        && !id.contains("..")
        && !id.contains('\0')
}

/// Finds the current path of an entry by id, or `None` if the file does not exist.
pub(crate) async fn find_entry_path(
    library_dir: &Path,
    id: &str,
) -> Result<Option<PathBuf>, EntryError> {
    if !is_safe_id(id) {
        return Err(EntryError::InvalidId);
    }
    Ok(crate::library::resolve_entry_path(library_dir, id).await?)
}

pub(crate) async fn require_active_destination(
    library_dir: &Path,
    id: &str,
) -> Result<(), EntryError> {
    if crate::library::trash::blocks_writes(library_dir, id).await? {
        return Err(EntryError::InTrash);
    }
    Ok(())
}

/// Writes an Entry to `entries/{hash12}.md` with `is_unread: true`, returning its [`Entry`].
///
/// Existing entries are left untouched; new entries use the shared field-patch upsert.
pub(crate) async fn write_entry(
    library_dir: &Path,
    url: &str,
    title: &str,
    published_at: Option<&str>,
    updated_at: Option<&str>,
    summary: Option<&str>,
    _token: WriteToken,
) -> Result<Entry, EntryError> {
    write_initial_entry(
        library_dir,
        url,
        title,
        title,
        &Utc::now().to_rfc3339(),
        published_at,
        updated_at,
        summary,
        &[],
        true,
        None,
        None,
        _token,
    )
    .await
}

/// Writes a new Entry to `entries/{hash12}.md` with the supplied optional color. The title is
/// plain text.
/// If an Entry already exists at that path it is left untouched. Returns the [`Entry`] for the
/// saved entry so the caller can queue an embed.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn write_read_entry(
    library_dir: &Path,
    url: &str,
    title: &str,
    created_at: &str,
    published_at: Option<&str>,
    updated_at: Option<&str>,
    summary: Option<&str>,
    tags: &[String],
    color: Option<&str>,
    imported_at: &str,
    _token: WriteToken,
) -> Result<Entry, EntryError> {
    write_initial_entry(
        library_dir,
        url,
        &escape_html(title),
        title,
        created_at,
        published_at,
        updated_at,
        summary,
        tags,
        false,
        color,
        Some(imported_at),
        _token,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn write_initial_entry(
    library_dir: &Path,
    url: &str,
    title: &str,
    alias: &str,
    created_at: &str,
    published_at: Option<&str>,
    updated_at: Option<&str>,
    summary: Option<&str>,
    tags: &[String],
    is_unread: bool,
    color: Option<&str>,
    imported_at: Option<&str>,
    _token: WriteToken,
) -> Result<Entry, EntryError> {
    validate_color(color)?;
    let normalized = normalize_url(url)?;
    let hash12 = url_hash12(&normalized);
    require_active_destination(library_dir, &hash12).await?;
    let existing = find_entry_path(library_dir, &hash12).await?;
    let path = if let Some(path) = existing {
        path
    } else {
        if !is_web_url(&normalized) {
            return Err(EntryError::UnsupportedScheme);
        }
        // Feed discovery and bookmark import leave already-saved entries untouched.
        let path = crate::library::entry_path(library_dir, &hash12);
        let mut updates = vec![
            ("source", serde_json::json!(normalized)),
            ("title", serde_json::json!(title)),
            ("aliases", serde_json::json!([alias])),
            ("created", serde_json::json!(created_at)),
            ("tags", serde_json::json!(tags)),
            ("is_unread", serde_json::json!(is_unread)),
            ("color", serde_json::json!(color)),
        ];
        for (key, value) in [
            ("published", published_at),
            ("updated", updated_at),
            ("summary", summary),
            ("imported", imported_at),
        ] {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                updates.push((key, serde_json::json!(value)));
            }
        }
        super::documents::upsert_from_snapshot(&path, &updates, None, None, _token).await?;
        path
    };
    super::documents::repair_identity(&path, _token).await?;
    read_entry(library_dir, &hash12).await
}

/// Reads an entry by id and returns its metadata. Does not modify the file.
pub async fn read_entry(library_dir: &Path, id: &str) -> Result<Entry, EntryError> {
    read_entry_with_writer(library_dir, id, None).await
}

/// Read with optional serialized identity repair; no writer means no storage mutation.
pub async fn read_entry_with_writer(
    library_dir: &Path,
    id: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Entry, EntryError> {
    let mut entry = read_entry_file(library_dir, id, writer).await?;
    entry.is_favorite = crate::favorites::Favorites::read(library_dir)
        .await
        .map_err(std::io::Error::other)?
        .contains(&crate::favorites::FavoriteTarget::Entry { id: id.into() });
    Ok(entry)
}

pub(crate) async fn read_entry_file(
    library_dir: &Path,
    id: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Entry, EntryError> {
    read_entry_with_tags(
        library_dir,
        id,
        writer,
        &crate::tags::CachedResolver::new(library_dir),
    )
    .await
}

async fn read_entry_with_tags(
    library_dir: &Path,
    id: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
    resolver: &crate::tags::CachedResolver,
) -> Result<Entry, EntryError> {
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = super::identity::read_markdown(&path, writer, super::identity::Record::Entry).await?;
    let fm = crate::md::parse_indexed(&raw, &path)?.0;
    let mut entry = md_to_entry(Markdown {
        id: id.into(),
        fm,
        body: String::new(),
    });
    resolver.project_entity_tags(&mut entry, &mut []).await;
    Ok(entry)
}

/// Resolve stored membership IDs directly against saved Entry files.
pub async fn list_entries_from_files(
    library_dir: &Path,
    ids: Vec<String>,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Vec<Entry> {
    use futures::{StreamExt, stream};
    let resolver = crate::tags::CachedResolver::new(library_dir);
    stream::iter(ids)
        .map(|id| {
            let resolver = &resolver;
            async move { read_entry_with_tags(library_dir, &id, writer, resolver).await }
        })
        .buffered(16)
        .filter_map(|result| async {
            match result {
                Ok(entry) => Some(entry),
                Err(EntryError::NotFound) => None,
                Err(error) => {
                    log::warn!("Feed membership: could not read Entry: {}", error.code());
                    None
                }
            }
        })
        .collect()
        .await
}

pub(crate) async fn read_entry_metadata(library_dir: &Path, id: &str) -> Result<Entry, EntryError> {
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    read_entry_metadata_file(library_dir, &path, id).await
}

pub(crate) async fn read_trashed_entry_metadata(
    library_dir: &Path,
    id: &str,
) -> Result<Entry, EntryError> {
    let path = crate::library::trash::find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let mut entry = read_entry_metadata_file(library_dir, &path, id).await?;
    entry.is_trashed = true;
    Ok(entry)
}

async fn read_entry_metadata_file(
    library_dir: &Path,
    path: &Path,
    id: &str,
) -> Result<Entry, EntryError> {
    let raw = crate::fs::read_md_capped(path).await?;
    let fm = crate::md::parse_indexed(&raw, path)?.0;
    let mut entry = md_to_entry(Markdown {
        id: id.to_owned(),
        fm,
        body: String::new(),
    });
    crate::tags::CachedResolver::new(library_dir)
        .project_entity_tags(&mut entry, &mut [])
        .await;
    Ok(entry)
}

/// List the current Trash contents from Markdown, even with indexing disabled.
pub async fn list_trashed_entries(library_dir: &Path) -> Result<Vec<Entry>, EntryError> {
    use futures::TryStreamExt as _;
    crate::library::check_trash_entry_roots(library_dir)?;
    let root = crate::library::trash_dir(library_dir);
    crate::library::scan_entry_paths(&root)
        .map_err(EntryError::from)
        .and_then(|path| async move {
            let metadata = crate::fs::symlink_metadata_async(&path).await?;
            if !metadata.is_file() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "invalid Trash record",
                )
                .into());
            }
            let id = crate::util::entity_id(&path);
            let mut entry = read_entry_metadata_file(library_dir, &path, &id).await?;
            entry.is_trashed = true;
            Ok(entry)
        })
        .try_collect()
        .await
}

/// Returns an entry's frontmatter tags — a persistence detail, not on the domain `Entry`.
pub(crate) async fn read_entry_tags(
    library_dir: &Path,
    id: &str,
) -> Result<Vec<String>, EntryError> {
    read_entry_tags_with_writer(library_dir, id, None).await
}

pub async fn read_entry_tags_with_writer(
    library_dir: &Path,
    id: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Vec<String>, EntryError> {
    let (path, writer) = match find_entry_path(library_dir, id).await? {
        Some(path) => (path, writer),
        None => (
            crate::library::trash::find_entry_path(library_dir, id)
                .await?
                .ok_or(EntryError::NotFound)?,
            None,
        ),
    };
    let raw = super::identity::read_markdown(&path, writer, super::identity::Record::Entry).await?;
    let fm = crate::md::parse_indexed(&raw, &path)?.0;
    Ok(fm.tags)
}

/// Applies one assignment inside the Entry lane, preserving other file metadata.
pub(crate) async fn set_entry_tag(
    library_dir: &Path,
    id: &str,
    tag_id: &str,
    assigned: bool,
    token: WriteToken,
) -> Result<crate::tags::EntryTagChange, crate::library_writer::WriterError> {
    let registry = crate::tags::Tags::read(library_dir).await?;
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = crate::fs::read_md_capped(&path)
        .await
        .map_err(EntryError::from)?;
    let mut names = crate::md::parse_indexed(&raw, &path)
        .map_err(EntryError::from)?
        .0
        .tags;
    let canonical_id = registry.set_assignment(&mut names, tag_id, assigned)?;
    super::documents::upsert_from_snapshot(
        &path,
        &[("tags", serde_json::json!(names))],
        None,
        Some(raw),
        token,
    )
    .await?;
    Ok(crate::tags::EntryTagChange {
        entry_id: id.into(),
        tag_id: canonical_id,
        assigned,
    })
}

/// Replaces only readable assignments; all other frontmatter and body bytes survive.
#[cfg(test)]
pub(crate) async fn set_entry_tags(
    library_dir: &Path,
    id: &str,
    tags: Vec<String>,
    token: WriteToken,
) -> Result<(), EntryError> {
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    super::documents::upsert(&path, &[("tags", serde_json::json!(tags))], None, token).await?;
    Ok(())
}

fn validate_color(color: Option<&str>) -> Result<(), EntryError> {
    if color.is_some_and(|value| !crate::domain::COLOR_NAMES.contains(&value)) {
        return Err(EntryError::InvalidColor);
    }
    Ok(())
}

/// Assign or remove an article marking inside its serialized entry lane.
pub(crate) async fn set_entry_color(
    library_dir: &Path,
    id: &str,
    color: Option<String>,
    token: WriteToken,
) -> Result<Entry, EntryError> {
    validate_color(color.as_deref())?;
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let favorites = crate::favorites::Favorites::read(library_dir)
        .await
        .map_err(std::io::Error::other)?;
    let raw = crate::fs::read_md_capped(&path).await?;
    let rendered = super::documents::upsert_from_snapshot(
        &path,
        &[("color", serde_json::json!(color))],
        None,
        Some(raw),
        token,
    )
    .await?;
    project_document(library_dir, id, &path, &rendered, &favorites).await
}

/// The Entry of a document that was just read or written.
async fn project_document(
    library_dir: &Path,
    id: &str,
    path: &Path,
    document: &str,
    favorites: &crate::favorites::Favorites,
) -> Result<Entry, EntryError> {
    let fm = crate::md::parse_indexed(document, path)?.0;
    let mut entry = md_to_entry(Markdown {
        id: id.to_owned(),
        fm,
        body: String::new(),
    });
    crate::tags::CachedResolver::new(library_dir)
        .project_entity_tags(&mut entry, &mut [])
        .await;
    entry.is_favorite =
        favorites.contains(&crate::favorites::FavoriteTarget::Entry { id: id.into() });
    Ok(entry)
}

/// The names that assign `tag_ids` to a new Entry.
pub(crate) async fn assignment_names(
    library_dir: &Path,
    tag_ids: &[String],
) -> Result<Vec<String>, crate::tags::TagsError> {
    if tag_ids.is_empty() {
        return Ok(Vec::new());
    }
    let registry = crate::tags::Tags::read(library_dir).await?;
    let mut assigned = std::collections::HashSet::new();
    let mut names = Vec::new();
    for id in tag_ids {
        let (id, name) = registry.assignment(id)?;
        if assigned.insert(id) {
            names.push(name);
        }
    }
    Ok(names)
}

/// Adds an imported color and tags to a saved Entry inside its lane, and dates the import,
/// in one write. The Entry keeps its color when `color` is `None`, and always keeps its
/// other tags. Returns the tags that it gained.
pub(crate) async fn add_bookmark(
    library_dir: &Path,
    id: &str,
    color: Option<String>,
    tag_ids: &[String],
    imported_at: &str,
    token: WriteToken,
) -> Result<(Entry, Vec<crate::tags::EntryTagChange>), crate::library_writer::WriterError> {
    validate_color(color.as_deref())?;
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let favorites = crate::favorites::Favorites::read(library_dir).await?;
    let mut document = crate::fs::read_md_capped(&path)
        .await
        .map_err(EntryError::from)?;
    let fm = crate::md::parse_indexed(&document, &path)
        .map_err(EntryError::from)?
        .0;
    let mut names = fm.tags;
    let mut changes = Vec::new();
    if !tag_ids.is_empty() {
        let registry = crate::tags::Tags::read(library_dir).await?;
        let resolver = registry.resolver();
        let mut assigned: std::collections::HashSet<String> = names
            .iter()
            .filter_map(|name| resolver.lookup(name).flatten().map(str::to_owned))
            .collect();
        for tag in tag_ids {
            let (tag_id, name) = registry.assignment(tag)?;
            if assigned.insert(tag_id.clone()) {
                names.push(name);
                changes.push(crate::tags::EntryTagChange {
                    entry_id: id.into(),
                    tag_id,
                    assigned: true,
                });
            }
        }
    }
    let mut updates = vec![("imported", serde_json::json!(imported_at))];
    if color.is_some() && color != fm.color {
        updates.push(("color", serde_json::json!(color)));
    }
    if !changes.is_empty() {
        updates.push(("tags", serde_json::json!(names)));
    }
    document = super::documents::upsert_from_snapshot(&path, &updates, None, Some(document), token)
        .await?;
    let entry = project_document(library_dir, id, &path, &document, &favorites).await?;
    Ok((entry, changes))
}

/// Removes the import date, so Imported no longer lists the Entry. Call inside the entry lane.
pub(crate) async fn clear_import_date(
    library_dir: &Path,
    id: &str,
    token: WriteToken,
) -> Result<(), EntryError> {
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = crate::fs::read_md_capped(&path).await?;
    super::documents::upsert_from_snapshot(
        &path,
        &[("imported", serde_json::Value::Null)],
        None,
        Some(raw),
        token,
    )
    .await?;
    Ok(())
}

/// Reading state is independent of tags. Call inside the entry lane.
pub(crate) async fn set_entry_unread(
    library_dir: &Path,
    id: &str,
    is_unread: bool,
    token: WriteToken,
) -> Result<Entry, EntryError> {
    let path = find_entry_path(library_dir, id)
        .await?
        .ok_or(EntryError::NotFound)?;
    let raw = crate::fs::read_md_capped(&path).await?;
    let rendered = super::documents::upsert_from_snapshot(
        &path,
        &[("is_unread", serde_json::json!(is_unread))],
        None,
        Some(raw),
        token,
    )
    .await?;
    let fm = crate::md::parse_indexed(&rendered, &path)?.0;
    let mut entry = md_to_entry(Markdown {
        id: id.to_owned(),
        fm,
        body: String::new(),
    });
    crate::tags::CachedResolver::new(library_dir)
        .project_entity_tags(&mut entry, &mut [])
        .await;
    entry.is_favorite = crate::favorites::Favorites::read(library_dir)
        .await
        .map_err(std::io::Error::other)?
        .contains(&crate::favorites::FavoriteTarget::Entry { id: id.into() });
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;

    #[tokio::test]
    async fn tag_assignment_preserves_document_and_serializes_with_other_entry_writes() {
        use crate::library_writer::{LibraryWriter, Tier};
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::entry_path(dir.path(), "saved");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = "---\nsource: https://example.org/a\ntitle: Saved\ncustom: retained\ncolor: blue\ntags: [external]\n---\n\nExact **body**\n";
        std::fs::write(&path, original).unwrap();
        let writer = LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            crate::library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap(),
        );
        let a = writer.create_tag("Research".into()).await.unwrap().tag;
        let b = writer.create_tag("Work".into()).await.unwrap().tag;
        let (add_a, add_b, unread) = tokio::join!(
            writer.set_entry_tag("saved".into(), a.id.clone(), true),
            writer.set_entry_tag("saved".into(), b.id.clone(), true),
            writer.set_entry_unread(Tier::Interactive, "saved".into(), true),
        );
        add_a.unwrap();
        add_b.unwrap();
        unread.unwrap();
        let names = read_entry_tags(dir.path(), "saved").await.unwrap();
        assert!(names.contains(&"external".into()));
        assert!(names.contains(&a.name));
        assert!(names.contains(&b.name));
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("custom: retained"));
        assert!(raw.ends_with("Exact **body**\n"));
        let entry = read_entry(dir.path(), "saved").await.unwrap();
        assert!(entry.is_unread);
        assert_eq!(entry.color.as_deref(), Some("blue"));
        writer
            .set_entry_tag("saved".into(), a.id.clone(), true)
            .await
            .unwrap();
        assert_eq!(
            read_entry_tags(dir.path(), "saved")
                .await
                .unwrap()
                .iter()
                .filter(|n| *n == &a.name)
                .count(),
            1
        );
        // External capitalization is removed by identity, preserving other labels.
        std::fs::write(
            &path,
            std::fs::read_to_string(&path)
                .unwrap()
                .replace("Research", "RESEARCH"),
        )
        .unwrap();
        writer
            .set_entry_tag("saved".into(), a.id, false)
            .await
            .unwrap();
        assert_eq!(
            read_entry_tags(dir.path(), "saved").await.unwrap(),
            vec!["external", "Work"]
        );
        writer
            .set_entry_tag("saved".into(), b.id, false)
            .await
            .unwrap();
        assert_eq!(
            crate::tags::Tags::read(dir.path())
                .await
                .unwrap()
                .tags
                .len(),
            2
        );
        let before = std::fs::read(&path).unwrap();
        assert!(
            writer
                .set_entry_tag("saved".into(), "unknown".into(), true)
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        writer.shutdown().await;
        drop(writer);
        assert_eq!(
            read_entry_tags(dir.path(), "saved").await.unwrap(),
            vec!["external"]
        );
    }

    #[tokio::test]
    async fn colors_roundtrip_remove_and_preserve_unrelated_document_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::entry_path(dir.path(), "marked");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = "---\nsource: https://example.org/a\nis_unread: true\ntags: [research]\ncustom: {nested: [one, two]}\n---\n\nBody\n\n";
        std::fs::write(&path, original).unwrap();
        for color in [
            Some("red"),
            Some("orange"),
            Some("yellow"),
            Some("green"),
            Some("blue"),
            Some("violet"),
            None,
        ] {
            let entry = set_entry_color(
                dir.path(),
                "marked",
                color.map(str::to_owned),
                WriteToken::for_test(),
            )
            .await
            .unwrap();
            assert_eq!(entry.color.as_deref(), color);
            assert!(entry.is_unread);
            let saved = std::fs::read_to_string(&path).unwrap();
            let mut expected = crate::md::test_frontmatter_values(original);
            expected.insert("id".into(), noyalib::Value::String("marked".into()));
            if let Some(color) = color {
                expected.insert("color".into(), noyalib::Value::String(color.into()));
            }
            assert_eq!(crate::md::test_frontmatter_values(&saved), expected);
            assert!(saved.ends_with("---\n\nBody\n\n"));
        }
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(matches!(
            set_entry_color(
                dir.path(),
                "marked",
                Some("invalid".into()),
                WriteToken::for_test()
            )
            .await,
            Err(EntryError::InvalidColor)
        ));
        assert_eq!(std::fs::read_to_string(path).unwrap(), before);
    }

    #[tokio::test]
    async fn reading_state_writes_preserve_metadata_and_exact_body() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::entry_path(dir.path(), "saved");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = "---\nsource: https://example.org/a\ntags: [research]\ncolor: blue\ncreated: yesterday\ncustom: {nested: [one, two]}\nannotations: []\n---\n\nBody\n\n";
        std::fs::write(&path, original).unwrap();
        for unread in [true, false, true, false] {
            let entry = set_entry_unread(dir.path(), "saved", unread, WriteToken::for_test())
                .await
                .unwrap();
            assert_eq!(entry.is_unread, unread);
            assert!(entry.color.is_some());
            let saved = std::fs::read_to_string(&path).unwrap();
            let mut expected = crate::md::test_frontmatter_values(original);
            expected.insert("id".into(), noyalib::Value::String("saved".into()));
            if unread {
                expected.insert("is_unread".into(), noyalib::Value::Bool(true));
            }
            assert_eq!(crate::md::test_frontmatter_values(&saved), expected);
            assert!(saved.ends_with("---\n\nBody\n\n"));
        }
        assert!(
            set_entry_unread(dir.path(), "missing", true, WriteToken::for_test())
                .await
                .is_err()
        );
        assert!(!crate::library::entry_path(dir.path(), "missing").exists());
    }

    #[tokio::test]
    async fn clearing_the_import_date_changes_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::library::entry_path(dir.path(), "saved");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = "---\nid: saved\nsource: https://example.org/a\ntags: [research]\ncolor: blue\ncomment: Mine\nis_unread: true\nimported: '2026-01-01T00:00:00Z'\nannotations: []\n---\n\nBody\n\n";
        std::fs::write(&path, original).unwrap();
        clear_import_date(dir.path(), "saved", WriteToken::for_test())
            .await
            .unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        let mut expected = crate::md::test_frontmatter_values(original);
        expected.remove("imported");
        assert_eq!(crate::md::test_frontmatter_values(&saved), expected);
        assert!(saved.ends_with("---\n\nBody\n\n"));
    }

    #[tokio::test]
    async fn new_feed_entries_are_unread_and_bookmark_imports_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let fetched = write_entry(
            dir.path(),
            "https://example.org/feed",
            "Feed",
            None,
            None,
            None,
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert!(fetched.is_unread);
        assert!(
            read_entry_tags(dir.path(), &fetched.id)
                .await
                .unwrap()
                .is_empty()
        );
        let imported = write_read_entry(
            dir.path(),
            "https://example.org/import",
            "Import",
            "then",
            None,
            None,
            None,
            &[],
            Some("blue"),
            "2026-12-26T00:00:00Z",
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert!(!imported.is_unread);
        assert_eq!(
            imported.imported_at.known().flatten().as_deref(),
            Some("2026-12-26T00:00:00Z")
        );
        let raw =
            std::fs::read_to_string(crate::library::entry_path(dir.path(), &imported.id)).unwrap();
        assert!(!crate::md::test_frontmatter_values(&raw).contains_key("is_unread"));
        assert!(imported.color.is_some());
    }

    #[tokio::test]
    async fn an_address_that_is_not_a_web_page_is_saved_only_if_it_already_was() {
        let dir = tempfile::tempdir().unwrap();
        let url = "file:///private/notes.html";
        let id = url_hash12(&normalize_url(url).unwrap());
        let path = crate::library::entry_path(dir.path(), &id);
        let write = || {
            write_entry(
                dir.path(),
                url,
                "New",
                None,
                None,
                None,
                WriteToken::for_test(),
            )
        };
        let error = write().await.unwrap_err();
        assert!(matches!(error, EntryError::UnsupportedScheme));
        assert_eq!(error.code(), "entry:invalid-url");
        assert!(!path.exists());

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            format!("---\nid: {id:?}\nsource: {url}\ntitle: Saved\n---\n\nBody\n"),
        )
        .unwrap();
        assert_eq!(write().await.unwrap().title, "Saved");
    }

    #[tokio::test]
    async fn creation_workflows_preserve_existing_document_and_return_saved_data() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.com/a";
        let id = url_hash12(url);
        let path = crate::library::entry_path(dir.path(), &id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = "---\nsource: https://example.com/a\ntitle: Saved\nsummary: Saved summary\ntags: [research]\ncolor: blue\ncustom: retained\n---\n\nSaved body\n";
        std::fs::write(&path, original).unwrap();
        let result = write_entry(
            dir.path(),
            url,
            "Replacement",
            None,
            None,
            None,
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            original.replacen("---\n", &format!("---\nid: {id:?}\n"), 1)
        );
        assert_eq!(result.summary.as_deref(), Some("Saved summary"));
        let result = write_read_entry(
            dir.path(),
            url,
            "Replacement",
            "now",
            None,
            None,
            None,
            &[],
            None,
            "2026-12-26T00:00:00Z",
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            original.replacen("---\n", &format!("---\nid: {id:?}\n"), 1)
        );
        assert_eq!(result.summary.as_deref(), Some("Saved summary"));
        assert!(result.color.is_some());
    }

    #[tokio::test]
    async fn bookmark_tag_preserves_existing_feed_tags() {
        let dir = tempfile::tempdir().unwrap();
        let article = write_entry(
            dir.path(),
            "https://example.com/a",
            "Title",
            None,
            None,
            None,
            crate::library_writer::WriteToken::for_test(),
        )
        .await
        .unwrap();
        set_entry_tags(
            dir.path(),
            &article.id,
            vec!["unread".into(), "bookmark".into()],
            crate::library_writer::WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert_eq!(
            read_entry_tags(dir.path(), &article.id).await.unwrap(),
            vec!["unread", "bookmark"]
        );
    }

    #[tokio::test]
    async fn entry_write_escapes_frontmatter_injection_in_title() {
        let dir = tempfile::tempdir().unwrap();
        let hostile = "safe\n---\ntags:\n- bookmark";
        let article = write_entry(
            dir.path(),
            "https://example.com/x",
            hostile,
            None,
            None,
            None,
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let saved = read_entry(dir.path(), &article.id).await.unwrap();
        assert_eq!(saved.title, hostile);
        assert!(!saved.color.is_some());
    }
}
