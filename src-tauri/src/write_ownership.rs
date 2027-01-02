//! Reconciles library write ownership when the main window regains focus.
//! See docs/architecture/runtime/single_writer_library_lock.md.

use std::sync::atomic::Ordering;

use tauri::Manager;
use xaga_core::embeddings::EmbeddingService;
use xaga_core::events::DomainEvent;
use xaga_core::library::{self, LibraryReadOnlyCause, LibraryStatus, LibraryVersion};
use xaga_core::library_writer::LibraryWriter;

use crate::commands::library::UpgradeState;
use crate::{AppState, EmbeddingStartupState};

/// The progress of an unfinished build that the new writer took over.
type BuildProgress = tokio::sync::watch::Receiver<xaga_core::embeddings::RebuildProgress>;

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Unchanged,
    /// A writer and, with indexing on, its recovered service are installed.
    Acquired,
    /// Write services are torn down. `restart_indexing` is set when read access to
    /// the index still has to be established.
    Lost {
        restart_indexing: bool,
    },
    /// The saved indexing preference changed while read-only.
    IndexingPreferenceChanged,
}

pub(crate) fn on_focus(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let version = &app.package_info().version;
        let version = LibraryVersion::new(version.major, version.minor);
        let Some((_transition, outcome)) = reconcile_if_idle(&state, version, |service, build| {
            crate::startup::forward_service_events(&app, service);
            if let Some(progress) = build {
                crate::commands::index_rebuild::track(&app, progress);
            }
        })
        .await
        else {
            return;
        };
        match outcome {
            Outcome::Unchanged => return,
            Outcome::Acquired => {
                let status = state.embedding_startup_state.read().unwrap().clone();
                crate::startup::emit_embedding_status(&app, status);
                if let Some(writer) = state.writer() {
                    crate::startup::forward_tag_updates(&app, &writer);
                    if state.document_indexing() {
                        crate::startup::resume_tag_renames(&app, writer);
                    }
                }
            }
            Outcome::Lost { restart_indexing } => {
                if restart_indexing {
                    restart_read_only_indexing(&app);
                }
            }
            Outcome::IndexingPreferenceChanged => {
                restart_read_only_indexing(&app);
            }
        }
        publish(&app);
    });
}

/// Starts index access for a read-only instance without repeating the startup choice.
fn restart_read_only_indexing(app: &tauri::AppHandle) {
    let settings_path = match crate::settings::settings_path() {
        Ok(path) => path,
        Err(error) => {
            log::error!("write ownership: settings path unavailable: {error}");
            return;
        }
    };
    app.state::<AppState>().read_only_startup.notify_one();
    crate::startup::start_document_indexing(app, settings_path);
}

fn publish(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let writable = !state.is_library_read_only();
    #[cfg(desktop)]
    {
        if let Err(error) = crate::desktop::library_menu::update_imports(app, writable) {
            log::warn!("update import menu: {error}");
        }
        if let Err(error) =
            crate::desktop::favorites_menu::set_visible(app, state.document_indexing())
        {
            log::warn!("update Favorites menu: {error}");
        }
    }
    crate::events::emit_domain(
        app,
        DomainEvent::LibraryModeChanged {
            is_library_read_only: !writable,
        },
    );
    // Index reads and memberships may differ under the new mode. With indexing off,
    // this event would make the UI request index data and report errors.
    if state.document_indexing() {
        crate::events::emit_domain(app, DomainEvent::EmbeddingChanged);
    }
    crate::library_index::publish_status(app);
}

/// Skips the focus when a transition is already running. The returned guard keeps
/// later transitions out while the caller announces the outcome.
async fn reconcile_if_idle(
    state: &AppState,
    version: LibraryVersion,
    install: impl FnOnce(&EmbeddingService, Option<BuildProgress>),
) -> Option<(tokio::sync::MutexGuard<'_, ()>, Outcome)> {
    let transition = state.indexing_transition.try_lock().ok()?;
    let outcome = reconcile(state, version, install).await;
    Some((transition, outcome))
}

/// The caller holds `indexing_transition`.
async fn reconcile(
    state: &AppState,
    version: LibraryVersion,
    install: impl FnOnce(&EmbeddingService, Option<BuildProgress>),
) -> Outcome {
    if state.shutdown_started.load(Ordering::SeqCst)
        || matches!(
            *state.library_upgrade.lock().unwrap(),
            UpgradeState::Running { .. } | UpgradeState::Succeeded { .. }
        )
        || matches!(
            state.embedding_startup_state.read().unwrap().state,
            EmbeddingStartupState::Loading
                | EmbeddingStartupState::AwaitingLibraryChoice
                | EmbeddingStartupState::Initializing
        )
    {
        return Outcome::Unchanged;
    }
    match state.writer() {
        Some(writer) if writer.is_ownership_valid() => Outcome::Unchanged,
        Some(writer) => release_lost(state, writer).await,
        None if state.write_reacquisition_eligible.load(Ordering::SeqCst) => {
            acquire(state, version, install).await
        }
        None => Outcome::Unchanged,
    }
}

async fn release_lost(state: &AppState, writer: LibraryWriter) -> Outcome {
    log::warn!("write ownership: the library lock no longer matches; becoming read-only");
    // Stop admitting writes before waiting on anything.
    state.library.write().unwrap().writer = None;
    state
        .write_reacquisition_eligible
        .store(true, Ordering::SeqCst);
    writer.abort().await;

    // Initialization still waiting (for example, on a model download) holds the
    // lost lock and writer; end it so teardown completes.
    let initialization = state.embedding_initialization.lock().unwrap().take();
    let interrupted = match initialization {
        Some(initialization) if !initialization.inner().is_finished() => {
            initialization.abort();
            let _ = initialization.await;
            true
        }
        _ => false,
    };
    let service = state.embedding_service.lock().unwrap().take();
    let had_service = service.is_some();
    if let Some(service) = service {
        service.shutdown().await;
    }
    if had_service {
        reopen_read_handle(state).await;
    }
    Outcome::Lost {
        restart_indexing: interrupted && state.document_indexing(),
    }
}

/// Replaces the handle of a service that was taken down, whose connection was the writer's.
async fn reopen_read_handle(state: &AppState) {
    state.open_index_reader(false).await;
}

async fn acquire(
    state: &AppState,
    version: LibraryVersion,
    install: impl FnOnce(&EmbeddingService, Option<BuildProgress>),
) -> Outcome {
    let location = state.library_location();
    let path = location.root().to_owned();
    let compatible = LibraryStatus::read(&path, version, false).read_only_cause
        == Some(LibraryReadOnlyCause::LockUnavailable);
    if !compatible {
        return Outcome::Unchanged;
    }
    // The query model is present once it has loaded. The startup state can still be
    // unavailable when only the index could not be opened, which the writer can create.
    let model = state.embedding_query_model.lock().unwrap().clone();
    let model_ready = model.is_some();
    if state.document_indexing() && !model_ready {
        return Outcome::Unchanged;
    }

    // One nonblocking attempt; `open` rechecks compatibility under the lock.
    let lock = match library::open(&location, version) {
        Ok(Some(lock)) => lock,
        Ok(None) => return Outcome::Unchanged,
        Err(error) => {
            log::warn!("write ownership: library could not be opened for writing: {error}");
            return Outcome::Unchanged;
        }
    };
    let writer = LibraryWriter::start(location.clone(), lock);
    // The previous writer may have changed the preference.
    let document_indexing = crate::startup::library_document_indexing(&path);
    if document_indexing && !model_ready {
        writer.shutdown().await;
        state.library.write().unwrap().document_indexing = true;
        return Outcome::IndexingPreferenceChanged;
    }
    if let Err(error) = writer.resume_trash_deletions().await {
        log::error!("write ownership: could not resume Empty Trash: {error}");
        writer.shutdown().await;
        return Outcome::Unchanged;
    }
    if let Err(error) = writer.resume_smart_folders().await {
        // As at startup, the journal stays for the next Smart Folder change.
        log::error!("write ownership: could not finish a Smart Folder change: {error}");
    }

    let service = match model.filter(|_| document_indexing) {
        Some(model) => {
            let service = match EmbeddingService::start_with_model(writer.clone(), model).await {
                Ok(service) => service,
                Err(error) => {
                    log::error!("write ownership: embedding service failed: {error}");
                    writer.shutdown().await;
                    return Outcome::Unchanged;
                }
            };
            let build = service.unfinished_build(&location).await;
            let mut recovery = service.enqueue_recovery(path.clone(), build);
            let progress = recovery.progress.take();
            let reconciled = tokio::select! {
                reconciled = recovery.reconciled() => reconciled,
                () = state.shutdown_requested.notified() => false,
            };
            if !reconciled {
                log::warn!("write ownership: recovery did not finish; remaining read-only");
                service.shutdown().await;
                writer.shutdown().await;
                reopen_read_handle(state).await;
                return Outcome::Unchanged;
            }
            Some((service, progress))
        }
        None => None,
    };
    if !writer.is_ownership_valid() || state.shutdown_started.load(Ordering::SeqCst) {
        let had_service = service.is_some();
        if let Some((service, _)) = service {
            service.shutdown().await;
        }
        writer.shutdown().await;
        if had_service {
            reopen_read_handle(state).await;
        }
        return Outcome::Unchanged;
    }

    match service {
        Some((service, build)) => {
            install(&service, build);
            state.install_service_index(service.read_handle());
            *state.embedding_service.lock().unwrap() = Some(service);
            *state.embedding_startup_state.write().unwrap() =
                EmbeddingStartupState::Available.into();
        }
        None => {
            state.close_index();
            state.embedding_query_model.lock().unwrap().take();
            *state.embedding_startup_state.write().unwrap() =
                EmbeddingStartupState::Disabled.into();
        }
    }
    let mut library = state.library.write().unwrap();
    library.document_indexing = document_indexing;
    library.writer = Some(writer);
    Outcome::Acquired
}

#[cfg(test)]
mod tests {
    use super::*;
    use xaga_core::library::LibraryLocation;

    fn version() -> LibraryVersion {
        LibraryVersion::new(0, 24)
    }

    /// A started, read-only instance with indexing off, eligible to acquire.
    fn read_only_state(path: &std::path::Path) -> AppState {
        drop(
            library::open(&LibraryLocation::local(path), version())
                .unwrap()
                .unwrap(),
        );
        let state = crate::test_app_state::test_state(path.to_path_buf());
        state.library.write().unwrap().document_indexing = false;
        let lock = library::acquire_lock(&LibraryLocation::local(path)).unwrap();
        let writer = LibraryWriter::start(LibraryLocation::local(path), lock);
        tauri::async_runtime::block_on(async {
            writer
                .set_document_indexing(version(), false)
                .await
                .unwrap();
            writer.shutdown().await;
        });
        state
            .write_reacquisition_eligible
            .store(true, Ordering::SeqCst);
        state
    }

    fn check(state: &AppState) -> Outcome {
        tauri::async_runtime::block_on(reconcile(state, version(), |_, _| {}))
    }

    #[test]
    fn contention_stays_read_only_until_the_other_writer_exits() {
        let dir = tempfile::tempdir().unwrap();
        let state = read_only_state(dir.path());
        let other = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        assert_eq!(check(&state), Outcome::Unchanged);
        assert!(state.is_library_read_only());

        // A change another writer left unfinished is completed on acquisition.
        let journal = dir.path().join("metadata/smart-folder-journal.json");
        std::fs::write(&journal, r#"{"action":"delete","id":"absent"}"#).unwrap();

        drop(other);
        assert_eq!(check(&state), Outcome::Acquired);
        assert!(!state.is_library_read_only());
        assert!(!journal.exists());
        assert!(state.embeddings_read.lock().unwrap().is_err());
        assert!(!library::index_path(&LibraryLocation::local(dir.path())).exists());
        // Valid ownership is retained across later focus events.
        assert_eq!(check(&state), Outcome::Unchanged);
        assert!(!state.is_library_read_only());
        tauri::async_runtime::block_on(crate::drain_and_release_writer(&state.library));
    }

    #[test]
    fn a_focus_during_another_transition_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let state = read_only_state(dir.path());
        let run = || {
            tauri::async_runtime::block_on(async {
                reconcile_if_idle(&state, version(), |_, _| {})
                    .await
                    .map(|(_, outcome)| outcome)
            })
        };
        let running = state.indexing_transition.try_lock().unwrap();
        assert_eq!(run(), None);
        assert!(state.is_library_read_only());
        drop(running);
        assert_eq!(run(), Some(Outcome::Acquired));
        tauri::async_runtime::block_on(crate::drain_and_release_writer(&state.library));
    }

    #[cfg(unix)]
    #[test]
    fn lost_ownership_disables_writes_and_a_later_focus_reacquires() {
        let dir = tempfile::tempdir().unwrap();
        let state = read_only_state(dir.path());
        assert_eq!(check(&state), Outcome::Acquired);
        let retained = state.writer().unwrap();

        std::fs::remove_file(dir.path().join(".xaga").join("xaga.lock")).unwrap();
        assert_eq!(
            check(&state),
            Outcome::Lost {
                restart_indexing: false
            }
        );
        assert!(state.is_library_read_only());
        assert!(
            tauri::async_runtime::block_on(
                retained.save_pdf("https://example.com/late.pdf".into(), None)
            )
            .is_err()
        );
        assert_eq!(check(&state), Outcome::Acquired);
        tauri::async_runtime::block_on(crate::drain_and_release_writer(&state.library));
    }

    #[test]
    fn ineligible_incompatible_starting_and_closing_instances_do_not_acquire() {
        let dir = tempfile::tempdir().unwrap();
        let state = read_only_state(dir.path());

        state
            .write_reacquisition_eligible
            .store(false, Ordering::SeqCst);
        assert_eq!(check(&state), Outcome::Unchanged);
        state
            .write_reacquisition_eligible
            .store(true, Ordering::SeqCst);

        for startup in [
            EmbeddingStartupState::Loading,
            EmbeddingStartupState::AwaitingLibraryChoice,
            EmbeddingStartupState::Initializing,
        ] {
            *state.embedding_startup_state.write().unwrap() = startup.into();
            assert_eq!(check(&state), Outcome::Unchanged);
        }
        *state.embedding_startup_state.write().unwrap() = EmbeddingStartupState::Disabled.into();

        let newer = LibraryVersion::new(0, 25);
        assert_eq!(
            tauri::async_runtime::block_on(reconcile(&state, newer, |_, _| {})),
            Outcome::Unchanged
        );

        // Indexing on without a ready model takes no lock.
        state.library.write().unwrap().document_indexing = true;
        assert_eq!(check(&state), Outcome::Unchanged);
        assert!(library::acquire_lock(&LibraryLocation::local(dir.path())).is_some());
        state.library.write().unwrap().document_indexing = false;

        state.shutdown_started.store(true, Ordering::SeqCst);
        assert_eq!(check(&state), Outcome::Unchanged);
        assert!(state.is_library_read_only());
    }

    /// Indexed acquisition runs real recovery, so these need the installed model.
    #[cfg(unix)]
    #[test]
    #[ignore = "requires the installed embedding model"]
    fn indexed_acquisition_waits_for_complete_recovery_and_yields_to_shutdown() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        drop(
            library::open(&LibraryLocation::local(dir.path()), version())
                .unwrap()
                .unwrap(),
        );
        let state = crate::test_app_state::test_state(dir.path().to_path_buf());
        state
            .write_reacquisition_eligible
            .store(true, Ordering::SeqCst);
        *state.embedding_query_model.lock().unwrap() = Some(
            tauri::async_runtime::block_on(xaga_core::embeddings::load_default_embedder()).unwrap(),
        );
        // A library without an index leaves the read-only startup state unavailable.
        *state.embedding_startup_state.write().unwrap() = EmbeddingStartupState::Unavailable.into();
        let released = |state: &AppState| {
            assert!(state.is_library_read_only());
            assert!(state.embedding_service.lock().unwrap().is_none());
            assert!(library::acquire_lock(&LibraryLocation::local(dir.path())).is_some());
        };

        // A service that cannot start leaves no lock held.
        std::fs::write(
            library::index_path(&LibraryLocation::local(dir.path())),
            "not a database",
        )
        .unwrap();
        assert_eq!(check(&state), Outcome::Unchanged);
        released(&state);
        std::fs::remove_file(library::index_path(&LibraryLocation::local(dir.path()))).unwrap();

        let topics = library::topics_dir(dir.path());
        std::fs::create_dir_all(&topics).unwrap();
        let original = std::fs::metadata(&topics).unwrap().permissions();
        std::fs::set_permissions(&topics, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(check(&state), Outcome::Unchanged);
        std::fs::set_permissions(&topics, original).unwrap();
        released(&state);

        state.shutdown_requested.notify_one();
        assert_eq!(check(&state), Outcome::Unchanged);
        released(&state);

        assert_eq!(check(&state), Outcome::Acquired);
        assert!(state.embedding_service.lock().unwrap().is_some());
        assert_eq!(
            state.embedding_startup_state.read().unwrap().state,
            EmbeddingStartupState::Available
        );

        std::fs::remove_file(dir.path().join(".xaga").join("xaga.lock")).unwrap();
        assert_eq!(
            check(&state),
            Outcome::Lost {
                restart_indexing: false
            }
        );
        assert!(state.is_library_read_only());
        assert!(state.embedding_service.lock().unwrap().is_none());
        assert!(state.embeddings_read.lock().unwrap().is_ok());
    }
}
