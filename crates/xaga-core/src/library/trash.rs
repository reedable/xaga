//! Recoverable, collision-safe relocation of an Article's persisted files.

use std::fs::Metadata;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fs::FileLock;
use crate::library_writer::WriteToken;
use crate::persistence::entries::{EntryError, is_safe_id};

use super::{pdf_path, trash_dir, trash_journal_dir};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
enum ArticleFile {
    Pdf,
    Companion,
    Entry,
}

impl ArticleFile {
    fn path(self, root: &Path, id: &str) -> PathBuf {
        match self {
            Self::Pdf => pdf_path(root, id),
            Self::Companion => super::pdf_entry_path(root, id),
            Self::Entry => super::entry_path(root, id),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PendingMove {
    to_trash: bool,
    files: Vec<ArticleFile>,
}

impl PendingMove {
    fn paths(&self, library: &Path, id: &str, file: ArticleFile) -> (PathBuf, PathBuf) {
        let live = file.path(library, id);
        let trashed = file.path(&trash_dir(library), id);
        if self.to_trash {
            (live, trashed)
        } else {
            (trashed, live)
        }
    }

    fn begin(
        library: &Path,
        id: &str,
        to_trash: bool,
        journal: &Path,
        token: Option<WriteToken>,
    ) -> Result<Self, EntryError> {
        let mut pending = Self {
            to_trash,
            files: Vec::new(),
        };
        for file in [ArticleFile::Pdf, ArticleFile::Companion, ArticleFile::Entry] {
            let (source, destination) = pending.paths(library, id, file);
            check_parents(library, &source)?;
            check_parents(library, &destination)?;
            // Check even destinations for absent components. A conflicting canonical
            // Entry could shadow a restored companion.
            match file_metadata(&destination) {
                Ok(None) => {}
                Ok(Some(_)) if !to_trash => return Err(EntryError::RestoreConflict),
                Ok(Some(_)) => return Err(conflict(&destination).into()),
                Err(error) if !to_trash && error.kind() == ErrorKind::AlreadyExists => {
                    return Err(EntryError::RestoreConflict);
                }
                Err(error) => return Err(error.into()),
            }
            if file_metadata(&source)?.is_some() {
                pending.files.push(file);
            }
        }
        if !pending
            .files
            .iter()
            .any(|file| matches!(file, ArticleFile::Entry | ArticleFile::Companion))
        {
            return Err(EntryError::NotFound);
        }
        ensure_parents(library, journal)?;
        let data = serde_json::to_vec(&pending).map_err(io::Error::other)?;
        match token {
            Some(token) => crate::fs::write_library_file(journal, &data, token)?,
            None => crate::fs::write_atomic(journal, &data)?,
        }
        Ok(pending)
    }

    fn complete(
        self,
        library: &Path,
        id: &str,
        journal: &Path,
        token: Option<WriteToken>,
    ) -> io::Result<()> {
        let order = if self.to_trash {
            [ArticleFile::Pdf, ArticleFile::Companion, ArticleFile::Entry]
        } else {
            [ArticleFile::Pdf, ArticleFile::Entry, ArticleFile::Companion]
        };
        for file in order.into_iter().filter(|file| self.files.contains(file)) {
            let (source, destination) = self.paths(library, id, file);
            check_parents(library, &source)?;
            ensure_parents(library, &destination)?;
            move_file(&source, &destination, token)?;
        }
        ensure_owned(token)?;
        crate::fs::remove_file(journal)?;
        sync_parent(journal)
    }
}

pub(crate) async fn find_entry_path(
    library: &Path,
    id: &str,
) -> Result<Option<PathBuf>, EntryError> {
    if !is_safe_id(id) || id == "." {
        return Err(EntryError::InvalidId);
    }
    let library = library.to_owned();
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || {
        super::check_trash_entry_roots(&library)?;
        let result = super::resolve_entry_path_sync(&trash_dir(&library), &id)?;
        if let Some(path) = &result {
            file_metadata(path)?.ok_or_else(|| io::Error::from(ErrorKind::NotFound))?;
        }
        Ok(result)
    })
    .await
    .map_err(io::Error::other)?
}

pub(crate) async fn blocks_writes(library: &Path, id: &str) -> Result<bool, EntryError> {
    if find_entry_path(library, id).await?.is_some() {
        return Ok(true);
    }
    let journal = deletion_journal(library, id);
    check_parents(library, &journal)?;
    Ok(file_metadata(&journal)?.is_some())
}

pub(crate) async fn move_article(
    library: &Path,
    id: &str,
    to_trash: bool,
    token: WriteToken,
) -> Result<(), EntryError> {
    if !is_safe_id(id) || id == "." {
        return Err(EntryError::InvalidId);
    }
    let library = library.to_owned();
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || {
        let journal = trash_journal_dir(&library).join(format!("{id}.json"));
        check_parents(&library, &journal)?;
        if file_metadata(&deletion_journal(&library, &id))?.is_some() {
            return Err(conflict(&journal).into());
        }
        if file_metadata(&journal)?.is_some() {
            let pending = read_pending(&journal)?;
            let same_direction = pending.to_trash == to_trash;
            pending.complete(&library, &id, &journal, Some(token))?;
            if same_direction {
                return Ok(());
            }
        }
        let pending = PendingMove::begin(&library, &id, to_trash, &journal, Some(token))?;
        pending.complete(&library, &id, &journal, Some(token))?;
        Ok(())
    })
    .await
    .map_err(io::Error::other)?
}

pub(super) fn recover(library: &Path, _lock: &FileLock) -> io::Result<()> {
    let root = trash_journal_dir(library);
    check_parents(library, &root)?;
    match crate::fs::symlink_metadata(&root) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Err(conflict(&root)),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in crate::fs::read_dir(&root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let id = path
            .file_stem()
            .and_then(|id| id.to_str())
            .filter(|id| is_safe_id(id) && *id != ".")
            .ok_or_else(|| conflict(&path))?;
        read_pending(&path)?.complete(library, id, &path, None)?;
    }
    Ok(())
}

fn read_pending(path: &Path) -> io::Result<PendingMove> {
    use std::io::Read as _;
    file_metadata(path)?.ok_or_else(|| io::Error::from(ErrorKind::NotFound))?;
    let mut raw = Vec::new();
    crate::fs::open(path)?.take(1024).read_to_end(&mut raw)?;
    let pending: PendingMove = serde_json::from_slice(&raw).map_err(io::Error::other)?;
    if raw.len() == 1024
        || !pending.files.is_sorted_by(|a, b| a < b)
        || !pending
            .files
            .iter()
            .any(|file| matches!(file, ArticleFile::Entry | ArticleFile::Companion))
    {
        return Err(conflict(path));
    }
    Ok(pending)
}

/// `None` is the offline recovery that runs under its own newly acquired lock.
fn ensure_owned(token: Option<WriteToken>) -> io::Result<()> {
    token.map_or(Ok(()), WriteToken::ensure_owned)
}

fn move_file(source: &Path, destination: &Path, token: Option<WriteToken>) -> io::Result<()> {
    match (file_metadata(source)?, file_metadata(destination)?) {
        (Some(_), None) => {
            ensure_owned(token)?;
            crate::fs::hard_link(source, destination)?
        }
        (Some(source_meta), Some(destination_meta))
            if same_file(&source_meta, &destination_meta) => {}
        (None, Some(_)) => return sync_parent(source),
        (None, None) => {
            return Err(io::Error::new(
                ErrorKind::NotFound,
                source.display().to_string(),
            ));
        }
        _ => return Err(conflict(destination)),
    }
    // Persist the new name first. An interruption can leave both names for
    // the same file, which replay recognizes without accepting a collision.
    sync_parent(destination)?;
    ensure_owned(token)?;
    crate::fs::remove_file(source)?;
    sync_parent(source)
}

#[cfg(unix)]
pub(super) fn same_file(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
pub(super) fn same_file(_a: &Metadata, _b: &Metadata) -> bool {
    false
}

fn file_metadata(path: &Path) -> io::Result<Option<Metadata>> {
    match crate::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(Some(metadata)),
        Ok(_) => Err(conflict(path)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn check_parents(library: &Path, path: &Path) -> io::Result<()> {
    for parent in path
        .ancestors()
        .skip(1)
        .take_while(|parent| *parent != library)
    {
        match crate::fs::symlink_metadata(parent) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(conflict(parent)),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub(super) fn ensure_parents(library: &Path, path: &Path) -> io::Result<()> {
    check_parents(library, path)?;
    let parent = path.parent().expect("library child has a parent");
    crate::fs::create_dir_all(parent)?;
    for directory in parent
        .ancestors()
        .take_while(|directory| *directory != library)
    {
        sync_parent(directory)?;
    }
    Ok(())
}

fn sync_parent(path: &Path) -> io::Result<()> {
    crate::fs::sync_dir(path.parent().expect("library child has a parent"))
}

fn conflict(path: &Path) -> io::Error {
    io::Error::new(
        ErrorKind::AlreadyExists,
        format!("Trash move conflicts at {}", path.display()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryLocation;
    use std::fs;

    fn save_file(root: &Path, file: ArticleFile) {
        let path = file.path(root, "article");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("{file:?}")).unwrap();
    }

    #[test]
    fn startup_resumes_interrupted_pdf_move_and_restore_refuses_occupied_destination() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path();
        let version = super::super::LibraryVersion::new(0, 23);
        let lock = super::super::open(&LibraryLocation::local(library), version)
            .unwrap()
            .unwrap();
        let files = [ArticleFile::Pdf, ArticleFile::Companion, ArticleFile::Entry];
        for file in files {
            save_file(library, file);
        }
        let id = "article";
        let journal = trash_journal_dir(library).join(format!("{id}.json"));
        let pending = PendingMove::begin(library, id, true, &journal, None).unwrap();
        let (source, destination) = pending.paths(library, id, ArticleFile::Pdf);
        ensure_parents(library, &destination).unwrap();
        fs::hard_link(source, destination).unwrap();
        drop(lock);

        let _lock = super::super::open(&LibraryLocation::local(library), version)
            .unwrap()
            .unwrap();
        assert!(!journal.exists());
        let trash = trash_dir(library);
        for file in files {
            assert!(!file.path(library, id).exists());
            assert_eq!(
                fs::read_to_string(file.path(&trash, id)).unwrap(),
                format!("{file:?}")
            );
        }

        let occupied = ArticleFile::Entry.path(library, id);
        fs::write(&occupied, "occupied").unwrap();
        assert!(PendingMove::begin(library, id, false, &journal, None).is_err());
        assert_eq!(fs::read_to_string(&occupied).unwrap(), "occupied");
        assert!(files.iter().all(|file| file.path(&trash, id).is_file()));
        fs::remove_file(occupied).unwrap();

        PendingMove::begin(library, id, false, &journal, None)
            .unwrap()
            .complete(library, id, &journal, None)
            .unwrap();
        for file in files {
            assert_eq!(
                fs::read_to_string(file.path(library, id)).unwrap(),
                format!("{file:?}")
            );
            assert!(!file.path(&trash, id).exists());
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PendingDeletion {
    pub(crate) normalized_url: Option<String>,
    pub(crate) favicon: Option<String>,
    // Older pending deletions recorded annotation IDs to clean Topic references.
    #[serde(default, rename = "annotation_ids", skip_serializing)]
    _legacy_annotation_ids: Vec<String>,
}

pub(crate) fn deletion_journal(library: &Path, id: &str) -> PathBuf {
    trash_journal_dir(library).join(format!("{id}.delete"))
}

pub(crate) async fn begin_deletion(
    library: &Path,
    id: &str,
    token: WriteToken,
) -> Result<PendingDeletion, EntryError> {
    if !is_safe_id(id) || id == "." {
        return Err(EntryError::InvalidId);
    }
    let journal = deletion_journal(library, id);
    check_parents(library, &journal)?;
    if file_metadata(&journal)?.is_some() {
        let data = crate::fs::read_md_capped(&journal).await?;
        return serde_json::from_str(&data).map_err(|error| io::Error::other(error).into());
    }
    let article = crate::persistence::articles::read_trashed_article(library, id).await?;
    let deletion = PendingDeletion {
        normalized_url: crate::util::normalize_url(&article.meta.url).ok(),
        favicon: article
            .favicon
            .as_deref()
            .and_then(super::parse_favicon_ref)
            .map(str::to_owned),
        _legacy_annotation_ids: Vec::new(),
    };
    ensure_parents(library, &journal)?;
    let data = serde_json::to_vec(&deletion).map_err(io::Error::other)?;
    crate::fs::write_atomic_async(journal, data, token).await?;
    Ok(deletion)
}

pub(crate) async fn finish_deletion(
    library: &Path,
    id: &str,
    retire: bool,
    token: WriteToken,
) -> Result<(), EntryError> {
    if !is_safe_id(id) || id == "." {
        return Err(EntryError::InvalidId);
    }
    let library = library.to_owned();
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || {
        let journal = deletion_journal(&library, &id);
        check_parents(&library, &journal)?;
        if file_metadata(&journal)?.is_none() {
            return Err(EntryError::NotFound);
        }
        if retire {
            token.ensure_owned()?;
            crate::fs::remove_file(&journal)?;
            sync_parent(&journal)?;
            return Ok(());
        }
        let root = trash_dir(&library);
        for file in [ArticleFile::Pdf, ArticleFile::Companion, ArticleFile::Entry] {
            let path = file.path(&root, &id);
            check_parents(&library, &path)?;
            if file_metadata(&path)?.is_some() {
                token.ensure_owned()?;
                crate::fs::remove_file(&path)?;
                sync_parent(&path)?;
            }
        }
        let images = super::entry_images_dir(&library, &id);
        check_parents(&library, &images)?;
        match crate::fs::symlink_metadata(&images) {
            Ok(metadata) if metadata.is_dir() => {
                token.ensure_owned()?;
                crate::fs::remove_dir_all(&images)?;
                sync_parent(&images)?;
            }
            Ok(_) => return Err(conflict(&images).into()),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        Ok(())
    })
    .await
    .map_err(io::Error::other)?
}

pub(crate) fn pending_deletions(library: &Path) -> io::Result<Vec<String>> {
    let root = trash_journal_dir(library);
    check_parents(library, &root.join("root-check"))?;
    let entries = match crate::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "delete")
        {
            let id = path
                .file_stem()
                .and_then(|id| id.to_str())
                .filter(|id| is_safe_id(id) && *id != ".")
                .ok_or_else(|| conflict(&path))?;
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}

pub(crate) async fn collect_favicon_references(
    library: &Path,
    include_active: bool,
    referenced: &mut std::collections::HashSet<String>,
) -> Result<(), EntryError> {
    use futures::StreamExt as _;
    super::check_trash_entry_roots(library)?;
    let trash = trash_dir(library);
    for root in [Some(trash.as_path()), include_active.then_some(library)]
        .into_iter()
        .flatten()
    {
        let paths = super::scan_entry_documents(root);
        futures::pin_mut!(paths);
        while let Some(result) = paths.next().await {
            let (path, _) = result?;
            let raw = crate::persistence::walk::read_entry(&path, None, "Favicon references")
                .await
                .map_err(|_| conflict(&path))?;
            let (fm, _) = crate::md::parse_indexed(&raw, &path)?;
            if let Some(hash) = fm.favicon.as_deref().and_then(super::parse_favicon_ref) {
                referenced.insert(hash.to_ascii_lowercase());
            }
        }
    }
    Ok(())
}
