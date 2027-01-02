//! Replaces the open library without restarting Xaga.
//! See docs/architecture/runtime/single_writer_library_lock.md.

use std::path::Path;
use std::sync::atomic::Ordering;

use xaga_core::library::{LibraryLocation, LibraryReadOnlyCause, LibraryStatus, LibraryVersion};
use xaga_core::library_writer::LibraryWriter;

use crate::commands::library::UpgradeState;
use crate::startup::{library_document_indexing, library_writer_for_startup};
use crate::{AppState, EmbeddingStartupState, LibraryHandle};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum SwitchError {
    /// The open library is being upgraded, or Xaga is closing.
    #[error("a library upgrade or shutdown is in progress")]
    Busy,
    /// The folder is not a library that this version can open.
    #[error("the library cannot be opened by this version")]
    Unsupported,
}

/// Closes the open library and opens the one at `target`. The target is checked first, so
/// a library that cannot be opened leaves the current one as it was.
///
/// Saves in progress finish in the old library. Later writes through its writer are
/// refused, and never reach the new library.
///
/// The caller holds `indexing_transition`, and starts indexing and announces the library
/// afterward.
pub(crate) async fn replace_library(
    state: &AppState,
    target: &Path,
    version: LibraryVersion,
) -> Result<(), SwitchError> {
    if state.shutdown_started.load(Ordering::SeqCst)
        || matches!(
            *state.library_upgrade.lock().unwrap(),
            UpgradeState::Running { .. } | UpgradeState::Succeeded { .. }
        )
    {
        return Err(SwitchError::Busy);
    }
    if LibraryStatus::read(target, version, false).open_blocked {
        return Err(SwitchError::Unsupported);
    }

    let _reads = state.indexing_reads.write().await;
    close_library(state).await;

    let location = LibraryLocation::local(target);
    let writer = open_writer(&location, version).await;
    state.write_reacquisition_eligible.store(
        LibraryStatus::read(target, version, writer.is_some()).read_only_cause
            == Some(LibraryReadOnlyCause::LockUnavailable),
        Ordering::SeqCst,
    );
    // A failed upgrade belongs to the library that was closed.
    *state.library_upgrade.lock().unwrap() = UpgradeState::default();
    *state.library.write().unwrap() = LibraryHandle {
        document_indexing: library_document_indexing(target),
        location,
        writer,
    };
    Ok(())
}

/// Leaves no writer, service, or index connection on the open library.
async fn close_library(state: &AppState) {
    // Startup can wait indefinitely for a model download, so it is ended, not joined.
    let initialization = state.embedding_initialization.lock().unwrap().take();
    if let Some(initialization) = initialization {
        initialization.abort();
        let _ = initialization.await;
    }
    let service = state.embedding_service.lock().unwrap().take();
    if let Some(service) = service {
        service.shutdown().await;
    }
    crate::shutdown::drain_and_release_writer(&state.library).await;
    state.close_index();
    *state.waiting_build.write().unwrap() = None;
    *state.index_rebuild.write().unwrap() = Default::default();
    *state.published_index_status.lock().unwrap() = None;
    *state.embedding_startup_state.write().unwrap() = EmbeddingStartupState::Loading.into();
}

/// As at startup, a library that cannot be opened for writing opens read-only.
async fn open_writer(location: &LibraryLocation, version: LibraryVersion) -> Option<LibraryWriter> {
    let (writer, error) = library_writer_for_startup(location, version);
    if let Some(error) = error {
        log::error!("library switch: opening read-only: {error}");
    }
    let writer = writer?;
    if let Err(error) = writer.resume_trash_deletions().await {
        log::error!("library switch: could not resume Empty Trash: {error}");
        writer.shutdown().await;
        return None;
    }
    if let Err(error) = writer.resume_smart_folders().await {
        // As at startup, the journal stays for the next Smart Folder change.
        log::error!("library switch: could not finish a Smart Folder change: {error}");
    }
    Some(writer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xaga_core::library::{self, acquire_lock, entry_path};
    use xaga_core::library_writer::{Tier, WriterError};

    const ENTRY: &str = "abcdef123456";

    fn version() -> LibraryVersion {
        LibraryVersion::new(0, 24)
    }

    fn new_library() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        drop(
            library::open(&LibraryLocation::local(dir.path()), version())
                .unwrap()
                .unwrap(),
        );
        dir
    }

    /// A started app with `dir` open for writing.
    async fn writable_state(dir: &Path) -> AppState {
        let state = crate::test_app_state::test_state(dir.to_path_buf());
        let writer = open_writer(&LibraryLocation::local(dir), version()).await;
        assert!(writer.is_some());
        state.library.write().unwrap().writer = writer;
        state
    }

    fn is_locked(dir: &Path) -> bool {
        acquire_lock(&LibraryLocation::local(dir)).is_none()
    }

    async fn save(writer: &LibraryWriter) -> Result<(), WriterError> {
        writer
            .save_article(
                Tier::Interactive,
                ENTRY.into(),
                "https://example.com/test".into(),
                "Title".into(),
                None,
                None,
                None,
                None,
                "saved text".into(),
                Default::default(),
            )
            .await
            .map(drop)
    }

    #[tokio::test]
    async fn moves_write_access_to_the_new_library() {
        let (old, new) = (new_library(), new_library());
        let state = writable_state(old.path()).await;
        assert!(is_locked(old.path()));

        replace_library(&state, new.path(), version())
            .await
            .unwrap();

        assert_eq!(state.library_path(), new.path());
        assert!(!is_locked(old.path()));
        assert!(is_locked(new.path()));
        save(&state.writer().unwrap()).await.unwrap();
        assert!(entry_path(new.path(), ENTRY).exists());
        assert!(!entry_path(old.path(), ENTRY).exists());
    }

    #[tokio::test]
    async fn a_save_in_progress_finishes_in_the_old_library_and_a_later_one_is_refused() {
        let (old, new) = (new_library(), new_library());
        let state = writable_state(old.path()).await;
        let old_writer = state.writer().unwrap();
        // Keeps the old writer open until the save has been submitted.
        let submitting = old_writer.defer_shutdown().await;

        let switching = replace_library(&state, new.path(), version());
        let saving = async {
            let saved = save(&old_writer).await;
            drop(submitting);
            saved
        };
        let (switched, saved) = tokio::join!(switching, saving);
        switched.unwrap();
        saved.unwrap();
        assert!(entry_path(old.path(), ENTRY).exists());

        std::fs::remove_file(entry_path(old.path(), ENTRY)).unwrap();
        assert!(save(&old_writer).await.is_err());
        assert!(!entry_path(old.path(), ENTRY).exists());
        assert!(!entry_path(new.path(), ENTRY).exists());
    }

    #[tokio::test]
    async fn a_library_that_cannot_open_leaves_the_current_one_writable() {
        let old = new_library();
        let not_a_library = tempfile::tempdir().unwrap();
        let state = writable_state(old.path()).await;

        for target in [not_a_library.path(), &not_a_library.path().join("missing")] {
            assert_eq!(
                replace_library(&state, target, version()).await,
                Err(SwitchError::Unsupported)
            );
        }

        assert_eq!(state.library_path(), old.path());
        save(&state.writer().unwrap()).await.unwrap();
        assert!(entry_path(old.path(), ENTRY).exists());
        assert_eq!(std::fs::read_dir(not_a_library.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn a_library_open_elsewhere_opens_read_only_and_can_become_writable() {
        let (old, new) = (new_library(), new_library());
        let state = writable_state(old.path()).await;
        let _elsewhere = acquire_lock(&LibraryLocation::local(new.path())).unwrap();

        replace_library(&state, new.path(), version())
            .await
            .unwrap();

        assert_eq!(state.library_path(), new.path());
        assert!(state.writer().is_none());
        assert!(state.write_reacquisition_eligible.load(Ordering::SeqCst));
        assert!(!is_locked(old.path()));
    }

    #[tokio::test]
    async fn does_not_wait_for_a_startup_that_waits_for_a_model() {
        let (old, new) = (new_library(), new_library());
        let state = writable_state(old.path()).await;
        *state.embedding_initialization.lock().unwrap() =
            Some(tauri::async_runtime::spawn(std::future::pending()));

        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            replace_library(&state, new.path(), version()),
        )
        .await
        .expect("the switch must not wait for the model")
        .unwrap();
        assert_eq!(state.library_path(), new.path());
    }

    #[tokio::test]
    async fn does_not_interrupt_an_upgrade_or_shutdown() {
        let (old, new) = (new_library(), new_library());
        let state = writable_state(old.path()).await;
        *state.library_upgrade.lock().unwrap() = UpgradeState::Running { progress: None };
        assert_eq!(
            replace_library(&state, new.path(), version()).await,
            Err(SwitchError::Busy)
        );
        *state.library_upgrade.lock().unwrap() = UpgradeState::default();
        state.shutdown_started.store(true, Ordering::SeqCst);
        assert_eq!(
            replace_library(&state, new.path(), version()).await,
            Err(SwitchError::Busy)
        );
        assert_eq!(state.library_path(), old.path());
        assert!(state.writer().is_some());
    }
}
