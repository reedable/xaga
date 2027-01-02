//! Deletes the library index and builds a new one from the library files.
//! See docs/architecture/runtime/crash_consistency.md#index-rebuild.

use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{AppHandle, Manager, State};
use tokio::sync::watch;
use xaga_core::embeddings::{
    Embedder, EmbeddingService, EmbeddingsDb, RebuildEstimate, RebuildProgress,
};
use xaga_core::events::DomainEvent;

use super::library::UpgradeState;
use crate::error::AppError;
use crate::events::{self, AppEvent};
use crate::{AppState, EmbeddingStartupState, EmbeddingStartupStatus};

/// What the UI shows about a rebuild. `Failed` stays until the next rebuild starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum RebuildState {
    #[default]
    Idle,
    /// Stopping work on the existing index and deleting it.
    Preparing,
    /// Adding a row for each saved item, which lists and counts need.
    Rows {
        done: usize,
        total: usize,
    },
    /// Computing vectors, which search, related items, and Topics need.
    Vectors {
        done: usize,
        total: usize,
    },
    Failed,
}

impl RebuildState {
    fn is_active(self) -> bool {
        !matches!(self, Self::Idle | Self::Failed)
    }

    /// Whether saved articles may still be missing from the index.
    pub(crate) fn lacks_rows(self) -> bool {
        matches!(self, Self::Preparing | Self::Rows { .. })
    }
}

impl From<RebuildProgress> for RebuildState {
    fn from(progress: RebuildProgress) -> Self {
        match progress {
            RebuildProgress::Rows { done, total } => Self::Rows { done, total },
            RebuildProgress::Vectors { done, total } => Self::Vectors { done, total },
            RebuildProgress::Finished => Self::Idle,
            RebuildProgress::Incomplete => Self::Failed,
        }
    }
}

#[tauri::command]
pub(crate) fn get_index_rebuild(state: State<'_, AppState>) -> RebuildState {
    *state.index_rebuild.read().unwrap()
}

#[tauri::command]
pub(crate) async fn estimate_index_rebuild(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<RebuildEstimate, AppError> {
    Ok(RebuildEstimate::read(&state.library_path()).await?)
}

/// Returns once the existing index is gone and the new one is being filled.
#[tauri::command]
pub(crate) async fn rebuild_index(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), AppError> {
    let result = rebuild(
        &state,
        |rebuild| announce(&app, rebuild),
        |service| crate::startup::forward_service_events(&app, service),
    )
    .await;
    let status = state.embedding_startup_state.read().unwrap().clone();
    crate::startup::emit_embedding_status(&app, status);
    events::emit_domain(&app, DomainEvent::EmbeddingChanged);
    let progress = result?;
    tauri::async_runtime::spawn(async move { report(&app, progress).await });
    Ok(())
}

fn announce(app: &AppHandle, rebuild: RebuildState) {
    events::emit_app(app, AppEvent::IndexRebuildChanged(rebuild));
    crate::library_index::publish_status(app);
}

/// Reports a first build, or a build that Xaga resumed after quitting.
pub(crate) fn track(app: &AppHandle, progress: watch::Receiver<RebuildProgress>) {
    let current = (*progress.borrow()).into();
    publish(&app.state::<AppState>(), current, |rebuild| {
        announce(app, rebuild)
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move { report(&app, progress).await });
}

/// Passes progress to the UI until the rebuild ends or its service stops.
async fn report(app: &AppHandle, mut progress: watch::Receiver<RebuildProgress>) {
    let state = app.state::<AppState>();
    let library = state.library_path();
    let mut had_rows = false;
    loop {
        let current = *progress.borrow_and_update();
        publish(&state, current.into(), |rebuild| announce(app, rebuild));
        let ended = matches!(
            current,
            RebuildProgress::Finished | RebuildProgress::Incomplete
        );
        if ended || (!had_rows && matches!(current, RebuildProgress::Vectors { .. })) {
            had_rows = true;
            events::emit_domain(app, DomainEvent::EmbeddingChanged);
        }
        if ended {
            return;
        }
        // Each item changes the progress; the UI needs only a few updates a second.
        tokio::time::sleep(Duration::from_millis(250)).await;
        let stopped = progress.changed().await.is_err();
        if state.library_path() != library {
            // This build belongs to a library that was replaced.
            return;
        }
        if stopped {
            publish(&state, interrupted(&state), |rebuild| {
                announce(app, rebuild)
            });
            return;
        }
    }
}

/// The service was taken down on purpose when indexing was turned off or write access
/// was lost. A service that is still installed ended by itself.
fn interrupted(state: &AppState) -> RebuildState {
    if state.embedding_service.lock().unwrap().is_some() {
        RebuildState::Failed
    } else {
        RebuildState::Idle
    }
}

fn publish(state: &AppState, rebuild: RebuildState, emit: impl FnOnce(RebuildState)) {
    let previous = std::mem::replace(&mut *state.index_rebuild.write().unwrap(), rebuild);
    if previous != rebuild {
        emit(rebuild);
    }
}

async fn rebuild(
    state: &AppState,
    emit: impl Fn(RebuildState),
    install: impl FnOnce(&EmbeddingService),
) -> Result<watch::Receiver<RebuildProgress>, AppError> {
    // Focus checks, the indexing setting, upgrades, and shutdown hold this too.
    let _transition = state
        .indexing_transition
        .try_lock()
        .map_err(|_| AppError::IndexBusy)?;
    let writer = check_available(state)?;
    let previous = *state.index_rebuild.read().unwrap();
    publish(state, RebuildState::Preparing, &emit);
    let model = match load_model(state).await {
        Ok(model) => model,
        Err(error) => {
            publish(state, previous, &emit);
            return Err(error);
        }
    };

    // Wait for reads of the existing index, and keep new ones out until it is replaced.
    let _reads = state.indexing_reads.write().await;
    let service = state.embedding_service.lock().unwrap().take();
    if let Some(service) = service {
        service.shutdown().await;
    }
    state.close_index();

    let library = state.library_path();
    let deleted = async {
        let estimate = RebuildEstimate::read(&library)
            .await
            .map_err(|error| error.to_string())?;
        writer
            .patch_unfinished_tags()
            .await
            .map_err(|error| error.to_string())?;
        if !writer.is_ownership_valid() || state.shutdown_started.load(Ordering::SeqCst) {
            return Err("write access ended".to_owned());
        }
        let (location, lock) = (state.library_location(), writer.lock());
        tauri::async_runtime::spawn_blocking(move || {
            EmbeddingsDb::delete_index_directory(&location, &lock)
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
        Ok(estimate.records)
    }
    .await;

    // Start the service in either case: on the new index, or again on the existing one.
    let started = EmbeddingService::start_with_model(writer, model).await;
    let progress = match started {
        Ok(service) => {
            install(&service);
            state.install_service_index(service.read_handle());
            *state.embedding_query_model.lock().unwrap() = Some(service.embedder());
            *state.embedding_startup_state.write().unwrap() =
                EmbeddingStartupState::Available.into();
            // A command queues its index change after saving the file. Under this lock,
            // it either saved before recovery reads the files, or finds the new service.
            let mut installed = state.embedding_service.lock().unwrap();
            let progress = match &deleted {
                Ok(records) => Ok(service.rebuild(library, *records)),
                Err(error) => {
                    service.enqueue_recovery(library, None);
                    Err(AppError::IndexNotDeleted(error.clone()))
                }
            };
            *installed = Some(service);
            progress
        }
        Err(error) => {
            log::error!("index rebuild: embedding service failed: {error}");
            state.open_index_reader(true).await;
            *state.embedding_startup_state.write().unwrap() = EmbeddingStartupStatus {
                error: Some(error.to_string()),
                ..EmbeddingStartupState::Unavailable.into()
            };
            Err(match deleted {
                Ok(_) => AppError::IndexNotRebuilt(error.to_string()),
                Err(cause) => AppError::IndexNotDeleted(cause),
            })
        }
    };
    match &progress {
        Ok(progress) => publish(state, (*progress.borrow()).into(), &emit),
        Err(error) => {
            log::error!("index rebuild: {error}");
            // Only a deleted index is incomplete.
            let rebuild = match error {
                AppError::IndexNotDeleted(_) => previous,
                _ => RebuildState::Failed,
            };
            publish(state, rebuild, &emit);
        }
    }
    progress
}

/// Refuses a rebuild while something else is using or changing the index.
fn check_available(state: &AppState) -> Result<xaga_core::library_writer::LibraryWriter, AppError> {
    let writer = super::require_writer(state)?;
    if !state.document_indexing() {
        return Err(AppError::IndexingDisabled);
    }
    let upgrading = matches!(
        *state.library_upgrade.lock().unwrap(),
        UpgradeState::Running { .. } | UpgradeState::Succeeded { .. }
    );
    if upgrading
        || state.shutdown_started.load(Ordering::SeqCst)
        || state.index_rebuild.read().unwrap().is_active()
    {
        return Err(AppError::IndexBusy);
    }
    match state.embedding_startup_state.read().unwrap().state {
        EmbeddingStartupState::Available | EmbeddingStartupState::Unavailable => Ok(writer),
        EmbeddingStartupState::Loading
        | EmbeddingStartupState::AwaitingLibraryChoice
        | EmbeddingStartupState::Initializing
        | EmbeddingStartupState::Downloading
        | EmbeddingStartupState::Validating
        | EmbeddingStartupState::Installing => Err(AppError::IndexBusy),
        other => Err(AppError::SearchModelUnavailable(format!("{other:?}"))),
    }
}

/// The model already in use, or the installed one when startup could not open the index.
async fn load_model(state: &AppState) -> Result<std::sync::Arc<Embedder>, AppError> {
    let loaded = state.embedding_query_model.lock().unwrap().clone();
    match loaded {
        Some(model) => Ok(model),
        None => xaga_core::embeddings::load_default_embedder()
            .await
            .map_err(|error| AppError::SearchModelUnavailable(error.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xaga_core::library::{self, LibraryLocation};
    use xaga_core::library_writer::LibraryWriter;

    /// A writable library with an index that must survive a refused rebuild.
    fn fixture() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let state = crate::test_app_state::test_state(dir.path().to_path_buf());
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        state.library.write().unwrap().writer = Some(LibraryWriter::start(
            LibraryLocation::local(dir.path()),
            lock,
        ));
        std::fs::write(
            library::index_path(&LibraryLocation::local(dir.path())),
            "damaged",
        )
        .unwrap();
        (dir, state)
    }

    async fn refused(state: &AppState) -> AppError {
        rebuild(state, |_| panic!("no progress"), |_| panic!("no service"))
            .await
            .err()
            .expect("the rebuild is refused")
    }

    #[tokio::test]
    async fn a_refused_rebuild_keeps_the_index() {
        let (dir, state) = fixture();

        let transition = state.indexing_transition.lock().await;
        assert!(matches!(refused(&state).await, AppError::IndexBusy));
        drop(transition);

        for active in [
            RebuildState::Preparing,
            RebuildState::Rows { done: 0, total: 1 },
            RebuildState::Vectors { done: 0, total: 1 },
        ] {
            *state.index_rebuild.write().unwrap() = active;
            assert!(matches!(refused(&state).await, AppError::IndexBusy));
        }
        *state.index_rebuild.write().unwrap() = RebuildState::Failed;

        *state.library_upgrade.lock().unwrap() = UpgradeState::Running { progress: None };
        assert!(matches!(refused(&state).await, AppError::IndexBusy));
        *state.library_upgrade.lock().unwrap() = Default::default();

        state.shutdown_started.store(true, Ordering::SeqCst);
        assert!(matches!(refused(&state).await, AppError::IndexBusy));
        state.shutdown_started.store(false, Ordering::SeqCst);

        *state.embedding_startup_state.write().unwrap() =
            EmbeddingStartupState::Initializing.into();
        assert!(matches!(refused(&state).await, AppError::IndexBusy));
        *state.embedding_startup_state.write().unwrap() = EmbeddingStartupState::Missing.into();
        assert!(matches!(
            refused(&state).await,
            AppError::SearchModelUnavailable(_)
        ));
        *state.embedding_startup_state.write().unwrap() = EmbeddingStartupState::Unavailable.into();

        state.library.write().unwrap().document_indexing = false;
        assert!(matches!(refused(&state).await, AppError::IndexingDisabled));
        state.library.write().unwrap().document_indexing = true;

        let writer = state.library.write().unwrap().writer.take().unwrap();
        assert!(matches!(refused(&state).await, AppError::ReadOnly));
        writer.shutdown().await;

        assert_eq!(*state.index_rebuild.read().unwrap(), RebuildState::Failed);
        let index =
            std::fs::read_to_string(library::index_path(&LibraryLocation::local(dir.path())))
                .unwrap();
        assert_eq!(index, "damaged");
    }

    #[tokio::test]
    #[ignore = "requires the installed embedding model"]
    async fn a_rebuild_replaces_an_index_that_cannot_be_opened_and_then_a_healthy_one() {
        let (dir, state) = fixture();
        let entry = library::entry_path(dir.path(), "abcdef123456");
        std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
        let saved =
            "---\nid: \"abcdef123456\"\nsource: https://a.example/1\ntitle: Saved\n---\nBody";
        std::fs::write(&entry, saved).unwrap();

        for _ in 0..2 {
            let states = std::sync::Mutex::new(Vec::new());
            let mut progress = rebuild(
                &state,
                |rebuild| states.lock().unwrap().push(rebuild),
                |_| {},
            )
            .await
            .unwrap();
            assert_eq!(states.into_inner().unwrap()[0], RebuildState::Preparing);
            assert!(matches!(refused(&state).await, AppError::IndexBusy));
            assert_eq!(
                *progress
                    .wait_for(|progress| {
                        matches!(
                            progress,
                            RebuildProgress::Finished | RebuildProgress::Incomplete
                        )
                    })
                    .await
                    .unwrap(),
                RebuildProgress::Finished
            );
            *state.index_rebuild.write().unwrap() = RebuildState::Idle;
            assert_eq!(
                state.embedding_startup_state.read().unwrap().state,
                EmbeddingStartupState::Available
            );
            let index = state.embeddings_read.lock().unwrap().clone().unwrap();
            assert_eq!(index.all_entities_counts().await.unwrap().entry_count, 1);
        }
        assert_eq!(std::fs::read_to_string(entry).unwrap(), saved);
        let service = state.embedding_service.lock().unwrap().take().unwrap();
        service.shutdown().await;
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "requires the installed embedding model"]
    async fn a_rebuild_that_cannot_read_the_files_keeps_the_index_and_can_be_repeated() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, state) = fixture();
        let topics = library::topics_dir(dir.path());
        std::fs::create_dir_all(&topics).unwrap();
        let original = std::fs::metadata(&topics).unwrap().permissions();
        std::fs::set_permissions(&topics, std::fs::Permissions::from_mode(0o000)).unwrap();
        let error = rebuild(&state, |_| {}, |_| {}).await.err().unwrap();
        std::fs::set_permissions(&topics, original).unwrap();
        assert!(matches!(error, AppError::IndexNotDeleted(_)));
        let index =
            std::fs::read_to_string(library::index_path(&LibraryLocation::local(dir.path())))
                .unwrap();
        assert_eq!(index, "damaged");
        assert_eq!(*state.index_rebuild.read().unwrap(), RebuildState::Idle);

        assert!(rebuild(&state, |_| {}, |_| {}).await.is_ok());
        let service = state.embedding_service.lock().unwrap().take().unwrap();
        service.shutdown().await;
    }
}
