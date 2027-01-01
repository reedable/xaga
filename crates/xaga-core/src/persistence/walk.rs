//! Shared validated discovery. Filenames index saved identity; rejected records
//! make discovery unreliable for absence-based deletion.
use super::identity::{self, Record};
use crate::{
    fs::{FileStamp, FileWalk, WalkOutcome},
    library_writer::LibraryWriter,
    md::{Frontmatter, Markdown, MdError},
};
use futures::StreamExt;
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// Names the record's folder but not its file, whose name identifies the article.
fn warn_parse_failure(operation: &str, path: &Path, diagnostic: &str) {
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .unwrap_or_default()
        .to_string_lossy();
    log::warn!("{operation}: skipped malformed persisted record in {folder}: {diagnostic}");
}

fn parse_markdown(
    raw: &str,
    path: &Path,
    operation: &str,
) -> Result<(Frontmatter, String), MdError> {
    let (fm, body) =
        crate::md::parse_document_with_diagnostic(raw).map_err(|(error, diagnostic)| {
            warn_parse_failure(operation, path, &diagnostic);
            error
        })?;
    crate::md::resolve_identity(&fm, path)?;
    Ok((fm, body))
}

pub(crate) async fn read_entry(
    path: &Path,
    writer: Option<&LibraryWriter>,
    operation: &str,
) -> Result<String, super::entries::EntryError> {
    identity::read_markdown_with(path, writer, Record::Entry, |raw| {
        parse_markdown(raw, path, operation)
    })
    .await
}

/// Reads, checks, and parses an Entry file in one task on the blocking pool. Reading with
/// Tokio's file API instead hands each step of the read to another thread and back.
pub(crate) async fn read_parsed_entry(
    path: &Path,
    writer: Option<&LibraryWriter>,
    operation: &'static str,
) -> Result<crate::domain::Article, super::entries::EntryError> {
    let read = || {
        let path = path.to_owned();
        in_blocking_task(move || {
            let raw = crate::fs::read_md_capped_blocking(&path)?;
            let (fm, body) = parse_markdown(&raw, &path, operation)?;
            let has_id = fm.id.is_some();
            let id = crate::util::entity_id(&path);
            Ok((crate::md::md_to_article(Markdown { id, fm, body }), has_id))
        })
    };
    identity::read_with_saved_id(path, writer, Record::Entry, read).await
}

/// A panic in `task` is an error, so that one bad file cannot stop a scan.
async fn in_blocking_task<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, super::entries::EntryError> + Send + 'static,
) -> Result<T, super::entries::EntryError> {
    tokio::task::spawn_blocking(task)
        .await
        .unwrap_or_else(|error| Err(std::io::Error::other(error).into()))
}

pub(crate) async fn for_each_md_with_writer<T, P, V>(
    dir: &Path,
    parse: &P,
    visit: V,
    writer: Option<&LibraryWriter>,
    kind: Record,
    operation: &str,
) -> WalkOutcome
where
    P: Fn(Markdown) -> T,
    V: FnMut(T),
{
    let rejected = AtomicBool::new(false);
    let visit = Mutex::new(visit);
    let outcome = crate::fs::for_each_file_async(dir, "md", |path, raw| {
        let rejected = &rejected;
        let visit = &visit;
        async move {
            let result = async {
                let parse = |raw: &str| parse_markdown(raw, &path, operation);
                let (fm, _) = parse(&raw)?;
                let raw = if fm.id.is_none() && writer.is_some() {
                    identity::read_markdown_with(&path, writer, kind, parse).await?
                } else {
                    raw
                };
                let (fm, body) = crate::md::parse_indexed(&raw, &path)?;
                let id = crate::md::resolve_identity(&fm, &path)?;
                Ok::<_, super::entries::EntryError>(Markdown { id, fm, body })
            }
            .await;
            match result {
                Ok(md) => visit.lock().unwrap()(parse(md)),
                Err(_) => {
                    // The identity resolver reports conflicts without document content.
                    rejected.store(true, Ordering::Relaxed);
                }
            }
        }
    })
    .await;
    if rejected.load(Ordering::Relaxed) {
        WalkOutcome::Unreadable
    } else {
        outcome
    }
}

pub(super) async fn for_each_atom_with_writer<V>(
    dir: &Path,
    operation: &str,
    mut visit: V,
    writer: Option<&LibraryWriter>,
) -> WalkOutcome
where
    V: FnMut(PathBuf, crate::atom::Atom),
{
    for_each_changed_atom(
        dir,
        operation,
        |_, _| false,
        |path, atom, _| visit(path, atom),
        writer,
    )
    .await
}

/// Parses each Feed file that `is_current` does not accept by its path and stamp.
/// `visit` gets the stamp from before the read, so a file that changes during the read
/// never matches it.
pub(super) async fn for_each_changed_atom<C, V>(
    dir: &Path,
    operation: &str,
    mut is_current: C,
    mut visit: V,
    writer: Option<&LibraryWriter>,
) -> WalkOutcome
where
    C: FnMut(&Path, FileStamp) -> bool,
    V: FnMut(PathBuf, crate::atom::Atom, FileStamp),
{
    let mut rejected = false;
    let mut files = FileWalk::open(dir).await;
    while let Some(path) = files.next("atom").await {
        let Ok(stamp) = FileStamp::read(&path).await else {
            files.outcome = WalkOutcome::Unreadable;
            continue;
        };
        if is_current(&path, stamp) {
            continue;
        }
        let Ok(raw) = crate::fs::read_to_string_async(&path).await else {
            files.outcome = WalkOutcome::Unreadable;
            continue;
        };
        match parse_feed_file(&path, &raw, stamp, writer, operation).await {
            Ok((atom, stamp)) => visit(path, atom, stamp),
            // The identity resolver reports conflicts without document content.
            Err(_) => rejected = true,
        }
        tokio::task::yield_now().await;
    }
    if rejected {
        WalkOutcome::Unreadable
    } else {
        files.outcome
    }
}

async fn parse_feed_file(
    path: &Path,
    raw: &str,
    stamp: FileStamp,
    writer: Option<&LibraryWriter>,
    operation: &str,
) -> Result<(crate::atom::Atom, FileStamp), super::feeds::FeedError> {
    use super::feeds::FeedError;
    let parse = |raw: &str| {
        crate::atom::parse_atom_with_diagnostic(raw).map_err(|(error, diagnostic)| {
            warn_parse_failure(operation, path, &diagnostic);
            error
        })
    };
    let mut atom = parse(raw).map_err(FeedError::AtomParse)?;
    let missing = crate::atom::ensure_local_id(&mut atom, path).map_err(FeedError::AtomParse)?;
    if !missing || writer.is_none() {
        return Ok((atom, stamp));
    }
    // The first read saves the missing ID, which gives the file a new stamp.
    identity::read_atom_with(path, writer, parse).await?;
    let stamp = FileStamp::read(path).await?;
    Ok((identity::read_atom_with(path, writer, parse).await?, stamp))
}

/// Holds [`for_each_entry`] between reading a file and looking up its tags.
#[cfg(test)]
pub(crate) struct ReadPause {
    /// Gains a permit for each file that has been read.
    pub read: tokio::sync::Semaphore,
    /// Each file waits for a permit before its tags are looked up.
    pub resume: tokio::sync::Semaphore,
}
#[cfg(test)]
tokio::task_local! {
    pub(crate) static READ_PAUSE: std::sync::Arc<ReadPause>;
}

/// Discover each filename index once, including PDF companions. A rejected
/// canonical record never authorizes falling back to a competing companion.
pub(crate) async fn for_each_entry<V>(
    library: &Path,
    visit: V,
    writer: Option<&LibraryWriter>,
) -> WalkOutcome
where
    V: FnMut((crate::domain::Entry, Vec<crate::domain::Annotation>)),
{
    let mut visit = visit;
    let mut outcome = WalkOutcome::Enumerated;
    // Overlap filesystem reads while keeping visitor order and bounding the
    // amount of document content buffered during a large walk.
    let resolver = crate::tags::CachedResolver::new(library);
    let entries = crate::library::scan_entry_paths(library)
        .map(|path| {
            let resolver = &resolver;
            async move {
                let path = path?;
                let raw = read_entry(&path, writer, "Entry discovery").await?;
                #[cfg(test)]
                if let Ok(pause) = READ_PAUSE.try_with(std::sync::Arc::clone) {
                    pause.read.add_permits(1);
                    pause.resume.acquire().await.unwrap().forget();
                }
                let (fm, body) = crate::md::parse_indexed(&raw, &path)?;
                let id = crate::md::resolve_identity(&fm, &path)?;
                let (mut entry, mut annotations) =
                    crate::md::md_to_entry_with_annotations(Markdown { id, fm, body });
                resolver
                    .project_entity_tags(&mut entry, &mut annotations)
                    .await;
                Ok::<_, super::entries::EntryError>((entry, annotations))
            }
        })
        .buffered(16);
    futures::pin_mut!(entries);
    while let Some(result) = entries.next().await {
        match result {
            Ok(entity) => visit(entity),
            Err(_) => outcome = WalkOutcome::Unreadable,
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_panic_while_parsing_is_an_error() {
        let result = in_blocking_task::<()>(|| panic!("injected")).await;
        assert!(matches!(
            result,
            Err(super::super::entries::EntryError::Io(_))
        ));
    }
}
