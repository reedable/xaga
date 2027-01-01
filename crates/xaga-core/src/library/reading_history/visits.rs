//! The append-only file of visits.
//!
//! History is a convenience, so it is kept cheap: nothing checks it against the
//! article files or the index, or repairs it. A damaged record is skipped. See
//! `docs/architecture/library/library_layout.md`.

use std::{
    collections::{HashMap, HashSet},
    fs::{DirEntry, File, Metadata},
    io::{self, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

use chrono::DateTime;

use super::{VisitTime, history_dir};
use crate::{
    library::trash::{check_parents, ensure_parents, same_file},
    library_writer::WriteToken,
    types::ArticleView,
};

/// The first line. Every record after it starts with a newline, so that a partial
/// record cannot run into the next.
const IDENTIFIER: &[u8] = b"xaga-history";
const TIMESTAMP_DIGITS: usize = 16;
const ID_LENGTH: usize = 12;

/// An article ID: the 12 lowercase hexadecimal digits that name its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct ArticleId([u8; ID_LENGTH]);

impl ArticleId {
    pub(super) fn parse(id: &[u8]) -> Option<Self> {
        let id: [u8; ID_LENGTH] = id.try_into().ok()?;
        id.iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            .then_some(Self(id))
    }

    pub(super) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("an article ID is ASCII")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Visit {
    pub(super) visited_at: VisitTime,
    pub(super) id: ArticleId,
    /// `None`: the article opens in its default view.
    pub(super) view: Option<ArticleView>,
}

impl Visit {
    /// Strict, because any line can be cut short or partly blanked: a lenient parser
    /// could read what is left as another time.
    fn parse(line: &[u8]) -> Option<Self> {
        let (timestamp, rest) = line.split_at_checked(TIMESTAMP_DIGITS)?;
        if !timestamp.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let micros = std::str::from_utf8(timestamp).ok()?.parse().ok()?;
        let (id, view) = rest.strip_prefix(b" ")?.split_at_checked(ID_LENGTH)?;
        Some(Self {
            visited_at: DateTime::from_timestamp_micros(micros)?,
            id: ArticleId::parse(id)?,
            view: match view {
                b"" | b" " => None,
                b" S" => Some(ArticleView::Summary),
                b" R" => Some(ArticleView::Reader),
                _ => return None,
            },
        })
    }

    /// `None` for a time that the format cannot hold.
    fn format(&self) -> Option<String> {
        let micros = self.visited_at.timestamp_micros().to_string();
        let view = match self.view {
            None => "",
            Some(ArticleView::Summary) => " S",
            Some(ArticleView::Reader) => " R",
        };
        (micros.len() == TIMESTAMP_DIGITS && !micros.starts_with('-'))
            .then(|| format!("\n{micros} {}{view}", self.id.as_str()))
    }
}

pub(super) fn path(library: &Path) -> PathBuf {
    history_dir(library).join("visits.log")
}

fn is_identified(start: &[u8]) -> bool {
    start
        .strip_prefix(IDENTIFIER)
        .is_some_and(|rest| matches!(rest.first(), None | Some(b'\n')))
}

fn open(library: &Path, writable: bool) -> io::Result<Option<File>> {
    let path = path(library);
    check_parents(library, &path)?;
    match crate::fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() => match writable {
            true => crate::fs::open_read_write(path).map(Some),
            false => crate::fs::open(path).map(Some),
        },
        Ok(_) => Err(io::Error::from(ErrorKind::InvalidData)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Opens the file to change it. One that can be read but does not start with the
/// identifier is replaced by a new, empty one. `None`: there is no file.
fn open_to_change(library: &Path, token: Option<WriteToken>) -> io::Result<Option<File>> {
    let Some(mut file) = open(library, true)? else {
        return Ok(None);
    };
    let mut start = Vec::new();
    (&mut file)
        .take(IDENTIFIER.len() as u64 + 1)
        .read_to_end(&mut start)?;
    if is_identified(&start) {
        return Ok(Some(file));
    }
    log::warn!("Reading History: the visits file is damaged; starting a new one");
    create(library, &[], token)?;
    open(library, true)
}

/// Atomically writes a new file that holds `visits`.
fn create(library: &Path, visits: &[Visit], token: Option<WriteToken>) -> io::Result<()> {
    let path = path(library);
    ensure_parents(library, &path)?;
    let mut contents = IDENTIFIER.to_vec();
    for record in visits.iter().filter_map(Visit::format) {
        contents.extend_from_slice(record.as_bytes());
    }
    match token {
        Some(token) => crate::fs::write_library_file(&path, &contents, token),
        None => crate::fs::write_atomic(&path, &contents),
    }
}

/// Adds a visit without waiting for the disk: a crash can lose the latest visits.
/// `token` is `None` only while a writable library opens under its new lock.
pub(super) fn append(library: &Path, visit: &Visit, token: Option<WriteToken>) -> io::Result<()> {
    let record = visit
        .format()
        .ok_or_else(|| io::Error::from(ErrorKind::InvalidInput))?;
    let mut file = match open_to_change(library, token)? {
        Some(file) => file,
        None => {
            create(library, &[], token)?;
            open(library, true)?.ok_or_else(|| io::Error::from(ErrorKind::NotFound))?
        }
    };
    if let Some(token) = token {
        token.ensure_owned()?;
    }
    file.seek(SeekFrom::End(0))?;
    file.write_all(record.as_bytes())
}

/// Blanks every line that names one of `ids`, whether or not it is a valid record.
/// It writes in place, because Trash is often emptied to free a full disk, and from
/// left to right, so that a line it leaves unfinished does not start with a time.
pub(super) fn remove(
    library: &Path,
    ids: &HashSet<String>,
    token: Option<WriteToken>,
) -> io::Result<()> {
    let Some(mut file) = open_to_change(library, token)? else {
        return Ok(());
    };
    let mut contents = Vec::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_end(&mut contents)?;
    let names_removed = |line: &[u8]| {
        line.split(|byte| *byte == b' ')
            .filter_map(ArticleId::parse)
            .any(|id| ids.contains(id.as_str()))
    };
    let mut start = 0;
    let mut changed = false;
    for line in contents.split(|byte| *byte == b'\n') {
        if start > 0 && names_removed(line) {
            if let Some(token) = token {
                token.ensure_owned()?;
            }
            file.seek(SeekFrom::Start(start as u64))?;
            file.write_all(&vec![b' '; line.len()])?;
            changed = true;
        }
        start += line.len() + 1;
    }
    if changed {
        // The articles are deleted next, so their history must be gone for good.
        file.sync_data()?;
        forget(library);
    }
    Ok(())
}

/// The visits read from one library's file, and where to resume.
struct Loaded {
    metadata: Metadata,
    visits: Vec<Visit>,
    /// Where the last line starts. It can still be growing, so it is read again.
    last_line: u64,
    last_line_is_visit: bool,
}

type Slot = Arc<Mutex<Option<Loaded>>>;

/// Each library's visits, kept so that a request reads only what was added since.
static LOADED: LazyLock<Mutex<HashMap<PathBuf, Slot>>> = LazyLock::new(Mutex::default);

/// A panic can only leave an older copy, which the next request brings up to date.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn slot(library: &Path) -> Slot {
    lock(&LOADED).entry(library.to_owned()).or_default().clone()
}

/// Makes the next request read the whole file.
pub(super) fn forget(library: &Path) {
    *lock(&slot(library)) = None;
}

/// Calls `read` with every visit, in the order they were added. A file without the
/// identifier holds none.
pub(super) fn with_visits<T>(library: &Path, read: impl FnOnce(&[Visit]) -> T) -> io::Result<T> {
    let slot = slot(library);
    let mut loaded = lock(&slot);
    let Some(mut file) = open(library, false)? else {
        *loaded = None;
        return Ok(read(&[]));
    };
    let metadata = crate::fs::open_metadata(&file)?;
    let previous = loaded.take().filter(|previous| {
        same_file(&previous.metadata, &metadata)
            && match metadata.len().cmp(&previous.metadata.len()) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Equal => {
                    metadata.modified().ok() == previous.metadata.modified().ok()
                }
                std::cmp::Ordering::Less => false,
            }
    });
    let current = match previous {
        Some(previous) if previous.metadata.len() == metadata.len() => previous,
        previous => load(&mut file, metadata, previous)?,
    };
    Ok(read(&loaded.insert(current).visits))
}

fn load(file: &mut File, metadata: Metadata, previous: Option<Loaded>) -> io::Result<Loaded> {
    let mut loaded = match previous {
        Some(mut previous) => {
            if previous.last_line_is_visit {
                previous.visits.pop();
            }
            Loaded {
                metadata,
                ..previous
            }
        }
        None => Loaded {
            metadata,
            visits: Vec::new(),
            last_line: 0,
            last_line_is_visit: false,
        },
    };
    let mut contents = Vec::new();
    file.seek(SeekFrom::Start(loaded.last_line))?;
    // Stop at the length in `metadata`. A record added since is read next time.
    file.take(loaded.metadata.len() - loaded.last_line)
        .read_to_end(&mut contents)?;
    if loaded.last_line == 0 && !is_identified(&contents) {
        return Ok(loaded);
    }
    let mut start = loaded.last_line;
    for line in contents.split(|byte| *byte == b'\n') {
        let visit = Visit::parse(line);
        loaded.visits.extend(visit);
        loaded.last_line = start;
        loaded.last_line_is_visit = visit.is_some();
        start += line.len() as u64 + 1;
    }
    Ok(loaded)
}

/// Converts the folder of visit files that Xaga 0.31 and earlier kept. The new file
/// is complete before the folder goes, so an interrupted upgrade can run again.
pub(in crate::library) fn convert_visit_files(library: &Path) -> io::Result<bool> {
    let folder = history_dir(library).join("visits");
    let Some(articles) = super::read_dir(library, &folder)? else {
        return Ok(false);
    };
    if open(library, false)?.is_none() {
        let mut visits = Vec::new();
        for article in articles {
            let article = article?;
            let Some(id) = article
                .file_name()
                .to_str()
                .and_then(|id| ArticleId::parse(id.as_bytes()))
            else {
                continue;
            };
            if !article.file_type()?.is_dir() {
                continue;
            }
            for file in crate::fs::read_dir(article.path())? {
                visits.extend(read_visit_file(&file?, id)?);
            }
        }
        visits.sort_unstable_by_key(|visit| (visit.visited_at, visit.id));
        create(library, &visits, None)?;
    }
    crate::library::upgrade::checkpoint(&folder, "history_converted")
        .map_err(|error| io::Error::other(error.to_string()))?;
    crate::fs::remove_dir_all(folder)?;
    Ok(true)
}

fn read_visit_file(file: &DirEntry, id: ArticleId) -> io::Result<Option<Visit>> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Contents {
        article_view: ArticleView,
    }
    let Some(visited_at) = file
        .file_name()
        .to_str()
        .and_then(|name| name.strip_suffix(".visit"))
        .and_then(|micros| micros.parse().ok())
        .and_then(DateTime::from_timestamp_micros)
    else {
        return Ok(None);
    };
    let metadata = crate::fs::symlink_metadata(file.path())?;
    if !metadata.is_file() {
        return Ok(None);
    }
    let view = if metadata.len() == 0 || metadata.len() > super::MAX_RECORD_BYTES {
        None
    } else {
        serde_json::from_slice::<Contents>(&crate::fs::read(file.path())?)
            .ok()
            .map(|contents| contents.article_view)
    };
    Ok(Some(Visit {
        visited_at,
        id,
        view,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, OpenOptions};

    fn visit(micros: i64, id: &str, view: Option<ArticleView>) -> Visit {
        Visit {
            visited_at: DateTime::from_timestamp_micros(micros).unwrap(),
            id: ArticleId::parse(id.as_bytes()).unwrap(),
            view,
        }
    }

    fn read(library: &Path) -> Vec<Visit> {
        with_visits(library, <[Visit]>::to_vec).unwrap()
    }

    const FIRST: &str = "a1b2c3d4e5f6";
    const SECOND: &str = "0123456789ab";

    #[test]
    fn a_partial_record_is_never_another_article_or_time() {
        let whole = visit(1_798_140_604_123_456, FIRST, Some(ArticleView::Reader));
        let line = whole.format().unwrap().into_bytes()[1..].to_vec();
        assert_eq!(Visit::parse(&line), Some(whole));
        for at in 0..=line.len() {
            let mut blanked = line.clone();
            blanked[..at].fill(b' ');
            let mut blanked_end = line.clone();
            blanked_end[at..].fill(b' ');
            for damaged in [&line[..at], &line[at..], &blanked, &blanked_end] {
                if let Some(read) = Visit::parse(damaged) {
                    assert_eq!((read.visited_at, read.id), (whole.visited_at, whole.id));
                    assert!(read.view.is_none() || read.view == whole.view);
                }
            }
        }
    }

    #[test]
    fn reads_records_added_since_and_survives_a_partial_one() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        assert!(read(library).is_empty());
        let first = visit(1_798_140_604_123_456, FIRST, None);
        let second = visit(1_798_140_604_123_457, SECOND, Some(ArticleView::Summary));
        append(library, &first, None).unwrap();
        assert_eq!(
            fs::read_to_string(path(library)).unwrap(),
            "xaga-history\n1798140604123456 a1b2c3d4e5f6"
        );
        assert_eq!(read(library), [first]);

        // A crash cuts a record short, and the next one is still whole.
        let mut file = OpenOptions::new().append(true).open(path(library)).unwrap();
        file.write_all(b"\n17981406041").unwrap();
        assert_eq!(read(library), [first]);
        append(library, &second, None).unwrap();
        assert_eq!(read(library), [first, second]);

        // A reader can see a record before all of it is written.
        file.write_all(b"\n1798140604123458 a1b2c3d4e5f6").unwrap();
        assert_eq!(read(library)[2].view, None);
        file.write_all(b" R").unwrap();
        let visits = read(library);
        assert_eq!(visits.len(), 3);
        assert_eq!(visits[2].view, Some(ArticleView::Reader));
    }

    #[test]
    fn removing_articles_blanks_their_lines_in_place() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let kept = visit(1_798_140_604_123_456, SECOND, Some(ArticleView::Reader));
        append(library, &visit(1_798_140_604_123_450, FIRST, None), None).unwrap();
        append(library, &kept, None).unwrap();
        append(library, &visit(1_798_140_604_123_460, FIRST, None), None).unwrap();
        // What an interrupted removal leaves behind.
        let mut file = OpenOptions::new().append(true).open(path(library)).unwrap();
        file.write_all(format!("\n      0604123460 {FIRST} R").as_bytes())
            .unwrap();
        let before = fs::metadata(path(library)).unwrap();
        assert_eq!(read(library).len(), 3);
        remove(library, &HashSet::from([FIRST.to_owned()]), None).unwrap();
        assert_eq!(read(library), [kept]);
        assert!(!fs::read_to_string(path(library)).unwrap().contains(FIRST));
        let after = fs::metadata(path(library)).unwrap();
        assert!(same_file(&before, &after));
        assert_eq!(before.len(), after.len());
    }

    #[test]
    fn a_damaged_identifier_starts_a_new_history() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        let record = visit(1_798_140_604_123_456, FIRST, None);
        for start in ["xaga-histor", "xaga-history2", ""] {
            append(library, &record, None).unwrap();
            fs::write(
                path(library),
                format!("{start}{}", record.format().unwrap()),
            )
            .unwrap();
            // As when the app starts: a loaded copy reads only what was added.
            forget(library);
            assert!(read(library).is_empty());
            append(library, &record, None).unwrap();
            assert_eq!(read(library), [record]);
        }
        fs::write(path(library), format!("damaged\n{FIRST}")).unwrap();
        remove(library, &HashSet::from([FIRST.to_owned()]), None).unwrap();
        assert_eq!(fs::read(path(library)).unwrap(), IDENTIFIER);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error_and_stays() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path();
        fs::create_dir_all(path(library)).unwrap();
        let record = visit(1_798_140_604_123_456, FIRST, None);
        assert!(with_visits(library, |_| ()).is_err());
        assert!(append(library, &record, None).is_err());
        assert!(remove(library, &HashSet::from([FIRST.to_owned()]), None).is_err());
        assert!(path(library).is_dir());
    }
}
