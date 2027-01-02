//! Filesystem helpers shared across the crate.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use fs2::FileExt;

use crate::library_writer::WriteToken;

use crate::persistence::entries::EntryError;

/// The per-user xaga data root, e.g. `~/Library/Application Support/xaga` on
/// macOS. The single derivation of "platform data dir + app dir name": every
/// consumer — the embedding model dir, the CLI's default data dir, the app's
/// settings location — must obtain the root from here rather than deriving
/// its own, so the name cannot drift between call sites (Single Source of
/// Truth). `None` when the platform data dir is undeterminable; callers own
/// their fallback.
pub fn data_root() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("xaga"))
}

/// The library opened when the user has not chosen one. iOS opens the one that the user
/// copied, with the search model, to the app's Documents folder.
pub fn default_library() -> Option<PathBuf> {
    if cfg!(target_os = "ios") {
        dirs::document_dir().map(|d| d.join("xaga"))
    } else {
        data_root()
    }
}

pub const SETTINGS_FILE: &str = "settings.json";
pub const EASYPRIVACY_LIST_FILE: &str = "easyprivacy.txt";
pub const EASYPRIVACY_METADATA_FILE: &str = "easyprivacy.json";

/// The files that startup can write to [`data_root`] before it opens the default
/// library, which is the same directory.
pub(crate) const ACCOUNT_FILES: [&str; 3] = [
    SETTINGS_FILE,
    EASYPRIVACY_LIST_FILE,
    EASYPRIVACY_METADATA_FILE,
];

/// Atomically writes `bytes` to `path`: writes to a unique sibling temp file,
/// fsyncs it, then renames it over `path`. `rename(2)` is atomic, so a reader
/// never observes a partial file, and a crash mid-write leaves the previous
/// contents intact rather than a truncated file. Missing parent directories are
/// created. Both the temp file and the parent directory are fsynced so the
/// replacement survives power loss.
///
/// Concurrent writers to the same `path` each use a distinct temp file (pid +
/// counter), so they never corrupt a shared buffer; the last `rename` to
/// complete wins, and the result is always one writer's complete bytes.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    reject_markdown(path)?;
    write_atomic_bytes(path, bytes, || Ok(()))
}

/// [`write_atomic`] for a library file: nothing is published once `token` has lost
/// write ownership.
pub(crate) fn write_library_file(
    path: &Path,
    bytes: &[u8],
    token: WriteToken,
) -> std::io::Result<()> {
    reject_markdown(path)?;
    write_atomic_bytes(path, bytes, || token.ensure_owned())
}

fn reject_markdown(path: &Path) -> std::io::Result<()> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Markdown writes must use persistence::documents::upsert",
        ));
    }
    Ok(())
}

pub(crate) async fn write_markdown_async(
    path: PathBuf,
    document: crate::persistence::documents::ValidatedDocument,
    snapshot: Option<String>,
    token: WriteToken,
) -> Result<(), EntryError> {
    tokio::task::spawn_blocking(move || {
        write_atomic_bytes(&path, document.as_bytes(), || {
            if !matches_snapshot(&path, snapshot.as_deref())? {
                return Err(EntryError::ExternalEdit);
            }
            token.ensure_owned()?;
            Ok(())
        })
    })
    .await
    .map_err(std::io::Error::other)?
}

fn matches_snapshot(path: &Path, snapshot: Option<&str>) -> std::io::Result<bool> {
    let Some(snapshot) = snapshot else {
        return match fs::symlink_metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
            Err(error) => Err(error),
            Ok(_) => Ok(false),
        };
    };
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let modified = file.metadata()?.modified().ok();
    let mut buffer = [0; 8192];
    for expected in snapshot.as_bytes().chunks(buffer.len()) {
        let actual = &mut buffer[..expected.len()];
        match file.read_exact(actual) {
            Ok(()) if actual == expected => {}
            Ok(()) => return Ok(false),
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(file.read(&mut buffer[..1])? == 0
        && file.metadata()?.modified().ok() == modified
        && is_path_inode(&file, path))
}

fn write_atomic_bytes<E: From<std::io::Error>>(
    path: &Path,
    bytes: &[u8],
    before_rename: impl FnOnce() -> Result<(), E>,
) -> Result<(), E> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }

    let tmp_path = unique_tmp_path(path);

    // Scope the handle so the file is closed before the rename.
    {
        let mut f = File::create(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?; // fsync the temp file's contents to disk
    }

    if let Err(e) = before_rename().and_then(|()| fs::rename(&tmp_path, path).map_err(E::from)) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    // fsync the parent directory so the rename itself is durable. Best-effort:
    // opening a directory for sync is not supported on every platform (e.g.
    // Windows), where directory durability is handled differently.
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }

    Ok(())
}

/// Async [`write_atomic`] for library writes on the tokio runtime: the staged file
/// is published only while `token` still owns the library. The
/// blocking filesystem work runs on tokio's blocking thread pool via
/// `spawn_blocking`, so it never stalls an async executor thread. Takes owned
/// arguments because the spawned task must be `'static`.
pub(crate) async fn write_atomic_async(
    path: PathBuf,
    bytes: Vec<u8>,
    token: WriteToken,
) -> std::io::Result<()> {
    match tokio::task::spawn_blocking(move || write_library_file(&path, &bytes, token)).await {
        Ok(res) => res,
        Err(e) => Err(std::io::Error::new(std::io::ErrorKind::Other, e)),
    }
}

/// Replaces `dest` with the staged directory `staging`; [`write_atomic`] for
/// directories.
///
/// Crash-safe: files are fsynced before the rename. `dest` never holds
/// truncated files.
///
/// WARNING: replacing an existing `dest` is not atomic. A directory rename
/// cannot replace a non-empty target, so `dest` is removed first — readers
/// can see it absent. Creating a new `dest` is atomic.
///
/// On failure `staging` is left in place; the caller cleans it up.
pub(crate) fn replace_dir_atomic(staging: &Path, dest: &Path) -> std::io::Result<()> {
    sync_dir_contents(staging)?;

    if dest.exists() {
        fs::remove_dir_all(dest)?;
    }

    fs::rename(staging, dest)?;

    // Same best-effort parent fsync as `write_atomic`: makes the rename itself
    // durable where the platform supports opening a directory for sync.
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }

    Ok(())
}

/// Fsyncs the contents of every file under `dir`, recursively. The durability
/// half of [`replace_dir_atomic`]: without it, the rename can outlive a power
/// loss that the file contents do not.
fn sync_dir_contents(dir: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            sync_dir_contents(&path)?;
        } else {
            File::open(&path)?.sync_all()?;
        }
    }
    Ok(())
}

/// A unique sibling temp path for `path`, e.g. `settings.json` →
/// `settings.json.<pid>.<n>.tmp` in the same directory (same filesystem, so the
/// rename stays atomic). The pid + monotonic counter keep concurrent writers
/// from sharing one temp file.
fn unique_tmp_path(path: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();

    let mut name = path
        .file_name()
        .map(|f| f.to_os_string())
        .unwrap_or_default();

    name.push(format!(".{pid}.{n}.tmp"));

    match path.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(parent) => parent.join(name),
        None => PathBuf::from(name),
    }
}

// ── Library files ──────────────────────────────────────────────────────────────
// The rest of the crate reads, lists, checks, moves, and deletes library files only through
// this module, so that a library kept in a synced folder needs changes in one place.
// `scripts/library-file-access.test.mjs` enforces it. Each function treats errors and
// symbolic links as its standard library counterpart does.

pub(crate) fn open(path: impl AsRef<Path>) -> std::io::Result<File> {
    File::open(path)
}

/// Opens an existing file to change it in place.
pub(crate) fn open_read_write(path: impl AsRef<Path>) -> std::io::Result<File> {
    OpenOptions::new().read(true).write(true).open(path)
}

/// The metadata of a file that is already open.
pub(crate) fn open_metadata(file: &File) -> std::io::Result<fs::Metadata> {
    file.metadata()
}

pub(crate) fn read(path: impl AsRef<Path>) -> std::io::Result<Vec<u8>> {
    fs::read(path)
}

pub(crate) fn read_to_string(path: impl AsRef<Path>) -> std::io::Result<String> {
    fs::read_to_string(path)
}

/// Writes a file that can be recreated, without the protections of [`write_library_file`].
pub(crate) fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    fs::write(path, bytes)
}

pub(crate) fn read_dir(path: impl AsRef<Path>) -> std::io::Result<fs::ReadDir> {
    fs::read_dir(path)
}

/// Whether the path leads to something, following symbolic links. An error counts as no.
pub(crate) fn exists(path: impl AsRef<Path>) -> bool {
    path.as_ref().exists()
}

/// Whether the path leads to a regular file, following symbolic links. An error counts as no.
pub(crate) fn is_file(path: impl AsRef<Path>) -> bool {
    path.as_ref().is_file()
}

/// Follows symbolic links.
pub(crate) fn metadata(path: impl AsRef<Path>) -> std::io::Result<fs::Metadata> {
    fs::metadata(path)
}

/// Does not follow a symbolic link at `path`.
pub(crate) fn symlink_metadata(path: impl AsRef<Path>) -> std::io::Result<fs::Metadata> {
    fs::symlink_metadata(path)
}

pub(crate) fn create_dir_all(path: impl AsRef<Path>) -> std::io::Result<()> {
    fs::create_dir_all(path)
}

pub(crate) fn hard_link(from: impl AsRef<Path>, to: impl AsRef<Path>) -> std::io::Result<()> {
    fs::hard_link(from, to)
}

pub(crate) fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> std::io::Result<()> {
    fs::rename(from, to)
}

pub(crate) fn remove_file(path: impl AsRef<Path>) -> std::io::Result<()> {
    fs::remove_file(path)
}

pub(crate) fn remove_dir_all(path: impl AsRef<Path>) -> std::io::Result<()> {
    fs::remove_dir_all(path)
}

/// Makes the creations, moves, and deletions in a directory durable.
pub(crate) fn sync_dir(path: impl AsRef<Path>) -> std::io::Result<()> {
    File::open(path)?.sync_all()
}

pub(crate) async fn open_async(path: impl AsRef<Path>) -> std::io::Result<tokio::fs::File> {
    tokio::fs::File::open(path).await
}

pub(crate) async fn read_async(path: impl AsRef<Path>) -> std::io::Result<Vec<u8>> {
    tokio::fs::read(path).await
}

pub(crate) async fn read_to_string_async(path: impl AsRef<Path>) -> std::io::Result<String> {
    tokio::fs::read_to_string(path).await
}

pub(crate) async fn read_dir_async(path: impl AsRef<Path>) -> std::io::Result<tokio::fs::ReadDir> {
    tokio::fs::read_dir(path).await
}

/// Whether the path leads to something, following symbolic links.
pub(crate) async fn try_exists(path: impl AsRef<Path>) -> std::io::Result<bool> {
    tokio::fs::try_exists(path).await
}

/// Follows symbolic links.
pub(crate) async fn metadata_async(path: impl AsRef<Path>) -> std::io::Result<fs::Metadata> {
    tokio::fs::metadata(path).await
}

/// Does not follow a symbolic link at `path`.
pub(crate) async fn symlink_metadata_async(
    path: impl AsRef<Path>,
) -> std::io::Result<fs::Metadata> {
    tokio::fs::symlink_metadata(path).await
}

pub(crate) async fn create_dir_all_async(path: impl AsRef<Path>) -> std::io::Result<()> {
    tokio::fs::create_dir_all(path).await
}

pub(crate) async fn remove_file_async(path: impl AsRef<Path>) -> std::io::Result<()> {
    tokio::fs::remove_file(path).await
}

/// Removes an empty directory.
pub(crate) async fn remove_dir_async(path: impl AsRef<Path>) -> std::io::Result<()> {
    tokio::fs::remove_dir(path).await
}

/// Writes a file that the user chose, outside the library.
pub(crate) async fn write_export(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    tokio::fs::write(path, bytes).await
}

/// Whether a directory walk reliably observed the directory's contents.
///
/// Distinguishes a *trustworthy* view of the source ("the directory is absent or genuinely holds
/// these files") from an *incomplete* one ("the directory could not be read"). The distinction
/// matters to any caller that deletes based on absence: recovery treats a walk as authoritative for
/// pruning derived rows, so a permission/IO failure must never masquerade as "empty" — that would
/// delete rows from the rebuildable mirror based on an incomplete view of the
/// [Single Source of Truth](https://github.com/reedable/reedable/blob/main/docs/principles/dry.md#single-source-of-truth).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WalkOutcome {
    /// The directory was fully enumerated (it may legitimately hold zero matching files, or be
    /// absent). Every matching file was read. A trustworthy view — deletes derived from absence are
    /// safe.
    Enumerated,
    /// The directory could not be fully observed: `read_dir` failed (e.g. denied by the OS),
    /// iteration was truncated by an error, or a matching file existed but could not be read. The
    /// set of ids seen is incomplete; callers must not treat unseen ids as deleted.
    Unreadable,
}

/// A `.md` over this limit is not read. The cap bounds the app's runtime memory
/// use, and applies to hostile and legitimate files alike.
pub(crate) const MAX_MD_BYTES: u64 = 12 * 1024 * 1024;

/// Why a size-capped `.md` read failed.
#[derive(Debug)]
pub(crate) enum ReadMdError {
    /// The file is larger than [`MAX_MD_BYTES`]; it was not read.
    TooLarge {
        max_bytes: u64,
    },
    Io(std::io::Error),
}

impl From<std::io::Error> for ReadMdError {
    fn from(e: std::io::Error) -> Self {
        ReadMdError::Io(e)
    }
}

/// Reads a `.md`, rejecting one over [`MAX_MD_BYTES`]. Enforced on the read
/// (reads at most the cap), not via `metadata` stat.
pub(crate) async fn read_md_capped(path: &Path) -> Result<String, ReadMdError> {
    use tokio::io::AsyncReadExt;
    let file = tokio::fs::File::open(path).await?;
    let mut buf = Vec::new();

    file.take(MAX_MD_BYTES + 1).read_to_end(&mut buf).await?;
    capped_text(buf)
}

/// [`read_md_capped`] for a caller that is already on the blocking pool.
pub(crate) fn read_md_capped_blocking(path: &Path) -> Result<String, ReadMdError> {
    use std::io::Read;
    let mut buf = Vec::new();

    std::fs::File::open(path)?
        .take(MAX_MD_BYTES + 1)
        .read_to_end(&mut buf)?;
    capped_text(buf)
}

fn capped_text(buf: Vec<u8>) -> Result<String, ReadMdError> {
    if buf.len() as u64 > MAX_MD_BYTES {
        return Err(ReadMdError::TooLarge {
            max_bytes: MAX_MD_BYTES,
        });
    }

    String::from_utf8(buf)
        .map_err(|e| ReadMdError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))
}

/// Visits every file in `dir` whose extension matches `ext`, reading each to a `String` and handing
/// `(path, contents)` to `visit`. Yields between files so a large scan never starves higher-priority
/// tasks. A missing directory, an unreadable entry, a file that fails to read (e.g. non-UTF-8), or a
/// `.md` over [`MAX_MD_BYTES`] is skipped. Pure traversal — no knowledge of file format or contents.
#[cfg(test)]
pub(crate) async fn for_each_file<F>(dir: &Path, ext: &str, mut visit: F) -> WalkOutcome
where
    F: FnMut(PathBuf, String),
{
    for_each_file_async(dir, ext, |path, raw| {
        visit(path, raw);
        std::future::ready(())
    })
    .await
}

/// The files in one directory, in directory order.
pub(crate) struct FileWalk {
    entries: Option<tokio::fs::ReadDir>,
    pub(crate) outcome: WalkOutcome,
}

impl FileWalk {
    pub(crate) async fn open(dir: &Path) -> Self {
        // A missing directory is a trustworthy empty; any *other* open error (permission denied,
        // etc.) leaves the contents unknown. `exists()` is deliberately not used here — it also
        // returns false on a permission error, which would collapse "denied" into "absent" and
        // re-open the hole.
        let (entries, outcome) = match tokio::fs::read_dir(dir).await {
            Ok(entries) => (Some(entries), WalkOutcome::Enumerated),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, WalkOutcome::Enumerated),
            Err(_) => (None, WalkOutcome::Unreadable),
        };
        Self { entries, outcome }
    }

    /// The path of the next file with the extension `ext`.
    pub(crate) async fn next(&mut self, ext: &str) -> Option<PathBuf> {
        let entries = self.entries.as_mut()?;
        loop {
            match entries.next_entry().await {
                Ok(Some(entry)) => {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some(ext) {
                        return Some(path);
                    }
                }
                Ok(None) => return None,
                // Iteration failed partway: the remaining entries are unseen, so the view is
                // incomplete.
                Err(_) => {
                    self.outcome = WalkOutcome::Unreadable;
                    return None;
                }
            }
        }
    }
}

/// The size and modification time of a saved file. Every atomic write publishes a new
/// file, so a copy of the contents with an equal stamp is current.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileStamp {
    size: u64,
    /// Nanoseconds since the Unix epoch.
    modified: i64,
}

impl FileStamp {
    pub(crate) async fn read(path: &Path) -> std::io::Result<Self> {
        let metadata = tokio::fs::metadata(path).await?;
        let modified = chrono::DateTime::<chrono::Utc>::from(metadata.modified()?);
        Ok(Self {
            size: metadata.len(),
            modified: modified
                .timestamp_nanos_opt()
                .ok_or_else(|| std::io::Error::other("modification time out of range"))?,
        })
    }
}

pub(crate) async fn for_each_file_async<F, Fut>(dir: &Path, ext: &str, mut visit: F) -> WalkOutcome
where
    F: FnMut(PathBuf, String) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let mut files = FileWalk::open(dir).await;

    while let Some(path) = files.next(ext).await {
        // `.md` reads go through the size-bounded reader; `.atom` reads are not
        // capped here. A file we could not read — including a `.md` over the cap
        // — leaves its id unaccounted for: keep walking, but flag the view
        // incomplete so absence-based deletes are withheld.
        let read = if ext == "md" {
            read_md_capped(&path).await.map_err(|_| ())
        } else {
            tokio::fs::read_to_string(&path).await.map_err(|_| ())
        };
        let raw = match read {
            Ok(r) => r,
            Err(()) => {
                files.outcome = WalkOutcome::Unreadable;
                continue;
            }
        };

        visit(path, raw).await;

        tokio::task::yield_now().await;
    }

    files.outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn read_md_capped_rejects_oversize_and_reads_small() {
        let tmp = tempfile::tempdir().unwrap();

        let big = tmp.path().join("big.md");
        tokio::fs::write(&big, vec![b'x'; (MAX_MD_BYTES + 1) as usize])
            .await
            .unwrap();
        assert!(matches!(
            read_md_capped(&big).await,
            Err(ReadMdError::TooLarge { .. })
        ));

        let small = tmp.path().join("small.md");
        tokio::fs::write(&small, b"hello").await.unwrap();
        assert_eq!(read_md_capped(&small).await.unwrap(), "hello");
    }

    #[tokio::test]
    async fn walk_skips_oversize_md_and_withholds_deletes() {
        let tmp = tempfile::tempdir().unwrap();
        tokio::fs::write(tmp.path().join("ok.md"), b"---\ntitle: T\n---\n\nx\n")
            .await
            .unwrap();
        tokio::fs::write(
            tmp.path().join("big.md"),
            vec![b'x'; (MAX_MD_BYTES + 1) as usize],
        )
        .await
        .unwrap();

        let mut seen = 0usize;
        let outcome = for_each_file(tmp.path(), "md", |_, _| seen += 1).await;
        // The oversize file is skipped (not visited) and the view is incomplete,
        // so absence-based deletes are withheld.
        assert_eq!(seen, 1);
        assert_eq!(outcome, WalkOutcome::Unreadable);
    }

    #[tokio::test]
    async fn walk_stays_enumerated_with_stray_non_md_files() {
        // Baseline for the entry-image feature: files that are not the requested
        // extension — stored images, and `write_atomic`'s `.tmp` leftovers — must
        // be filtered out by extension BEFORE any read, so they neither get
        // visited nor degrade the outcome. Contrast with the oversize-`.md` case
        // above, which is deliberately `Unreadable`. If this ever flips to
        // `Unreadable`, a stray file could suppress recovery's absence-deletes.
        let tmp = tempfile::tempdir().unwrap();
        tokio::fs::write(tmp.path().join("ok.md"), b"---\ntitle: T\n---\n\nx\n")
            .await
            .unwrap();
        // Non-UTF-8 bytes on purpose: these must never reach `read_to_string`.
        tokio::fs::write(tmp.path().join("photo.jpg"), [0xFF, 0xD8, 0xFF, 0x00])
            .await
            .unwrap();
        tokio::fs::write(tmp.path().join("chart.png"), [0x89, b'P', b'N', b'G'])
            .await
            .unwrap();
        tokio::fs::write(tmp.path().join("ok.md.1234.0.tmp"), b"partial")
            .await
            .unwrap();

        let mut seen = 0usize;
        let outcome = for_each_file(tmp.path(), "md", |_, _| seen += 1).await;
        assert_eq!(seen, 1);
        assert_eq!(outcome, WalkOutcome::Enumerated);
    }

    #[test]
    fn replace_dir_atomic_creates_dest_and_consumes_staging() {
        let tmp = tempfile::tempdir().unwrap();
        let staging = tmp.path().join("model-download");
        fs::create_dir_all(staging.join("nested")).unwrap();
        fs::write(staging.join("model.onnx"), b"weights").unwrap();
        fs::write(staging.join("nested").join("extra.json"), b"{}").unwrap();
        let dest = tmp.path().join("model");

        replace_dir_atomic(&staging, &dest).unwrap();

        assert!(!staging.exists());
        assert_eq!(fs::read(dest.join("model.onnx")).unwrap(), b"weights");
        assert_eq!(fs::read(dest.join("nested/extra.json")).unwrap(), b"{}");
    }

    #[test]
    fn replace_dir_atomic_replaces_existing_dest() {
        let tmp = tempfile::tempdir().unwrap();
        let staging = tmp.path().join("staging");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("new.txt"), b"new").unwrap();
        let dest = tmp.path().join("dest");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("stale.txt"), b"stale").unwrap();

        replace_dir_atomic(&staging, &dest).unwrap();

        assert!(!dest.join("stale.txt").exists());
        assert_eq!(fs::read(dest.join("new.txt")).unwrap(), b"new");
    }

    #[cfg(unix)]
    #[test]
    fn try_acquire_lands_on_the_current_inode_after_rename_over() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("lockfile");
        fs::write(&path, b"v1").unwrap();

        // Hold a lock on the original inode via a raw handle (not the
        // recheck-protected path), then rename a new inode over the path —
        // the situation a waiter can find itself in.
        let old_handle = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        old_handle.try_lock_exclusive().unwrap();
        let replacement = tmp.path().join("replacement");
        fs::write(&replacement, b"v2").unwrap();
        fs::rename(&replacement, &path).unwrap();

        // The old handle's lock is now stale: it guards an unlinked inode.
        assert!(!is_path_inode(&old_handle, &path));

        // try_acquire must succeed on the *new* inode despite the old lock
        // still being held — they are different inodes.
        let lock = FileLock::try_acquire(path.clone()).expect("acquire new inode");
        assert!(is_path_inode(&lock.file, &path));
    }

    /// A child process holds copies of open handles until it executes its program, so a
    /// lock released only by closing its handle stays held for that moment.
    #[cfg(unix)]
    #[test]
    fn dropping_a_lock_releases_it_while_child_processes_start() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let done = AtomicBool::new(false);
        let refused = std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    while !done.load(Ordering::Relaxed) {
                        std::process::Command::new("/usr/bin/true")
                            .status()
                            .unwrap();
                    }
                });
            }
            let start = std::time::Instant::now();
            let mut refused = 0;
            while start.elapsed() < std::time::Duration::from_secs(1) {
                match FileLock::try_acquire(path.clone()) {
                    Some(lock) => drop(lock),
                    None => refused += 1,
                }
            }
            done.store(true, Ordering::Relaxed);
            refused
        });
        assert_eq!(refused, 0);
    }

    #[cfg(unix)]
    #[test]
    fn write_locked_keeps_the_path_locked_by_the_holder() {
        use std::os::unix::fs::MetadataExt;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, b"old").unwrap();

        let lock = FileLock::try_acquire(path.clone()).unwrap();
        let new_lock = write_locked(lock, &path, b"new")
            .map_err(|(e, _)| e)
            .unwrap();

        // Continuity: the returned lock's inode is the path's inode.
        assert!(is_path_inode(&new_lock.file, &path));
        assert_eq!(fs::read(&path).unwrap(), b"new");
        // The tmp is gone (renamed into place).
        assert!(!path.with_file_name("settings.json.tmp").exists());
        // And a contender cannot acquire while the holder lives.
        let contender = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        assert_eq!(
            contender.metadata().unwrap().ino(),
            new_lock.file.metadata().unwrap().ino()
        );
        assert!(contender.try_lock_exclusive().is_err());
    }

    #[test]
    fn write_locked_reclaims_a_crashed_writers_tmp() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        fs::write(&path, b"old").unwrap();
        // Junk left by a hypothetical crashed writer.
        fs::write(tmp.path().join("settings.json.tmp"), b"corrupt-garbage").unwrap();

        let lock = FileLock::try_acquire(path.clone()).unwrap();
        let _lock = write_locked(lock, &path, b"new")
            .map_err(|(e, _)| e)
            .unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn locked_read_modify_write_loses_no_updates() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("counter");
        fs::write(&path, b"0").unwrap();

        const THREADS: usize = 2;
        const ITERS: usize = 50;
        let mut handles = Vec::new();
        for _ in 0..THREADS {
            let path = path.clone();
            handles.push(std::thread::spawn(move || {
                for _ in 0..ITERS {
                    // Funnel pattern: acquire → load inside the hold →
                    // mutate → write_locked → release.
                    let lock = loop {
                        match FileLock::try_acquire(path.clone()) {
                            Some(l) => break l,
                            None => std::thread::yield_now(),
                        }
                    };
                    let n: u64 = String::from_utf8(fs::read(&path).unwrap())
                        .unwrap()
                        .parse()
                        .unwrap();
                    let _lock = write_locked(lock, &path, (n + 1).to_string().as_bytes())
                        .map_err(|(e, _)| e)
                        .unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        let final_n: u64 = String::from_utf8(fs::read(&path).unwrap())
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(final_n, (THREADS * ITERS) as u64);
    }
}

/// An exclusive advisory lock on a file, used to guarantee a single writer.
///
/// `try_acquire` opens the path and requests a non-blocking exclusive advisory
/// lock from the OS — `flock(2)` on Unix (macOS, Linux) and `LockFileEx` on
/// Windows, via the `fs2` crate. Only one process can hold it at a time.
///
/// The lock is tied to the open file handle, not the file contents, so the OS
/// releases it when the process ends — including on crashes, hard kills, or any
/// other abnormal exit. There are no stale lock files to clean up manually.
/// Dropping the value unlocks explicitly: a child process being started holds
/// copies of open handles, and closing ours alone would leave the lock held until
/// the child runs its program.
pub struct FileLock {
    // The lock is held for as long as this handle is alive.
    file: File,
    // Retain the legacy library lock throughout a directory-layout transition.
    retained_lock: Option<Box<FileLock>>,
}

impl FileLock {
    /// Whether `path` still names the file this lock is held on.
    pub(crate) fn is_current(&self, path: &Path) -> bool {
        is_path_inode(&self.file, path)
    }

    pub(crate) fn retain(&mut self, previous: Option<FileLock>) {
        self.retained_lock = previous.map(Box::new);
    }

    /// Attempts to acquire an exclusive advisory lock on `path`.
    ///
    /// Returns `Some(FileLock)` if the lock was granted, or `None` if another
    /// live process already holds it. The lock is released automatically when the
    /// returned value is dropped.
    ///
    /// A granted lock is verified against the path before being returned: flock
    /// binds to the inode behind the handle, so a contender can win a lock on an
    /// inode that was renamed away (see [`write_locked`]) between its open and
    /// its flock. On mismatch the stale lock is dropped and acquisition retries
    /// on whatever the path names now.
    pub fn try_acquire(path: PathBuf) -> Option<Self> {
        loop {
            let file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path)
                .ok()?;

            lock_exclusive(&file).ok()?;

            if is_path_inode(&file, &path) {
                return Some(Self {
                    file,
                    retained_lock: None,
                });
            }
            // Stale: the path was renamed-over while we acquired. Drop (which
            // releases the lock) and retry on the new inode.
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // Closing the handle still releases the lock if this fails.
        unlock(&self.file);
    }
}

#[cfg(not(target_os = "ios"))]
fn lock_exclusive(file: &File) -> std::io::Result<()> {
    file.try_lock_exclusive()
}

#[cfg(not(target_os = "ios"))]
fn unlock(file: &File) {
    // Closing the handle still releases the lock if this fails.
    let _ = FileExt::unlock(file);
}

#[cfg(target_os = "ios")]
use in_process::{lock_exclusive, unlock};

/// Locks for iOS, which can end an app that holds a file lock while it is suspended. No
/// other process runs Xaga on the app's files there, so the holders in this one suffice.
#[cfg(any(target_os = "ios", all(unix, test)))]
mod in_process {
    use std::collections::HashSet;
    use std::fs::File;
    use std::io::{Error, ErrorKind, Result};
    use std::os::unix::fs::MetadataExt;
    use std::sync::{LazyLock, Mutex};

    /// The device and inode of each locked file.
    static LOCKED: LazyLock<Mutex<HashSet<(u64, u64)>>> = LazyLock::new(Default::default);

    fn identity(file: &File) -> Result<(u64, u64)> {
        file.metadata()
            .map(|metadata| (metadata.dev(), metadata.ino()))
    }

    pub(super) fn lock_exclusive(file: &File) -> Result<()> {
        let is_new = LOCKED.lock().unwrap().insert(identity(file)?);
        is_new
            .then_some(())
            .ok_or_else(|| Error::from(ErrorKind::WouldBlock))
    }

    pub(super) fn unlock(file: &File) {
        if let Ok(identity) = identity(file) {
            LOCKED.lock().unwrap().remove(&identity);
        }
    }

    #[test]
    fn a_file_has_one_holder_until_it_is_unlocked() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("lock");
        let first = File::create(&path).unwrap();
        let second = File::open(&path).unwrap();
        let other = File::create(directory.path().join("other")).unwrap();
        lock_exclusive(&first).unwrap();
        assert!(lock_exclusive(&second).is_err());
        lock_exclusive(&other).unwrap();
        unlock(&first);
        lock_exclusive(&second).unwrap();
        unlock(&second);
        unlock(&other);
    }
}

/// Whether `file`'s inode is the one `path` currently names. Unix-only
/// identity check; on other platforms this returns `true` (no stable inode
/// identity API) — recorded in the cross-platform spike.
#[cfg(unix)]
fn is_path_inode(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), fs::metadata(path)) {
        (Ok(held), Ok(at_path)) => held.dev() == at_path.dev() && held.ino() == at_path.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn is_path_inode(_file: &File, _path: &Path) -> bool {
    true
}

/// Writes `bytes` to `path` while holding `held` — the lock on `path`'s
/// current inode — and returns the lock on the *new* inode, so the caller's
/// exclusive hold survives the replacement without a gap.
///
/// Protocol (ordering is load-bearing):
/// 1. open `<path>.tmp` *without* truncating — a crashed writer's leftover
///    must not be destroyed before we hold its lock;
/// 2. flock the tmp — always uncontended under the protocol (only the main
///    holder touches the tmp), and required *before* the rename so the path
///    never resolves to an unlocked inode;
/// 3. truncate, write, fsync;
/// 4. rename tmp over `path` — the locked tmp inode becomes the path's inode;
/// 5. fsync the parent (best-effort, as in [`write_atomic`]);
/// 6. release the old inode's lock by dropping `held`.
/// On error the ORIGINAL `held` lock is returned in the `Err` variant, never dropped: every
/// failure is before or at the rename, so the old inode's lock is still valid and exclusion
/// must not be lost (a shared holder — e.g. a concurrent account-lock lease — may still need
/// it). The caller decides whether to retry or release.
pub fn write_locked(
    mut held: FileLock,
    path: &Path,
    bytes: &[u8],
) -> Result<FileLock, (std::io::Error, FileLock)> {
    let tmp_path = {
        let mut name = path
            .file_name()
            .map(|f| f.to_os_string())
            .unwrap_or_default();
        name.push(".tmp");
        match path.parent().filter(|p| !p.as_os_str().is_empty()) {
            Some(parent) => parent.join(name),
            None => PathBuf::from(name),
        }
    };

    // Fallible steps in a closure so any early return hands `held` back instead of dropping it.
    let tmp = match (|| -> std::io::Result<File> {
        let mut tmp = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&tmp_path)?;
        lock_exclusive(&tmp)
            .map_err(|e| std::io::Error::other(format!("tmp lock (protocol violation?): {e}")))?;
        tmp.set_len(0)?;
        tmp.write_all(bytes)?;
        tmp.sync_all()?;
        fs::rename(&tmp_path, path)?;
        Ok(tmp)
    })() {
        Ok(tmp) => tmp,
        Err(e) => return Err((e, held)),
    };

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }

    let retained_lock = held.retained_lock.take();
    drop(held);
    Ok(FileLock {
        file: tmp,
        retained_lock,
    })
}
