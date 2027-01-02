//! Xaga library layout: the structure of a library directory and the
//! library-level operations over it.
//!
//! Single source of truth for where things live inside a library — the subdir
//! names live here as consts and nowhere else, so persistence, recovery,
//! embeddings, and the app layers derive every path through these functions
//! rather than re-encoding the layout.

use std::path::{Path, PathBuf};

use crate::fs::{ACCOUNT_FILES, FileLock};

mod backup;
mod layout;
#[cfg(test)]
mod library_location_tests;
#[cfg(test)]
mod local_layout_tests;
mod manifest;
pub mod reading_history;
mod status;
pub(crate) mod trash;
pub use backup::{backup_library, is_in_library};
pub use status::{LibraryReadOnlyCause, LibraryStatus};
mod upgrade;
pub use manifest::{LibraryFormatError, LibraryManifest, LibraryUpgrade, LibraryVersion};
pub use upgrade::{UpgradePhase, UpgradeProgress, UpgradeReport, upgrade_library};

/// Where a library is: the directory of its files, and the internal directory that holds
/// its lock and its index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryLocation {
    root: PathBuf,
    internal_dir: PathBuf,
}

impl LibraryLocation {
    /// A library that keeps its internal directory with its files.
    pub fn local(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            internal_dir: root.join(INTERNAL_SUBDIR),
            root,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_internal_dir(
        root: impl Into<PathBuf>,
        internal_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            root: root.into(),
            internal_dir: internal_dir.into(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn internal_dir(&self) -> &Path {
        &self.internal_dir
    }
}

const METADATA_SUBDIR: &str = "metadata";
const INTERNAL_SUBDIR: &str = ".xaga";

pub(crate) fn metadata_dir(library_dir: &Path) -> PathBuf {
    library_dir.join(METADATA_SUBDIR)
}

/// The files that the 0.37 upgrade converted and has not put in place yet.
pub(crate) fn upgrade_staging_dir(library_dir: &Path) -> PathBuf {
    metadata_dir(library_dir).join("upgrade-0.37")
}

fn metadata_manifest_path(library_dir: &Path) -> PathBuf {
    library_dir.join(METADATA_SUBDIR).join(MANIFEST_NAME)
}

const MANIFEST_NAME: &str = "library.yaml";
fn manifest_path(library_dir: &Path) -> PathBuf {
    let legacy = library_dir.join(MANIFEST_NAME);
    if crate::fs::symlink_metadata(&legacy).is_ok() {
        legacy
    } else {
        metadata_manifest_path(library_dir)
    }
}

// The completed manifest is already committed when the obsolete lock is retired.
// Cleanup failure must not turn a completed conversion into an unresumable error.
fn retire_legacy_lock(dir: &Path) {
    let result =
        crate::fs::remove_file(dir.join(LOCK_FILE_NAME)).and_then(|_| crate::fs::sync_dir(dir));
    if let Err(error) = result {
        if error.kind() != std::io::ErrorKind::NotFound {
            log::warn!("could not retire obsolete library lock: {error}");
        }
    }
}

/// Whether [`open`] can make a new library in this directory. Only the library lock
/// (including after a previous initialization attempt) and the account files may exist in
/// one. Never infer a format for existing data.
pub fn is_empty(location: &LibraryLocation) -> Result<bool, LibraryFormatError> {
    let library_dir = location.root();
    let entries = match crate::fs::read_dir(library_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    for entry in entries {
        let entry = entry?;
        let is_internal = entry.path() == location.internal_dir();
        if (is_internal || entry.file_name() == METADATA_SUBDIR) && entry.file_type()?.is_dir() {
            for internal in crate::fs::read_dir(entry.path())? {
                if internal?.file_name() != LOCK_FILE_NAME || !is_internal {
                    return Ok(false);
                }
            }
            continue;
        }
        let name = entry.file_name();
        if name != LOCK_FILE_NAME && !ACCOUNT_FILES.iter().any(|file| name == *file) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Select write mode, initializing a new empty directory at the app version.
/// Existing unversioned, mismatched and incomplete libraries remain read-only.
pub fn open(
    location: &LibraryLocation,
    app_version: LibraryVersion,
) -> Result<Option<FileLock>, LibraryFormatError> {
    let library_dir = location.root();
    match LibraryManifest::read(library_dir)? {
        Some(manifest) if !manifest.matches_version(app_version) => return Ok(None),
        None if !is_empty(location)? => return Ok(None),
        _ => {}
    }
    let Some(lock) = acquire_lock(location) else {
        return Ok(None);
    };
    // Recheck inside the write right: another opener or upgrade may have raced us.
    match LibraryManifest::read(library_dir)? {
        Some(manifest) if manifest.matches_version(app_version) => {
            if app_version >= LibraryVersion::new(0, 17) {
                retire_legacy_lock(library_dir);
            }
            trash::recover(library_dir, &lock).map_err(LibraryFormatError::TrashRecovery)?;
            reading_history::finish_clear(library_dir)?;
            reading_history::finish_navigation(library_dir)?;
            Ok(Some(lock))
        }
        None if is_empty(location)? => {
            LibraryManifest::initialize(library_dir, app_version, &lock)?;
            if app_version >= LibraryVersion::new(0, 17) {
                retire_legacy_lock(library_dir);
            }
            Ok(Some(lock))
        }
        _ => Ok(None),
    }
}

// ── Layout ──────────────────────────────────────────────────────────────────────
// Subdir/index names live here once; `*_dir` and `*_path` both build from them.

const ENTRIES_SUBDIR: &str = "entries";
const TOPICS_SUBDIR: &str = "topics";
const FEEDS_SUBDIR: &str = "feeds";
const IMAGES_SUBDIR: &str = "images";
const FAVICONS_SUBDIR: &str = "favicons";
const PDFS_SUBDIR: &str = "pdfs";
const TRASH_SUBDIR: &str = "trash";
const TRASH_JOURNAL_SUBDIR: &str = "trash-journal";

pub(crate) fn trash_dir(library_dir: &Path) -> PathBuf {
    library_dir.join(TRASH_SUBDIR)
}

fn trash_journal_dir(library_dir: &Path) -> PathBuf {
    library_dir.join(METADATA_SUBDIR).join(TRASH_JOURNAL_SUBDIR)
}
const TAGS_NAME: &str = "tags.yaml";

/// The library-scoped tag definitions and transition store.
pub fn tags_path(library_dir: &Path) -> PathBuf {
    library_dir.join(METADATA_SUBDIR).join(TAGS_NAME)
}

const FAVORITES_NAME: &str = "favorites.yaml";
/// The favorites store until 0.33.
const LEGACY_FAVORITES_NAME: &str = "pins.yaml";

/// The library-scoped ordered favorite store.
pub fn favorites_path(library_dir: &Path) -> PathBuf {
    library_dir.join(METADATA_SUBDIR).join(FAVORITES_NAME)
}

/// Where a library not yet upgraded to 0.33 keeps its favorites.
pub(crate) fn legacy_favorites_path(library_dir: &Path) -> PathBuf {
    library_dir
        .join(METADATA_SUBDIR)
        .join(LEGACY_FAVORITES_NAME)
}

/// The one unfinished Smart Folder creation or removal.
pub(crate) fn smart_folder_journal_path(library_dir: &Path) -> PathBuf {
    library_dir
        .join(METADATA_SUBDIR)
        .join("smart-folder-journal.json")
}

pub(crate) fn smart_folders_path(library_dir: &Path) -> PathBuf {
    library_dir.join(METADATA_SUBDIR).join("smart-folders.json")
}

const INDEX_NAME: &str = "embeddings.lance";

/// The directory holding entry `.md` files.
#[inline]
fn entries_dir(library_dir: &Path) -> PathBuf {
    library_dir.join(ENTRIES_SUBDIR)
}

/// Ordered Markdown Entry discovery roots, matching direct lookup precedence.
fn entry_scan_dirs(library_dir: &Path) -> [PathBuf; 2] {
    [entries_dir(library_dir), pdfs_dir(library_dir)]
}

pub(crate) fn check_trash_entry_roots(library_dir: &Path) -> std::io::Result<()> {
    let root = trash_dir(library_dir);
    for directory in entry_scan_dirs(&root) {
        trash::check_parents(library_dir, &directory.join("root-check"))?;
    }
    Ok(())
}

pub(crate) async fn resolve_entry_path(
    library_dir: &Path,
    id: &str,
) -> std::io::Result<Option<PathBuf>> {
    let library_dir = library_dir.to_owned();
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || resolve_entry_path_sync(&library_dir, &id)).await?
}

pub(crate) fn resolve_entry_path_sync(
    library_dir: &Path,
    id: &str,
) -> std::io::Result<Option<PathBuf>> {
    for dir in entry_scan_dirs(library_dir) {
        let path = dir.join(format!("{id}.md"));
        match crate::fs::symlink_metadata(&path) {
            Ok(_) => return Ok(Some(path)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(std::io::Error::new(
                    error.kind(),
                    format!("{}: {error}", path.display()),
                ));
            }
        }
    }
    Ok(None)
}

/// Walk filename indexes in lookup order without buffering the library.
pub(crate) fn scan_entry_paths(
    library_dir: &Path,
) -> impl futures::Stream<Item = std::io::Result<PathBuf>> {
    use futures::StreamExt;
    scan_entry_documents(library_dir).filter_map(|result| async move {
        match result {
            Ok((path, true)) => Some(Ok(path)),
            Ok((_, false)) => None,
            Err(error) => Some(Err(error)),
        }
    })
}

/// Walk both Markdown roots once. The flag marks the document selected by
/// Entry lookup. Resource recovery also needs references in shadowed companions.
pub(crate) fn scan_entry_documents(
    library_dir: &Path,
) -> impl futures::Stream<Item = std::io::Result<(PathBuf, bool)>> {
    let roots = entry_scan_dirs(library_dir).into_iter().enumerate();
    let library_dir = library_dir.to_owned();
    futures::stream::unfold(
        (roots, None, library_dir),
        |(mut roots, mut current, library_dir)| async move {
            loop {
                let (root_index, entries): &mut (usize, tokio::fs::ReadDir) = match current.as_mut()
                {
                    Some(current) => current,
                    None => {
                        let (index, root) = roots.next()?;
                        match crate::fs::read_dir_async(&root).await {
                            Ok(entries) => {
                                current = Some((index, entries));
                                continue;
                            }
                            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                            Err(error) => {
                                let error = std::io::Error::new(
                                    error.kind(),
                                    format!("{}: {error}", root.display()),
                                );
                                return Some((Err(error), (roots, current, library_dir)));
                            }
                        }
                    }
                };
                let path = match entries.next_entry().await {
                    Ok(Some(entry)) => entry.path(),
                    Ok(None) => {
                        current = None;
                        continue;
                    }
                    Err(error) => return Some((Err(error), (roots, None, library_dir))),
                };
                if path.extension().is_none_or(|extension| extension != "md") {
                    continue;
                }
                let selected = if *root_index == 0 {
                    true
                } else {
                    let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
                        let error = std::io::Error::other(format!(
                            "invalid Entry filename: {}",
                            path.display()
                        ));
                        return Some((Err(error), (roots, current, library_dir)));
                    };
                    match resolve_entry_path(&library_dir, id).await {
                        Ok(selected) => selected.as_ref() == Some(&path),
                        Err(error) => return Some((Err(error), (roots, current, library_dir))),
                    }
                };
                return Some((Ok((path, selected)), (roots, current, library_dir)));
            }
        },
    )
}

/// The directory holding stored PDFs and their Markdown companions.
#[inline]
pub(crate) fn pdfs_dir(library_dir: &Path) -> PathBuf {
    library_dir.join(PDFS_SUBDIR)
}

/// Path to a stored PDF (`<library>/pdfs/<hash12>.pdf`).
#[inline]
pub(crate) fn pdf_path(library_dir: &Path, hash12: &str) -> PathBuf {
    library_dir.join(format!("{PDFS_SUBDIR}/{hash12}.pdf"))
}

/// Path to a stored PDF's Entry-format companion
/// (`<library>/pdfs/<hash12>.md`).
#[inline]
pub(crate) fn pdf_entry_path(library_dir: &Path, hash12: &str) -> PathBuf {
    library_dir.join(format!("{PDFS_SUBDIR}/{hash12}.md"))
}

/// The directory holding topic `.md` files.
#[inline]
pub fn topics_dir(library_dir: &Path) -> PathBuf {
    library_dir.join(TOPICS_SUBDIR)
}

/// The directory holding feed `.atom` files.
#[inline]
pub fn feeds_dir(library_dir: &Path) -> PathBuf {
    library_dir.join(METADATA_SUBDIR).join(FEEDS_SUBDIR)
}

/// The LanceDB embeddings index directory.
#[inline]
pub fn index_path(location: &LibraryLocation) -> PathBuf {
    location.internal_dir().join(INDEX_NAME)
}

/// Where a deleted index is moved before its files are removed.
#[inline]
pub(crate) fn retired_index_path(location: &LibraryLocation) -> PathBuf {
    index_path(location).with_extension("deleted")
}

/// Records what the index rows were last scored against for each Topic. It is in the
/// index directory so that it is deleted with the rows.
#[inline]
pub(crate) fn topic_records_path(location: &LibraryLocation) -> PathBuf {
    index_path(location).join("topic-records.json")
}

/// Records which part of the index an unfinished build still has to add.
#[inline]
pub(crate) fn index_build_path(location: &LibraryLocation) -> PathBuf {
    index_path(location).with_extension("building")
}

/// Path to a single entry's `.md` file (`<library>/entries/<hash12>.md`).
///
/// Built in one allocation — the combined `entries/<hash12>.md` tail is formatted
/// once and joined once, rather than materialising the intermediate `entries/`
/// directory. That extra allocation is avoided per call, which matters in the
/// per-entry recovery loops. (Embeds the `/` separator, which Rust's `Path`
/// accepts on every platform.)
#[inline]
pub fn entry_path(library_dir: &Path, hash12: &str) -> PathBuf {
    library_dir.join(format!("{ENTRIES_SUBDIR}/{hash12}.md"))
}

/// Path to a single topic's `.md` file (`<library>/topics/<id>.md`).
/// One-allocation, like [`entry_path`].
#[inline]
pub(crate) fn topic_path(library_dir: &Path, id: &str) -> PathBuf {
    library_dir.join(format!("{TOPICS_SUBDIR}/{id}.md"))
}

/// Path to a single feed's `.atom` file (`<library>/metadata/feeds/<id>.atom`).
/// One-allocation, like [`entry_path`].
#[inline]
pub fn feed_path(library_dir: &Path, id: &str) -> PathBuf {
    library_dir.join(format!("{METADATA_SUBDIR}/{FEEDS_SUBDIR}/{id}.atom"))
}

// ── Entry image assets ────────────────────────────────────────────────────────
// Images extracted from an entry's body at save time live in a per-entry
// directory under a sibling `images/` tree — deliberately NOT under `entries/`.
// A subdirectory inside `entries/` would be visited by `fs::for_each_file`, and
// one named `<id>.md/` would fail as EISDIR and degrade the walk to
// `WalkOutcome::Unreadable`, which suppresses recovery's absence-based deletes.
// A sibling `images/` is opened by no existing scan at all, so stray or orphan
// image files can never perturb entry enumeration.
//
// Emptying Trash deletes the entry `.md` first, then its image directory: that
// order leaves at most orphan images (benign) rather than an `.md` whose
// references point at deleted bytes.

/// The directory holding shared favicon resources.
#[inline]
pub(crate) fn favicons_dir(library_dir: &Path) -> PathBuf {
    library_dir.join(METADATA_SUBDIR).join(FAVICONS_SUBDIR)
}

/// The canonical extensionless file for a normalized favicon URL identity.
#[inline]
pub(crate) fn favicon_path(library_dir: &Path, hash: &str) -> PathBuf {
    library_dir.join(format!("{METADATA_SUBDIR}/{FAVICONS_SUBDIR}/{hash}"))
}

/// The reference stored in article frontmatter for a shared favicon.
#[inline]
pub(crate) fn favicon_ref(hash: &str) -> String {
    format!("../{METADATA_SUBDIR}/{FAVICONS_SUBDIR}/{hash}")
}

/// Parses a shared favicon reference and rejects traversal or foreign paths.
pub(crate) fn parse_favicon_ref(reference: &str) -> Option<&str> {
    let hash = reference
        .strip_prefix("../")?
        .strip_prefix(METADATA_SUBDIR)?
        .strip_prefix('/')?
        .strip_prefix(FAVICONS_SUBDIR)?
        .strip_prefix('/')?;
    crate::persistence::entries::is_safe_id(hash).then_some(hash)
}

/// The directory holding one entry's extracted images
/// (`<library>/images/<id>`). One-allocation, like [`entry_path`].
#[inline]
pub(crate) fn entry_images_dir(library_dir: &Path, id: &str) -> PathBuf {
    library_dir.join(format!("{IMAGES_SUBDIR}/{id}"))
}

/// Path to a single stored image (`<library>/images/<id>/<file_name>`).
/// One-allocation, like [`entry_path`].
#[inline]
pub(crate) fn entry_image_path(library_dir: &Path, id: &str, file_name: &str) -> PathBuf {
    library_dir.join(format!("{IMAGES_SUBDIR}/{id}/{file_name}"))
}

/// The reference form written into an entry's markdown body:
/// `../images/<id>/<hash>`, relative to the entry `.md` in `entries/`.
///
/// Extension-agnostic on purpose: the `hash` is the url-hash, while the actual
/// file on disk is `<hash>.<ext>` (the extension comes from the fetched media
/// type, unknown for a failed fetch). Keeping the body ref ext-less means a
/// failed image and a fetched one share the same ref shape, and recovery can
/// drop in `<hash>.<ext>` later without rewriting the body. The file is located
/// from this hash at read time. Built here and nowhere else.
#[inline]
pub(crate) fn entry_image_ref(id: &str, hash: &str) -> String {
    format!("../{IMAGES_SUBDIR}/{id}/{hash}")
}

/// Inverse of [`entry_image_ref`], and the read-path traversal guard. Parses a
/// body reference back to `(id, hash)`, returning `None` unless it has the exact
/// `../images/<id>/<hash>` shape and both components are safe single path
/// segments (no separators, `..`, or NUL). Anything else — an absolute URL, a
/// differently-shaped relative path, an attempted traversal — yields `None` and
/// is left untouched by the reader.
pub(crate) fn parse_entry_image_ref(reference: &str) -> Option<(&str, &str)> {
    let tail = reference.strip_prefix("../")?.strip_prefix(IMAGES_SUBDIR)?;
    let tail = tail.strip_prefix('/')?;
    let (id, hash) = tail.split_once('/')?;
    if hash.contains('/') {
        return None;
    }
    if crate::persistence::entries::is_safe_id(id) && crate::persistence::entries::is_safe_id(hash)
    {
        Some((id, hash))
    } else {
        None
    }
}

/// Extension-independent frontmatter reference for an Entry's original resource.
pub(crate) fn resource_reference(id: &str) -> String {
    format!("../{PDFS_SUBDIR}/{id}")
}

pub(crate) fn parse_resource_reference(reference: &str) -> Option<&str> {
    let id = reference
        .strip_prefix("../")?
        .strip_prefix(PDFS_SUBDIR)?
        .strip_prefix('/')?;
    valid_resource_id(id).then_some(id)
}

pub(crate) fn valid_resource_id(id: &str) -> bool {
    id.len() == 12
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Resolve only the resource belonging to this Entry, within the selected library or Trash root.
pub(crate) fn resolve_resource_path(root: &Path, id: &str, reference: &str) -> Option<PathBuf> {
    (parse_resource_reference(reference)? == id).then(|| pdf_path(root, id))
}

// ── Single-writer lock ──────────────────────────────────────────────────────────

/// Filename of the single-writer advisory lock inside a library's internal directory. Private and
/// single-sourced: it is the shared agreement that makes the GUI and CLI exclude
/// each other on the same library, so it must never be duplicated into a caller.
const LOCK_FILE_NAME: &str = "xaga.lock";

/// Whether `lock` is still held on the library's current lock file.
pub(crate) fn is_lock_current(location: &LibraryLocation, lock: &FileLock) -> bool {
    lock.is_current(&location.internal_dir().join(LOCK_FILE_NAME))
}

/// Acquires the single-writer lock for the library at `location`.
///
/// Returns `None` if another live process already holds it. The lock is released
/// automatically when the returned [`FileLock`] is dropped.
pub fn acquire_lock(location: &LibraryLocation) -> Option<FileLock> {
    let library_dir = location.root();
    let legacy_path = library_dir.join(LOCK_FILE_NAME);
    let legacy = if crate::fs::exists(&legacy_path)
        || crate::fs::exists(library_dir.join(MANIFEST_NAME))
        || (!crate::fs::exists(metadata_manifest_path(library_dir))
            && crate::fs::read_dir(library_dir)
                .ok()?
                .any(|entry| entry.is_ok_and(|entry| entry.path() != location.internal_dir())))
    {
        Some(FileLock::try_acquire(legacy_path)?)
    } else {
        None
    };
    crate::fs::create_dir_all(location.internal_dir()).ok()?;
    let mut lock = FileLock::try_acquire(location.internal_dir().join(LOCK_FILE_NAME))?;
    lock.retain(legacy);
    Some(lock)
}

#[cfg(test)]
mod tests {
    use crate::library::LibraryLocation;
    #[tokio::test]
    async fn entry_discovery_matches_lookup_and_excludes_pdf_bytes() {
        use futures::StreamExt;

        let library = tempfile::tempdir().unwrap();
        let dir = library.path();
        let canonical = entry_path(dir, "shared");
        let duplicate = pdf_entry_path(dir, "shared");
        let companion = pdf_entry_path(dir, "companion");
        for root in entry_scan_dirs(dir) {
            std::fs::create_dir(root).unwrap();
        }
        for path in [
            &canonical,
            &duplicate,
            &companion,
            &pdf_path(dir, "companion"),
        ] {
            std::fs::write(path, []).unwrap();
        }

        let mut paths = scan_entry_paths(dir)
            .map(Result::unwrap)
            .collect::<Vec<_>>()
            .await;
        paths.sort();
        assert_eq!(paths, [canonical.clone(), companion.clone()]);
        assert_eq!(
            resolve_entry_path(dir, "shared").await.unwrap(),
            Some(canonical)
        );
        assert_eq!(
            resolve_entry_path(dir, "companion").await.unwrap(),
            Some(companion)
        );
    }

    #[tokio::test]
    async fn entry_discovery_distinguishes_missing_and_unreadable_roots() {
        use futures::StreamExt;

        let library = tempfile::tempdir().unwrap();
        let dir = library.path();
        assert!(scan_entry_paths(dir).collect::<Vec<_>>().await.is_empty());

        let [canonical, companions] = entry_scan_dirs(dir);
        std::fs::write(canonical, []).unwrap();
        std::fs::create_dir(companions).unwrap();
        std::fs::write(pdf_entry_path(dir, "companion"), []).unwrap();
        assert!(resolve_entry_path(dir, "companion").await.is_err());
        let paths = scan_entry_paths(dir).collect::<Vec<_>>().await;
        assert!(!paths.is_empty());
        assert!(paths.iter().all(Result::is_err));
    }

    use super::*;

    #[test]
    fn concurrent_app_and_cli_writers_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let app_lock =
            acquire_lock(&LibraryLocation::local(dir.path())).expect("first writer acquires lock");

        assert!(acquire_lock(&LibraryLocation::local(dir.path())).is_none());

        drop(app_lock);
        assert!(acquire_lock(&LibraryLocation::local(dir.path())).is_some());
    }

    #[test]
    fn image_ref_round_trips_through_parse() {
        // The ref is extension-agnostic: it carries the url-hash, not a filename.
        let reference = entry_image_ref("a3f2c1d0e9b8", "4f2a91c3e0b7");
        assert_eq!(reference, "../images/a3f2c1d0e9b8/4f2a91c3e0b7");
        assert_eq!(
            parse_entry_image_ref(&reference),
            Some(("a3f2c1d0e9b8", "4f2a91c3e0b7"))
        );
    }

    #[test]
    fn parse_rejects_traversal_and_foreign_shapes() {
        // Each of these must yield None — the reader leaves them untouched
        // rather than reading a file, so none can escape the images tree.
        let rejected = [
            "../images/../../entries/x.md",     // parent-escape in the id slot
            "../images/a3f2c1/../../../etc/pw", // parent-escape in the file slot
            "../images/a3f2c1",                 // missing file component
            "../images/a3f2c1/",                // empty file component
            "../images//x.jpg",                 // empty id component
            "../images/a/b/c.jpg",              // extra path segment
            "images/a3f2c1/x.jpg",              // missing ../ prefix
            "../imagesx/a3f2c1/x.jpg",          // prefix is a different subdir
            "https://evil.test/x.jpg",          // absolute URL
            "data:image/png;base64,AAAA",       // data URI
            "/images/a3f2c1/x.jpg",             // root-relative
        ];
        for reference in rejected {
            assert_eq!(
                parse_entry_image_ref(reference),
                None,
                "expected None for {reference:?}"
            );
        }
    }

    #[test]
    fn parse_rejects_backslash_and_nul_components() {
        assert_eq!(parse_entry_image_ref("../images/a\\b/x.jpg"), None);
        assert_eq!(parse_entry_image_ref("../images/a3f2c1/x\0.jpg"), None);
    }

    #[test]
    fn shared_favicon_ref_round_trips_and_rejects_traversal() {
        let reference = favicon_ref("4f2a91c3e0b7");
        assert_eq!(parse_favicon_ref(&reference), Some("4f2a91c3e0b7"));
        assert_eq!(
            parse_favicon_ref("../metadata/favicons/../../entries/x.md"),
            None
        );
        assert_eq!(parse_favicon_ref("../metadata/favicons/a/b"), None);
    }
}
