//! Validated PDF documents associated with normalized source URLs.

use crate::{library_writer::WriteToken, persistence::entries::EntryError};
use chrono::Utc;
use std::{
    io::{Error, ErrorKind, Read},
    path::{Path, PathBuf},
};

pub const MAX_PDF_BYTES: u64 = 64 * 1024 * 1024;

struct PdfPaths {
    normalized_url: String,
    stem: String,
    pdf: PathBuf,
    companion: PathBuf,
}

pub fn validate(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_PDF_BYTES {
        return Err("PDF exceeds 64 MiB limit".into());
    }
    if !bytes.starts_with(b"%PDF-") {
        return Err("unsupported download format".into());
    }
    Ok(())
}

fn invalid(message: impl Into<String>) -> EntryError {
    Error::new(ErrorKind::InvalidData, message.into()).into()
}

fn pdf_paths(library: &Path, url: &str) -> Result<PdfPaths, EntryError> {
    let normalized_url = crate::util::normalize_url(url)?;
    let parsed = url::Url::parse(&normalized_url)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(invalid("PDF source must be HTTP(S)"));
    }
    let stem = crate::util::url_hash12(&normalized_url);
    Ok(PdfPaths {
        pdf: crate::library::pdf_path(library, &stem),
        companion: crate::library::pdf_entry_path(library, &stem),
        normalized_url,
        stem,
    })
}

fn check_directory(library: &Path) -> Result<bool, EntryError> {
    match std::fs::symlink_metadata(crate::library::pdfs_dir(library)) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => Ok(true),
        Ok(_) => Err(invalid("PDF directory is not a regular directory")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Inventory stored PDF bytes without loading the documents or their companions.
pub(crate) async fn list_stored_stems(
    library: &Path,
) -> std::io::Result<std::collections::HashSet<String>> {
    let directory = crate::library::pdfs_dir(library);
    let mut stems = std::collections::HashSet::new();
    match tokio::fs::symlink_metadata(&directory).await {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(stems),
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "invalid stored PDF directory",
            ));
        }
        Err(error) => return Err(error),
    }
    let mut entries = tokio::fs::read_dir(directory).await?;
    while let Some(entry) = entries.next_entry().await? {
        if let Some(stem) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_suffix(".pdf"))
        {
            if crate::library::valid_resource_id(stem) && entry.file_type().await?.is_file() {
                stems.insert(stem.to_owned());
            }
        }
    }
    Ok(stems)
}

/// Inventory recognized resources for the Smart Folder's document-type filter.
pub(crate) async fn list_pdf_stems(
    library: &Path,
) -> std::io::Result<std::collections::HashSet<String>> {
    let mut pdfs = std::collections::HashSet::new();
    for id in list_stored_stems(library).await? {
        use tokio::io::AsyncReadExt;
        let path = crate::library::pdf_path(library, &id);
        let mut file = match tokio::fs::File::open(path).await {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if file.metadata().await?.len() > MAX_PDF_BYTES {
            continue;
        }
        let mut header = [0; 5];
        match file.read_exact(&mut header).await {
            Ok(_) if validate(&header).is_ok() => {
                pdfs.insert(id);
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => {}
            Err(error) => return Err(error),
        }
    }
    Ok(pdfs)
}

fn read_capped_regular_file(path: &Path, max_bytes: u64) -> Result<Option<Vec<u8>>, EntryError> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(invalid("stored PDF resource is not a regular file"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(invalid("stored PDF resource exceeds its size limit"));
    }
    Ok(Some(bytes))
}

/// Reads and validates a dormant PDF companion by its URL-derived filename stem.
///
/// The stored normalized URL must hash back to the requested stem. This API is
/// stem-based so future migration can inventory `pdfs/` without knowing the URL.
pub fn read_source_entry(
    library: &Path,
    stem: &str,
) -> Result<Option<crate::md::Frontmatter>, EntryError> {
    if !crate::library::valid_resource_id(stem) {
        return Err(invalid("invalid PDF companion filename stem"));
    }
    if !check_directory(library)? {
        return Ok(None);
    }
    let path = crate::library::pdf_entry_path(library, stem);
    let Some(bytes) = read_capped_regular_file(&path, crate::fs::MAX_MD_BYTES)? else {
        return Ok(None);
    };
    let raw = String::from_utf8(bytes)
        .map_err(|error| invalid(format!("PDF companion is not UTF-8: {error}")))?;
    let (mut frontmatter, body) = crate::md::parse_indexed(&raw, &path)?;
    if !body.is_empty() {
        return Err(invalid("PDF identity companion must have an empty body"));
    }
    let normalized = crate::util::normalize_url(&frontmatter.source)?;
    let parsed = url::Url::parse(&normalized)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(invalid("PDF companion must contain an HTTP(S) source"));
    }
    if normalized != frontmatter.source {
        return Err(invalid("PDF companion source is not normalized"));
    }
    if crate::util::url_hash12(&frontmatter.source) != stem {
        return Err(invalid("PDF companion source does not match its filename"));
    }
    frontmatter.id = Some(crate::md::resolve_identity(&frontmatter, &path)?);
    Ok(Some(frontmatter))
}

pub fn read(library: &Path, url: &str) -> Result<Option<(PathBuf, Vec<u8>)>, EntryError> {
    let paths = pdf_paths(library, url)?;
    if crate::library::resolve_entry_path_sync(library, &paths.stem)?.is_some() {
        return read_resource(library, &paths.stem);
    }
    // URL-only navigation can reopen a legacy download that predates Entry creation.
    if !check_directory(library)? {
        return Ok(None);
    }
    read_pdf_bytes(paths.pdf)
}

fn read_resource(root: &Path, id: &str) -> Result<Option<(PathBuf, Vec<u8>)>, EntryError> {
    if !crate::library::valid_resource_id(id) || !check_directory(root)? {
        return Ok(None);
    }
    let Some(path) = crate::library::resolve_entry_path_sync(root, id)? else {
        return Ok(None);
    };
    crate::library::trash::check_parents(root, &path)?;
    let Some(document) = read_capped_regular_file(&path, crate::fs::MAX_MD_BYTES)? else {
        return Ok(None);
    };
    let raw = String::from_utf8(document).map_err(|error| invalid(error.to_string()))?;
    let (frontmatter, body) = crate::md::parse_indexed(&raw, &path)?;
    let Some(resource) = frontmatter
        .resource_reference
        .as_deref()
        .and_then(|reference| crate::library::resolve_resource_path(root, id, reference))
    else {
        return Ok(None);
    };
    if path == crate::library::pdf_entry_path(root, id) && body.is_empty() {
        read_source_entry(root, id)?;
    }
    read_pdf_bytes(resource)
}

fn read_pdf_bytes(resource: PathBuf) -> Result<Option<(PathBuf, Vec<u8>)>, EntryError> {
    let Some(bytes) = read_capped_regular_file(&resource, MAX_PDF_BYTES)? else {
        return Ok(None);
    };
    validate(&bytes).map_err(invalid)?;
    Ok(Some((resource, bytes)))
}

/// Read the selected Entry's validated resource by ID in the library or in Trash.
pub async fn read_by_id(
    library: &Path,
    id: &str,
) -> Result<Option<(PathBuf, Vec<u8>)>, EntryError> {
    if !crate::library::valid_resource_id(id) {
        return Ok(None);
    }
    let root = library.to_owned();
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || {
        if crate::library::resolve_entry_path_sync(&root, &id)?.is_some() {
            return read_resource(&root, &id);
        }
        crate::library::check_trash_entry_roots(&root)?;
        read_resource(&crate::library::trash_dir(&root), &id)
    })
    .await
    .map_err(std::io::Error::other)?
}

/// Read PDF bytes and optionally repair the selected Markdown record through its Entry lane.
pub async fn read_with_writer(
    library: &Path,
    url: &str,
    writer: Option<&crate::library_writer::LibraryWriter>,
) -> Result<Option<(PathBuf, Vec<u8>)>, EntryError> {
    let directory = library.to_owned();
    let source = url.to_owned();
    let result = tokio::task::spawn_blocking(move || read(&directory, &source))
        .await
        .map_err(|e| std::io::Error::other(e.to_string()))??;
    if result.is_some() {
        let paths = pdf_paths(library, url)?;
        if let Some(path) = super::entries::find_entry_path(library, &paths.stem).await? {
            super::identity::read_markdown(&path, writer, super::identity::Record::Entry).await?;
        }
    }
    Ok(result)
}

/// Read the PDF kept with a trashed Article using its normalized URL.
pub async fn read_trashed_pdf(
    library: &Path,
    url: &str,
) -> Result<Option<(PathBuf, Vec<u8>)>, EntryError> {
    let paths = pdf_paths(library, url)?;
    if crate::library::trash::find_entry_path(library, &paths.stem)
        .await?
        .is_none()
    {
        return Ok(None);
    }
    read_with_writer(&crate::library::trash_dir(library), url, None).await
}

fn remove_if_exists(path: &Path, token: WriteToken) -> Result<(), EntryError> {
    token.ensure_owned()?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

async fn ensure_pdf_identity(
    library: &Path,
    paths: &PdfPaths,
    token: WriteToken,
) -> Result<(), EntryError> {
    let reference = (
        "reference",
        serde_json::json!(crate::library::resource_reference(&paths.stem)),
    );
    match super::entries::find_entry_path(library, &paths.stem).await? {
        Some(path) => {
            let raw = crate::fs::read_md_capped(&path).await?;
            let (frontmatter, body) = crate::md::parse_indexed(&raw, &path)?;
            if path == paths.companion && body.is_empty() {
                read_source_entry(library, &paths.stem)?;
            }
            // Keep an already committed reference byte-for-byte on replacement.
            if frontmatter.id.is_none()
                || frontmatter.resource_reference.as_deref() != reference.1.as_str()
            {
                super::documents::upsert_from_snapshot(&path, &[reference], None, Some(raw), token)
                    .await?;
            }
        }
        None => {
            let updates = [
                ("source", serde_json::json!(paths.normalized_url)),
                ("title", serde_json::json!(paths.normalized_url)),
                ("aliases", serde_json::json!([paths.normalized_url])),
                ("created", serde_json::json!(Utc::now().to_rfc3339())),
                ("tags", serde_json::json!([])),
                reference,
            ];
            super::documents::upsert_from_snapshot(&paths.companion, &updates, None, None, token)
                .await?;
        }
    }
    Ok(())
}

/// Establish the standard Entry identity for a validated, already saved PDF.
pub(crate) async fn ensure_history_identity(
    library: &Path,
    url: &str,
    token: WriteToken,
) -> Result<Option<String>, crate::library_writer::WriterError> {
    if !crate::library::LibraryManifest::read(library)?
        .is_some_and(|manifest| manifest.reading_history())
    {
        return Ok(None);
    }
    let paths = pdf_paths(library, url)?;
    super::entries::require_active_destination(library, &paths.stem).await?;
    if !check_directory(library)? {
        return Ok(None);
    }
    let pdf = paths.pdf.clone();
    let saved = tokio::task::spawn_blocking(move || read_capped_regular_file(&pdf, MAX_PDF_BYTES))
        .await
        .map_err(std::io::Error::other)
        .map_err(EntryError::from)??;
    let Some(bytes) = saved else {
        return Ok(None);
    };
    validate(&bytes).map_err(invalid)?;
    ensure_pdf_identity(library, &paths, token).await?;
    Ok(Some(paths.stem))
}

pub(crate) async fn save(
    library: &Path,
    url: &str,
    bytes: Option<Vec<u8>>,
    token: WriteToken,
) -> Result<(), EntryError> {
    let paths = pdf_paths(library, url)?;
    super::entries::require_active_destination(library, &paths.stem).await?;
    if let Some(bytes) = bytes {
        validate(&bytes).map_err(invalid)?;
        if !check_directory(library)? {
            std::fs::create_dir_all(crate::library::pdfs_dir(library))?;
            check_directory(library)?;
        }

        ensure_pdf_identity(library, &paths, token).await?;

        // A failed byte write can leave a reference to a missing resource.
        crate::fs::write_atomic_async(paths.pdf, bytes, token).await?;
    } else {
        remove_resource(library, &paths, token, false).await?;
    }
    Ok(())
}

async fn remove_resource(
    library: &Path,
    paths: &PdfPaths,
    token: WriteToken,
    preserve_selected: bool,
) -> Result<(), EntryError> {
    let selected = super::entries::find_entry_path(library, &paths.stem).await?;
    let mut document = None;
    if let Some(path) = &selected {
        let raw = crate::fs::read_md_capped(path).await?;
        let (frontmatter, _) = crate::md::parse_indexed(&raw, path)?;
        if frontmatter.resource_reference.is_some() {
            document = Some(raw);
        }
    }
    // Refuse to discard a conflicting companion.
    let has_directory = check_directory(library)?;
    if has_directory {
        if let Some(bytes) = read_capped_regular_file(&paths.companion, crate::fs::MAX_MD_BYTES)? {
            let raw = String::from_utf8(bytes).map_err(|e| invalid(e.to_string()))?;
            crate::md::parse_indexed(&raw, &paths.companion)?;
        }
        remove_if_exists(&paths.pdf, token)?;
        std::fs::File::open(crate::library::pdfs_dir(library))?.sync_all()?;
    }
    if let (Some(path), Some(raw)) = (&selected, document) {
        super::documents::upsert_from_snapshot(
            path,
            &[("reference", serde_json::Value::Null)],
            None,
            Some(raw),
            token,
        )
        .await?;
    }
    if has_directory && (!preserve_selected || selected.as_ref() != Some(&paths.companion)) {
        remove_if_exists(&paths.companion, token)?;
    }
    Ok(())
}

/// HTML can replace a PDF companion's body in place. Remove the PDF resource,
/// retaining that selected Markdown source; only a redundant companion is removed.
pub(crate) async fn remove_after_html(
    library: &Path,
    url: &str,
    token: WriteToken,
) -> Result<(), EntryError> {
    let paths = pdf_paths(library, url)?;
    remove_resource(library, &paths, token, true).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stem(url: &str) -> String {
        crate::util::url_hash12(&crate::util::normalize_url(url).unwrap())
    }

    fn pdf_path(library: &Path, url: &str) -> PathBuf {
        crate::library::pdf_path(library, &stem(url))
    }

    fn companion_path(library: &Path, url: &str) -> PathBuf {
        crate::library::pdf_entry_path(library, &stem(url))
    }

    #[tokio::test]
    async fn rejects_invalid_oversized_and_symlink_pdf_files() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.org/paper";
        save(
            dir.path(),
            url,
            Some(b"%PDF-initial".to_vec()),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let file = pdf_path(dir.path(), url);
        std::fs::write(&file, b"not PDF").unwrap();
        assert!(read(dir.path(), url).is_err());
        let handle = std::fs::File::create(&file).unwrap();
        handle.set_len(MAX_PDF_BYTES + 1).unwrap();
        assert!(read(dir.path(), url).is_err());
        std::fs::remove_file(&file).unwrap();
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            let target = outside.path().join("outside.pdf");
            std::fs::write(&target, b"%PDF-valid").unwrap();
            std::os::unix::fs::symlink(target, &file).unwrap();
            assert!(read(dir.path(), url).is_err());
        }
        assert!(read(dir.path(), "file:///tmp/paper.pdf").is_err());
    }

    #[tokio::test]
    async fn save_writes_entry_format_companion_and_removal_deletes_both() {
        let dir = tempfile::tempdir().unwrap();
        let url = "HTTPS://Example.ORG:443/paper#section";
        let normalized = crate::util::normalize_url(url).unwrap();
        save(
            dir.path(),
            url,
            Some(b"%PDF-first".to_vec()),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        assert_eq!(read(dir.path(), url).unwrap().unwrap().1, b"%PDF-first");
        let raw = std::fs::read_to_string(companion_path(dir.path(), url)).unwrap();
        let (frontmatter, body) = crate::md::parse_document(&raw).unwrap();
        assert_eq!(frontmatter.source, normalized);
        assert_eq!(frontmatter.title, normalized);
        assert!(frontmatter.tags.is_empty());
        assert!(body.is_empty());
        assert_eq!(
            read_source_entry(dir.path(), &stem(url))
                .unwrap()
                .unwrap()
                .source,
            normalized
        );

        save(dir.path(), url, None, WriteToken::for_test())
            .await
            .unwrap();
        assert!(read(dir.path(), url).unwrap().is_none());
        assert!(read_source_entry(dir.path(), &stem(url)).unwrap().is_none());
    }

    #[tokio::test]
    async fn existing_entry_is_the_identity_and_prevents_a_duplicate_companion() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.org/paper";
        let entry = crate::library::entry_path(dir.path(), &stem(url));
        std::fs::create_dir_all(
            crate::library::entry_path(dir.path(), "fixture")
                .parent()
                .unwrap(),
        )
        .unwrap();
        let original = "---\nsource: https://example.org/paper\ntitle: Authored\ncreated: '2026-01-01'\ntags: [bookmark]\nannotations: []\n---\n\nBody\n";
        std::fs::write(&entry, original).unwrap();
        save(
            dir.path(),
            url,
            Some(b"%PDF-valid".to_vec()),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let saved = crate::persistence::articles::read_article(dir.path(), &stem(url))
            .await
            .unwrap();
        assert_eq!(saved.meta.title, "Authored");
        assert_eq!(saved.content, "Body");
        assert_eq!(
            saved.meta.tags.as_deref(),
            Some(["bookmark".to_owned()].as_slice())
        );
        assert_eq!(
            saved.meta.resource_reference.as_deref(),
            Some(crate::library::resource_reference(&stem(url)).as_str())
        );
        assert!(!companion_path(dir.path(), url).exists());
        assert!(read(dir.path(), url).unwrap().is_some());
    }

    #[tokio::test]
    async fn companion_remains_the_entry_through_creation_color_and_html_refresh() {
        use super::super::{articles, entries};

        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let url = "https://example.org/paper";
        let id = stem(url);
        let token = WriteToken::for_test();
        save(library, url, Some(b"%PDF-valid".to_vec()), token)
            .await
            .unwrap();
        let existing = entries::write_entry(library, url, "Feed title", None, None, None, token)
            .await
            .unwrap();
        assert_eq!(existing.title, url);
        assert_eq!(
            existing.resource_reference.as_deref(),
            Some(crate::library::resource_reference(&id).as_str())
        );

        entries::set_entry_color(library, &id, Some("blue".into()), token)
            .await
            .unwrap();
        assert!(!crate::library::entry_path(library, &id).exists());
        assert!(pdf_path(library, url).exists());

        let html = articles::save_article(
            library,
            &id,
            url,
            "Updated title",
            None,
            None,
            None,
            None,
            "Saved HTML body",
            &std::collections::HashMap::new(),
            token,
        )
        .await
        .unwrap();
        remove_after_html(library, url, token).await.unwrap();

        let saved = articles::read_article(library, &id).await.unwrap();
        assert_eq!(saved.content, html.content);
        assert_eq!(saved.meta.color.as_deref(), Some("blue"));
        assert!(!pdf_path(library, url).exists());
        assert!(companion_path(library, url).exists());
        assert!(!crate::library::entry_path(library, &id).exists());
        assert_eq!(saved.meta.resource_reference.as_deref(), None);
    }

    #[tokio::test]
    async fn resource_reference_cannot_select_another_entry_or_escape_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let url = "https://example.org/paper";
        let id = stem(url);
        let token = WriteToken::for_test();
        save(root, url, Some(b"%PDF-valid".to_vec()), token)
            .await
            .unwrap();
        let path = companion_path(root, url);
        for reference in ["../../outside", "../pdfs/000000000000", "../pdfs/paper.pdf"] {
            let raw = crate::fs::read_md_capped(&path).await.unwrap();
            super::super::documents::upsert_from_snapshot(
                &path,
                &[("reference", serde_json::json!(reference))],
                None,
                Some(raw),
                token,
            )
            .await
            .unwrap();
            let entry = crate::persistence::entries::read_entry(root, &id)
                .await
                .unwrap();
            assert_eq!(
                entry.resource_reference,
                crate::domain::ResourceReference::None
            );
            assert!(read(root, url).unwrap().is_none());
        }
    }

    #[tokio::test]
    async fn invalid_replacement_preserves_pdf_and_companion() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.org/paper";
        save(
            dir.path(),
            url,
            Some(b"%PDF-first".to_vec()),
            WriteToken::for_test(),
        )
        .await
        .unwrap();
        let before = std::fs::read(companion_path(dir.path(), url)).unwrap();
        assert!(
            save(
                dir.path(),
                url,
                Some(b"invalid".to_vec()),
                WriteToken::for_test()
            )
            .await
            .is_err()
        );
        assert_eq!(read(dir.path(), url).unwrap().unwrap().1, b"%PDF-first");
        assert_eq!(
            std::fs::read(companion_path(dir.path(), url)).unwrap(),
            before
        );
    }

    #[tokio::test]
    async fn pdf_commit_failure_leaves_valid_companion_only_state() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.org/paper";
        std::fs::create_dir_all(pdf_path(dir.path(), url)).unwrap();
        assert!(
            save(
                dir.path(),
                url,
                Some(b"%PDF-valid".to_vec()),
                WriteToken::for_test()
            )
            .await
            .is_err()
        );
        assert_eq!(
            read_source_entry(dir.path(), &stem(url))
                .unwrap()
                .unwrap()
                .source,
            url
        );
    }

    #[tokio::test]
    async fn malformed_existing_companion_does_not_replace_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.org/paper";
        std::fs::create_dir(crate::library::pdfs_dir(dir.path())).unwrap();
        std::fs::write(pdf_path(dir.path(), url), b"%PDF-existing").unwrap();
        std::fs::write(companion_path(dir.path(), url), "not markdown").unwrap();
        assert!(
            save(
                dir.path(),
                url,
                Some(b"%PDF-replacement".to_vec()),
                WriteToken::for_test()
            )
            .await
            .is_err()
        );
        assert!(read(dir.path(), url).is_err());
        assert_eq!(
            std::fs::read(pdf_path(dir.path(), url)).unwrap(),
            b"%PDF-existing"
        );
    }

    #[test]
    fn companion_read_validates_url_filename_body_and_stem() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.org/paper";
        std::fs::create_dir(crate::library::pdfs_dir(dir.path())).unwrap();
        let path = companion_path(dir.path(), url);
        for raw in [
            "---\nsource: https://other.example/paper\ntitle: T\n---\n",
            "---\nsource: file:///tmp/paper.pdf\ntitle: T\n---\n",
            "---\nsource: https://example.org/paper\ntitle: T\n---\nbody\n",
        ] {
            std::fs::write(&path, raw).unwrap();
            assert!(read_source_entry(dir.path(), &stem(url)).is_err());
        }
        assert!(read_source_entry(dir.path(), "../not-a-stem").is_err());
    }

    #[test]
    fn legacy_pdf_without_an_entry_can_be_opened_by_url() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.org/legacy";
        std::fs::create_dir(crate::library::pdfs_dir(dir.path())).unwrap();
        std::fs::write(pdf_path(dir.path(), url), b"%PDF-legacy").unwrap();
        assert_eq!(read(dir.path(), url).unwrap().unwrap().1, b"%PDF-legacy");
        assert!(read_source_entry(dir.path(), &stem(url)).unwrap().is_none());
    }

    #[tokio::test]
    async fn reading_history_can_reuse_a_legacy_pdf_without_rewriting_it() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let version = crate::library::LibraryVersion::new(0, 24);
        let lock = crate::library::open(library, version).unwrap().unwrap();
        let writer = crate::library_writer::LibraryWriter::start(library.to_owned(), lock);
        let url = "https://example.org/legacy";
        std::fs::create_dir(crate::library::pdfs_dir(library)).unwrap();
        std::fs::write(pdf_path(library, url), b"%PDF-legacy").unwrap();
        assert!(
            writer
                .ensure_history_pdf_identity(url.into())
                .await
                .unwrap()
                .is_none()
        );
        writer.set_reading_history(version, true).await.unwrap();
        assert_eq!(
            writer
                .ensure_history_pdf_identity(url.into())
                .await
                .unwrap(),
            Some(stem(url))
        );
        assert!(read_source_entry(library, &stem(url)).unwrap().is_some());
        assert_eq!(read(library, url).unwrap().unwrap().1, b"%PDF-legacy");
        writer.shutdown().await;
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_directory_and_companion() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), crate::library::pdfs_dir(dir.path())).unwrap();
        assert!(read(dir.path(), "https://example.org/paper").is_err());

        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let url = "https://example.org/paper";
        std::fs::create_dir(crate::library::pdfs_dir(dir.path())).unwrap();
        let target = outside.path().join("entry.md");
        std::fs::write(&target, format!("---\nsource: {url}\ntitle: T\n---\n")).unwrap();
        std::os::unix::fs::symlink(target, companion_path(dir.path(), url)).unwrap();
        assert!(read_source_entry(dir.path(), &stem(url)).is_err());
    }
}
