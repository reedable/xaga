//! One log directory per run, so that a run can delete its own log without
//! touching the log of another Xaga process.
//!
//! A normal shutdown deletes the run's log. A run that crashed leaves its log
//! behind; the next run keeps the newest one until its own normal shutdown.
//! Each run holds a lock inside its directory, which is how another process
//! tells a running log from a leftover one.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use tauri::Manager;
use xaga_core::fs::FileLock;

const RUN_LOCK: &str = "run.lock";
const STARTUP_LOCK: &str = ".startup.lock";

struct HeldRun {
    directory: PathBuf,
    // Held until the directory is gone, so no other process treats it as leftover.
    _lock: FileLock,
}

impl HeldRun {
    fn try_hold(directory: PathBuf) -> Option<Self> {
        let lock = FileLock::try_acquire(directory.join(RUN_LOCK))?;
        Some(Self {
            directory,
            _lock: lock,
        })
    }

    fn delete(self) -> io::Result<()> {
        fs::remove_dir_all(&self.directory)
    }
}

pub(crate) struct RunLog {
    current: HeldRun,
    /// The newest log left by a run that did not shut down normally.
    crashed: Option<HeldRun>,
}

impl RunLog {
    /// Deletes leftover logs, keeping the newest crash, and creates this run's directory.
    pub(crate) fn start(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        // Another process may have created its directory without having locked it yet.
        let startup = acquire_startup_lock(root);
        let crashed = if startup.is_some() { sweep(root) } else { None };
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros();
        let directory = root.join(format!("{started:020}-{}", std::process::id()));
        fs::create_dir(&directory)?;
        let current = HeldRun::try_hold(directory)
            .ok_or_else(|| io::Error::other("cannot lock the log directory"))?;
        Ok(Self { current, crashed })
    }

    pub(crate) fn directory(&self) -> &Path {
        &self.current.directory
    }

    /// Deletes this run's log and the crash log it kept.
    fn finish(self) {
        // A log that cannot be deleted looks like a crash to the next run, which retries.
        for run in [Some(self.current), self.crashed].into_iter().flatten() {
            if let Err(error) = run.delete() {
                eprintln!("could not delete a log directory: {}", error.kind());
            }
        }
    }
}

fn acquire_startup_lock(root: &Path) -> Option<FileLock> {
    for _ in 0..50 {
        if let Some(lock) = FileLock::try_acquire(root.join(STARTUP_LOCK)) {
            return Some(lock);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

fn is_run_directory(name: &str) -> bool {
    name.split_once('-').is_some_and(|(started, process)| {
        [started, process]
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

/// Logs from before each run had its own directory: `Xaga.log` and its rotated copies.
fn is_shared_log(name: &str) -> bool {
    name == "Xaga.log"
        || (name.starts_with("Xaga_") && (name.ends_with(".log") || name.ends_with(".log.bak")))
}

/// Deletes leftover logs and returns the newest run that did not shut down normally.
fn sweep(root: &Path) -> Option<HeldRun> {
    let mut leftover = Vec::new();
    for entry in fs::read_dir(root).ok()?.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() && is_shared_log(name) {
            let _ = fs::remove_file(entry.path());
        } else if kind.is_dir() && is_run_directory(name) {
            // A running process holds its lock, so its log is skipped.
            leftover.extend(HeldRun::try_hold(entry.path()));
        }
    }
    leftover.sort_by(|a, b| a.directory.cmp(&b.directory));
    let newest = leftover.pop();
    for run in leftover {
        let _ = run.delete();
    }
    newest
}

struct CurrentRunLog(Mutex<Option<RunLog>>);

pub(crate) fn manage<R: tauri::Runtime>(app: &impl Manager<R>, run: RunLog) {
    app.manage(CurrentRunLog(Mutex::new(Some(run))));
}

/// Call last in a normal shutdown, before starting a successor or exiting.
pub(crate) fn finish<R: tauri::Runtime>(app: &impl Manager<R>) {
    let Some(state) = app.try_state::<CurrentRunLog>() else {
        return;
    };
    let run = state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take();
    if let Some(run) = run {
        run.finish();
    }
}

/// Removes URLs and hash-derived IDs from a line before it is written to disk.
/// Call sites must not log them; this also covers text inside third-party errors.
pub(crate) fn redact(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(separator) = rest.find("://") {
        let scheme = rest[..separator]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
            .map_or(0, |index| {
                index + rest[index..].chars().next().map_or(1, char::len_utf8)
            });
        out.push_str(&redact_ids(&rest[..scheme]));
        out.push_str("[url omitted]");
        let after = &rest[separator + 3..];
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '\\'))
            .unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(&redact_ids(rest));
    out
}

/// Entry, Feed, and image names are the first 12 hexadecimal digits of a URL's hash.
fn redact_ids(text: &str) -> String {
    let is_word = |c: char| c.is_ascii_alphanumeric();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let word = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
        let (head, tail) = rest.split_at(word);
        let is_id = head.len() == 12
            && head
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        out.push_str(if is_id { "[id omitted]" } else { head });
        let gap = tail.find(is_word).unwrap_or(tail.len());
        out.push_str(&tail[..gap]);
        rest = &tail[gap..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(run: &RunLog, text: &str) {
        fs::write(run.directory().join("Xaga.log"), text).unwrap();
    }

    /// Dropping without `finish` releases the lock and leaves the files, as a crash does.
    fn crash(run: RunLog) -> PathBuf {
        let directory = run.directory().to_owned();
        drop(run);
        directory
    }

    fn runs(root: &Path) -> usize {
        fs::read_dir(root)
            .unwrap()
            .flatten()
            .filter(|entry| is_run_directory(entry.file_name().to_str().unwrap()))
            .count()
    }

    #[test]
    fn normal_shutdown_deletes_the_log() {
        let root = tempfile::tempdir().unwrap();
        let run = RunLog::start(root.path()).unwrap();
        write(&run, "line");
        run.finish();
        assert_eq!(runs(root.path()), 0);
    }

    #[test]
    fn crash_log_survives_the_next_run_and_is_deleted_when_it_ends() {
        let root = tempfile::tempdir().unwrap();
        let first = RunLog::start(root.path()).unwrap();
        write(&first, "crash details");
        let first = crash(first);

        let next = RunLog::start(root.path()).unwrap();
        assert_eq!(
            fs::read_to_string(first.join("Xaga.log")).unwrap(),
            "crash details"
        );
        next.finish();
        assert_eq!(runs(root.path()), 0);
    }

    #[test]
    fn only_the_newest_crash_is_kept() {
        let root = tempfile::tempdir().unwrap();
        let first = crash(RunLog::start(root.path()).unwrap());
        let second = crash(RunLog::start(root.path()).unwrap());
        let next = RunLog::start(root.path()).unwrap();
        assert!(!first.exists());
        assert!(second.exists());
        next.finish();
    }

    #[test]
    fn another_running_process_keeps_its_log() {
        let root = tempfile::tempdir().unwrap();
        // Separate handles conflict within one process, as they do between two.
        let other = RunLog::start(root.path()).unwrap();
        write(&other, "still running");
        let run = RunLog::start(root.path()).unwrap();
        assert!(run.crashed.is_none());
        run.finish();
        assert_eq!(
            fs::read_to_string(other.directory().join("Xaga.log")).unwrap(),
            "still running"
        );
        other.finish();
    }

    #[test]
    fn shared_logs_from_earlier_versions_are_deleted_and_other_files_stay() {
        let root = tempfile::tempdir().unwrap();
        for name in ["Xaga.log", "Xaga_2026-12-01_10-00-00.log", "notes.txt"] {
            fs::write(root.path().join(name), "text").unwrap();
        }
        fs::create_dir(root.path().join("kept")).unwrap();
        let run = RunLog::start(root.path()).unwrap();
        assert!(!root.path().join("Xaga.log").exists());
        assert!(!root.path().join("Xaga_2026-12-01_10-00-00.log").exists());
        assert!(root.path().join("notes.txt").exists());
        assert!(root.path().join("kept").exists());
        run.finish();
    }

    #[test]
    fn redaction_removes_urls_and_ids_and_keeps_the_failure() {
        for (line, expected) in [
            (
                "HTTP error fetching https://example.org/feed?key=1: timed out",
                "HTTP error fetching [url omitted] timed out",
            ),
            (
                r#"{"downloadUrl":"https://example.org/a","success":true}"#,
                r#"{"downloadUrl":"[url omitted]","success":true}"#,
            ),
            (
                "failed (https://a.example/x) then feed://b.example",
                "failed ([url omitted] then [url omitted]",
            ),
            (
                "article 0123456789ab: not found",
                "article [id omitted]: not found",
            ),
            (
                "recovery: 12 topics, café “x” — 100200300400500",
                "recovery: 12 topics, café “x” — 100200300400500",
            ),
        ] {
            assert_eq!(redact(line), expected);
        }
    }
}
