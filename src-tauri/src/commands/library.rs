use std::path::PathBuf;

use tauri::{AppHandle, State};
use xaga_core::atom::FeedHtml;
use xaga_core::library::reading_history::{self, HistoryPeriod, VisitedEntry};
use xaga_core::query::history::count_unread;
use xaga_core::query::library_filter::{LibraryFilter, list_matching_entry_ids};
use xaga_core::types::EntityFilter;

use crate::error::AppError;
use crate::library_index::{ClosedIndex, IndexHandle, read_unread_history_ids, to_handle};
use crate::{AppState, SettingsOutcome, update_settings};

#[tauri::command]
pub async fn get_library(state: State<'_, AppState>) -> Result<String, AppError> {
    Ok(state.library_path().to_string_lossy().to_string())
}

#[tauri::command]
pub(crate) async fn set_document_indexing(
    enabled: bool,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), AppError> {
    let _transition = state.indexing_transition.lock().await;
    let _reads = state.indexing_reads.write().await;
    if state
        .shutdown_started
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        return Err(xaga_core::library_writer::WriterError::ShuttingDown.into());
    }
    let writer = super::require_writer(&state)?;
    if state.document_indexing() == enabled {
        return Ok(());
    }
    let settings_path = crate::settings::settings_path()?;
    writer
        .set_document_indexing(application_version(&app), enabled)
        .await?;
    state.library.write().unwrap().document_indexing = enabled;
    #[cfg(desktop)]
    if let Err(error) = crate::desktop::favorites_menu::set_visible(&app, enabled) {
        log::warn!("update Favorites menu: {error}");
    }
    if enabled {
        crate::startup::emit_embedding_startup(&app, crate::EmbeddingStartupState::Initializing);
        crate::startup::start_document_indexing(&app, settings_path);
    } else {
        state.model_download_requested.notify_waiters();
        let initialization = state.embedding_initialization.lock().unwrap().take();
        if let Some(initialization) = initialization {
            let _ = initialization.await;
        }
        let service = state.embedding_service.lock().unwrap().take();
        if let Some(service) = service {
            service.shutdown().await;
        }
        state.close_index();
        state.embedding_query_model.lock().unwrap().take();
        crate::startup::emit_embedding_startup(&app, crate::EmbeddingStartupState::Disabled);
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn get_reading_history_enabled(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    use xaga_core::library::LibraryManifest;
    let library = state.library_path();
    tokio::task::spawn_blocking(move || LibraryManifest::read(&library))
        .await
        .map_err(|_| AppError::Message("Cannot read the library history preference.".into()))?
        .map(|manifest| manifest.is_some_and(|manifest| manifest.reading_history()))
        .map_err(xaga_core::library_writer::WriterError::from)
        .map_err(AppError::from)
}

#[tauri::command]
pub(crate) async fn set_reading_history_enabled(
    enabled: bool,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), AppError> {
    super::require_writer(&state)?
        .set_reading_history(application_version(&app), enabled)
        .await?;
    crate::events::emit_app(
        &app,
        crate::events::AppEvent::ReadingHistoryEnabled(enabled),
    );
    Ok(())
}

#[tauri::command]
pub(crate) async fn has_saved_reading_history(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    let library = state.library_path();
    async {
        tokio::task::spawn_blocking(move || {
            xaga_core::library::reading_history::has_saved_history(&library)
        })
        .await
        .map_err(std::io::Error::other)?
    }
    .await
    .map_err(|_| AppError::Message("Cannot check for saved reading history.".into()))
}

#[tauri::command]
pub(crate) async fn clear_reading_history(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), AppError> {
    super::require_writer(&state)?
        .clear_reading_history()
        .await
        .map_err(|_| AppError::Message("Cannot clear reading history.".into()))?;
    crate::events::emit_app(&app, crate::events::AppEvent::ReadingHistoryCleared);
    Ok(())
}

#[tauri::command]
pub(crate) async fn list_history_years(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<i32>, AppError> {
    let library = state.library_path();
    async {
        tokio::task::spawn_blocking(move || {
            xaga_core::library::reading_history::list_years(&library)
        })
        .await
        .map_err(std::io::Error::other)?
    }
    .await
    .map_err(|_| AppError::Message("Cannot read History years.".into()))
}

#[tauri::command]
pub(crate) async fn list_history_entries(
    period: HistoryPeriod,
    as_of: String,
    entity_filter: Option<String>,
    text: String,
    library_filter: Option<LibraryFilter>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<VisitedEntry>, AppError> {
    let filter = super::parse_entity_filter(entity_filter)?;
    list_history(&state, period, &as_of, filter, text, library_filter).await
}

/// Under Unread or a library filter, the index names the articles to list, which spares
/// reading the files of the others. Only a library filter needs the index.
async fn list_history(
    state: &AppState,
    period: HistoryPeriod,
    as_of: &str,
    filter: EntityFilter,
    text: String,
    library_filter: Option<LibraryFilter>,
) -> Result<Vec<VisitedEntry>, AppError> {
    let library = state.library_path();
    let unread = match filter {
        EntityFilter::Unread => read_unread_history_ids(state, period, as_of).await,
        _ => None,
    };
    let among = match library_filter {
        Some(library_filter) => {
            let index = state.open_index().await?;
            let read = index.read(|db| async {
                list_matching_entry_ids(&library, db, &library_filter)
                    .await
                    .map_err(|_| AppError::Message("Cannot filter the library.".into()))
            });
            let mut matching = read.await?;
            if let Some(unread) = unread {
                matching.retain(|id| unread.contains(id));
            }
            Some(matching)
        }
        None => unread,
    };
    reading_history::list_entries(&library, period, as_of, filter, text, among)
        .await
        .map_err(|_| AppError::Message("Cannot read this History Collection.".into()))
}

/// How many articles each requested period lists under a filter, in the order requested.
#[tauri::command]
pub(crate) async fn count_history_entries(
    periods: Vec<HistoryPeriod>,
    as_of: String,
    entity_filter: Option<String>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<usize>, AppError> {
    let filter = super::parse_entity_filter(entity_filter)?;
    let library = state.library_path();
    match filter {
        EntityFilter::All => reading_history::count_entries(&library, periods, &as_of, None).await,
        EntityFilter::Unread => {
            let index = state.open_index().await?;
            let read = index.read(|db| async {
                count_unread(&library, db, periods.clone(), &as_of)
                    .await
                    .map_err(|_| AppError::Message("Cannot count History articles.".into()))
            });
            return read.await;
        }
        EntityFilter::Saved | EntityFilter::Bookmarked => {
            let index = state.open_index().await?;
            let saved = index.read(|db| async { Ok(db.saved_ids().await?) }).await?;
            reading_history::count_entries(&library, periods, &as_of, Some(&saved)).await
        }
    }
    .map_err(|_| AppError::Message("Cannot count History articles.".into()))
}

/// The items the library filter matches, and how many each Collection lists.
#[tauri::command]
pub(crate) async fn match_library(
    library_filter: LibraryFilter,
    entity_filter: Option<String>,
    periods: Vec<HistoryPeriod>,
    as_of: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<xaga_core::query::library_filter::LibraryMatches, AppError> {
    let entity_filter = super::parse_entity_filter(entity_filter)?;
    let index = state.open_index().await?;
    let library = state.library_path();
    let writer = state.writer();
    let read = index.read(|db| async {
        xaga_core::query::library_filter::match_library(
            &library,
            db,
            &library_filter,
            entity_filter,
            periods.clone(),
            &as_of,
            writer.as_ref(),
        )
        .await
        .map_err(|_| AppError::Message("Cannot filter the library.".into()))
    });
    read.await
}

#[tauri::command]
pub(crate) async fn record_history_visit(
    entry_id: String,
    article_view: Option<xaga_core::types::ArticleView>,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Option<xaga_core::library::reading_history::VisitTime>, AppError> {
    let Some(writer) = state.writer() else {
        return Ok(None);
    };
    writer
        .record_history_visit(entry_id, None, article_view)
        .await
        .map_err(|_| AppError::Message("Cannot record the reading visit.".into()))
}

#[tauri::command]
pub(crate) async fn get_history_navigation(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<xaga_core::library::reading_history::navigation::NavigationPosition, AppError> {
    let library = state.library_path();
    match tokio::task::spawn_blocking(move || {
        xaga_core::library::reading_history::navigation::read_position(&library)
    })
    .await
    {
        Ok(Ok(position)) => Ok(position),
        _ => Err(AppError::Message(
            "Cannot read saved Back/Forward history.".into(),
        )),
    }
}

#[tauri::command]
pub(crate) async fn find_history_destination(
    cursor: u64,
    forward: bool,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Option<xaga_core::library::reading_history::navigation::SavedDestination>, AppError> {
    let library = state.library_path();
    xaga_core::library::reading_history::navigation::find_destination(&library, cursor, forward)
        .await
        .map_err(|_| AppError::Message("Cannot read this saved destination.".into()))
}

#[tauri::command]
pub(crate) async fn edit_history_navigation(
    edit: xaga_core::library::reading_history::navigation::NavigationEdit,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Option<xaga_core::library::reading_history::navigation::NavigationResult>, AppError> {
    super::require_writer(&state)?
        .edit_history_navigation(edit)
        .await
        .map_err(|_| AppError::Message("Cannot save Back/Forward history.".into()))
}

/// Whether this instance is read-only for the open library (another xaga process holds
/// the library lock). Same name as the `AppState` accessor and the `library:mode-changed`
/// event field — one concept, one name at every layer.
#[tauri::command]
pub async fn is_library_read_only(state: State<'_, AppState>) -> Result<bool, AppError> {
    Ok(state.is_library_read_only())
}

/// Opens another library in place of the open one. On iOS `path` names one of
/// [`list_copied_libraries`]. An empty folder becomes a new library.
#[tauri::command]
pub async fn set_library(path: String, app: AppHandle) -> Result<String, AppError> {
    #[cfg(desktop)]
    let target = {
        let target = PathBuf::from(&path);
        std::fs::create_dir_all(&target).map_err(|error| error.to_string())?;
        target
    };
    #[cfg(mobile)]
    let target = crate::library_switch::copied_library_path(&copied_libraries_folder()?, &path)
        // The folder can be deleted in the Files app while the list shows it.
        .filter(|target| target.is_dir())
        .ok_or(AppError::LibraryUnsupported)?;
    crate::library_switch::create_if_empty(&target, application_version(&app));
    crate::library_switch::switch(&app, &target, path).await?;
    Ok(target.to_string_lossy().into_owned())
}

/// The folder in which iOS keeps the libraries that the user copied.
#[cfg(mobile)]
fn copied_libraries_folder() -> Result<PathBuf, AppError> {
    xaga_core::fs::default_library()
        .and_then(|library| library.parent().map(PathBuf::from))
        .ok_or_else(|| AppError::Message("cannot determine the folder of libraries".into()))
}

/// Empty on the desktop, where the user chooses a folder instead.
#[tauri::command]
pub(crate) async fn list_copied_libraries(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Vec<crate::library_switch::CopiedLibrary>, AppError> {
    #[cfg(desktop)]
    {
        let _ = (state, app);
        Ok(Vec::new())
    }
    #[cfg(mobile)]
    {
        let (folder, open) = (copied_libraries_folder()?, state.library_path());
        let version = application_version(&app);
        tokio::task::spawn_blocking(move || {
            crate::library_switch::list_copied_libraries(&folder, &open, version)
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| AppError::Message(error.to_string()))
    }
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(rename = "LibraryUpgrade"))]
#[serde(
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    tag = "state"
)]
pub(crate) enum UpgradeState {
    #[default]
    Idle,
    Running {
        progress: Option<xaga_core::library::UpgradeProgress>,
    },
    Failed {
        message: String,
        errors: Vec<String>,
        read_error: Option<String>,
    },
    Succeeded {
        report: xaga_core::library::UpgradeReport,
        restarting: bool,
        read_error: Option<String>,
    },
}
fn application_version(app: &AppHandle) -> xaga_core::library::LibraryVersion {
    let version = &app.package_info().version;
    xaga_core::library::LibraryVersion::new(version.major, version.minor)
}
#[tauri::command]
pub async fn get_library_status(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<xaga_core::library::LibraryStatus, AppError> {
    let library = state.library.read().unwrap();
    Ok(xaga_core::library::LibraryStatus::read(
        library.location.root(),
        application_version(&app),
        library.writer.is_some(),
    ))
}
#[tauri::command]
pub async fn get_library_upgrade(state: State<'_, AppState>) -> Result<UpgradeState, AppError> {
    Ok(state.library_upgrade.lock().unwrap().clone())
}

/// Only an explicit read-only choice releases model startup. Notify retains a
/// permit if the command arrives before the startup task begins waiting.
#[tauri::command]
pub async fn continue_library_read_only(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), AppError> {
    let library = state.library.read().unwrap();
    if xaga_core::library::LibraryStatus::read(
        library.location.root(),
        application_version(&app),
        library.writer.is_some(),
    )
    .open_blocked
    {
        return Err(AppError::ReadOnly);
    }
    let operation = state.library_upgrade.lock().unwrap();
    if matches!(
        *operation,
        UpgradeState::Running { .. } | UpgradeState::Succeeded { .. }
    ) {
        return Err(AppError::ReadOnly);
    }
    state.read_only_startup.notify_one();
    Ok(())
}

/// This explicit upgrade is a separate write boundary: ordinary write commands
/// remain refused because this process has no runtime writer. Reserve before
/// spawning so duplicate IPC submissions cannot queue a second conversion.
#[tauri::command]
pub async fn start_library_upgrade(
    path: String,
    backup: bool,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<UpgradeState, AppError> {
    let backup_folder = if backup {
        let Some(folder) = crate::native::choose_backup_folder(&app, &state.library_path()).await
        else {
            return Ok(state.library_upgrade.lock().unwrap().clone());
        };
        Some(folder)
    } else {
        None
    };
    // A focus transition must not acquire the lock while this reserves conversion.
    let _transition = state.indexing_transition.lock().await;
    let mut operation = state.library_upgrade.lock().unwrap();
    let selected = state.library.read().unwrap();
    let target = application_version(&app);
    if let Err(snapshot) = reserve_upgrade(
        &mut operation,
        &selected,
        std::path::Path::new(&path),
        target,
    ) {
        return Ok(snapshot);
    }
    let location = selected.location.clone();
    let snapshot = operation.clone();
    drop((operation, selected));
    crate::library_index::publish_status(&app);
    let operation = std::sync::Arc::clone(&state.library_upgrade);
    let reader = std::sync::Arc::clone(&state.embeddings_read);
    tauri::async_runtime::spawn_blocking(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            tauri::async_runtime::block_on(perform_upgrade(
                &location,
                target,
                backup_folder.as_deref(),
                &reader,
                &|html| crate::article_processor::sanitize_feed(&app, html),
                |progress| {
                    *operation.lock().unwrap() = UpgradeState::Running {
                        progress: Some(progress),
                    };
                },
            ))
        }));
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(_) => UpgradeState::Failed {
                message: "The library upgrade was interrupted. Keep the library read-only and retry the upgrade.".into(),
                errors: vec![],
                read_error: tauri::async_runtime::block_on(restore_reader(&location, &reader)),
            },
        };
        *operation.lock().unwrap() = outcome;
        crate::library_index::publish_status(&app);
    });
    Ok(snapshot)
}

#[tauri::command]
pub async fn restart_after_library_upgrade(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Option<String>, AppError> {
    let result = restart_upgraded_library(
        &state,
        application_version(&app),
        || {
            let path = state.library_path().to_string_lossy().into_owned();
            match update_settings(&state, |settings| settings.library = Some(path)) {
                Ok(SettingsOutcome::Written(_)) => Ok(()),
                Ok(SettingsOutcome::StaleView(_)) => Err("The library upgrade completed, but settings changed in another Xaga process. Retry Restart Xaga to reopen this library.".into()),
                Err(error) => {
                    log::error!("upgrade restart settings: {error}");
                    Err("The library upgrade completed, but its reopening path could not be saved. Close other Xaga processes and retry Restart Xaga.".into())
                }
            }
        },
        #[cfg(desktop)]
        crate::desktop::relaunch::spawn_successor,
        #[cfg(mobile)]
        || Err(std::io::ErrorKind::Unsupported.into()),
    ).await;
    match result {
        Ok(true) => {
            crate::run_log::finish(&app);
            std::process::exit(0)
        }
        Ok(false) => Ok(None), // A simultaneous restart already owns this attempt.
        Err(message) => Ok(Some(message)),
    }
}

async fn restart_upgraded_library(
    state: &AppState,
    target: xaga_core::library::LibraryVersion,
    save: impl FnOnce() -> Result<(), String>,
    spawn: impl FnOnce() -> std::io::Result<()>,
) -> Result<bool, String> {
    {
        let mut operation = state.library_upgrade.lock().unwrap();
        match &mut *operation {
            UpgradeState::Succeeded { restarting, .. } if !*restarting => *restarting = true,
            UpgradeState::Succeeded { .. } => return Ok(false),
            _ => return Err("Complete the library upgrade before restarting.".into()),
        }
    }
    let _restart_guard = RestartGuard(std::sync::Arc::clone(&state.library_upgrade));
    if !xaga_core::library::LibraryManifest::read(&state.library_path())
        .ok()
        .flatten()
        .is_some_and(|m| m.matches_version(target))
    {
        return Err("The library metadata changed. Close Xaga and reopen this library to check compatibility.".into());
    }
    // Keep the restored reader alive throughout settings and successor failures.
    save()?;
    crate::drain_and_release_writer(&state.library).await;
    spawn().map_err(|error| {
        log::error!("upgrade restart failed: {error}");
        "The library upgrade completed, but Xaga could not restart. Try again, or close Xaga and reopen this library.".to_owned()
    })?;
    Ok(true)
}

fn reserve_upgrade(
    operation: &mut UpgradeState,
    selected: &crate::LibraryHandle,
    expected_path: &std::path::Path,
    target: xaga_core::library::LibraryVersion,
) -> Result<(), UpgradeState> {
    if matches!(
        operation,
        UpgradeState::Running { .. } | UpgradeState::Succeeded { .. }
    ) {
        return Err(operation.clone());
    }
    if selected.location.root() != expected_path || selected.writer.is_some() {
        return Err(UpgradeState::Failed { message: "The selected library changed or already has write access. Reopen its library options.".into(), errors: vec![], read_error: None });
    }
    if !xaga_core::library::LibraryStatus::read(selected.location.root(), target, false)
        .can_upgrade()
    {
        return Err(UpgradeState::Failed { message: "This library cannot be upgraded with this Xaga version. Reopen its library options to check its status.".into(), errors: vec![], read_error: None });
    }
    *operation = UpgradeState::Running { progress: None };
    Ok(())
}
async fn perform_upgrade<F: Future<Output = Result<FeedHtml, String>>>(
    location: &xaga_core::library::LibraryLocation,
    target: xaga_core::library::LibraryVersion,
    backup_folder: Option<&std::path::Path>,
    reader: &std::sync::Mutex<IndexHandle>,
    sanitize: &impl Fn(FeedHtml) -> F,
    progress: impl Fn(xaga_core::library::UpgradeProgress) + Send + Sync,
) -> UpgradeState {
    use xaga_core::library;
    let Some(lock) = library::acquire_lock(location) else {
        return UpgradeState::Failed { message: "Could not acquire the library write lock. Close other processes using this library and retry.".into(), errors: vec![], read_error: None };
    };
    if !library::LibraryStatus::read(location.root(), target, false).can_upgrade() {
        return UpgradeState::Failed { message: "The library version changed before the upgrade started. Reopen its library options.".into(), errors: vec![], read_error: None };
    }
    if let Some(folder) = backup_folder {
        progress(library::UpgradeProgress {
            phase: library::UpgradePhase::BackingUp,
            converted: 0,
            unchanged: 0,
            reconciled: 0,
        });
        if let Err(error) = library::backup_library(location, folder, &lock) {
            return UpgradeState::Failed {
                message: format!("Could not back up the library: {error}"),
                errors: vec![],
                read_error: None,
            };
        }
    }
    *reader.lock().unwrap() = Err(ClosedIndex::Preparing);
    let report = library::upgrade_library(location, &lock, target, sanitize, progress).await;
    let read_error = restore_reader(location, reader).await;
    if report.errors.is_empty() {
        UpgradeState::Succeeded {
            report,
            restarting: false,
            read_error,
        }
    } else {
        UpgradeState::Failed { message: "Library upgrade incomplete. Changes may already be applied. Resolve the reported problems and retry, or restore your complete backup.".into(), errors: report.errors, read_error }
    }
}

/// Reopen independently of the model: counts and memberships do not require it.
async fn restore_reader(
    location: &xaga_core::library::LibraryLocation,
    reader: &std::sync::Mutex<IndexHandle>,
) -> Option<String> {
    let handle = to_handle(xaga_core::embeddings::EmbeddingsDb::open_readonly(location).await);
    let failed = handle.is_err();
    *reader.lock().unwrap() = handle;
    failed.then(|| "Counts, saved-state indicators, and Topic memberships are unavailable in this window. Restart Xaga to retry loading them.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_index::IndexStatus;
    use std::sync::Mutex;
    use xaga_core::library::{self, LibraryLocation, LibraryManifest, LibraryVersion};
    async fn unchanged(html: FeedHtml) -> Result<FeedHtml, String> {
        Ok(html)
    }
    fn fixture() -> (tempfile::TempDir, crate::LibraryHandle) {
        let dir = tempfile::tempdir().unwrap();
        let _lock = library::open(
            &LibraryLocation::local(dir.path()),
            LibraryVersion::new(0, 18),
        )
        .unwrap()
        .unwrap();
        let selected = crate::LibraryHandle {
            document_indexing: true,
            location: LibraryLocation::local(dir.path()),
            writer: None,
        };
        (dir, selected)
    }
    #[tokio::test]
    async fn an_unread_history_list_uses_the_index_only_when_it_can() {
        use xaga_core::embeddings::EmbeddingsDb;

        let dir = tempfile::tempdir().unwrap();
        let library = dir.path();
        let state = crate::test_app_state::test_state(library.to_path_buf());
        let as_of = "2026-01-01T00:00:00Z";
        let mut visits = String::from("xaga-history");
        for id in ["aaaaaaaaaaaa", "bbbbbbbbbbbb"] {
            let path = library::entry_path(library, id);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = format!(
                "---\nid: \"{id}\"\nsource: https://a.example/{id}\ntitle: {id}\nis_unread: true\n---\n"
            );
            std::fs::write(path, text).unwrap();
            // The same time, in microseconds.
            visits.push_str(&format!("\n1767225600000000 {id}"));
        }
        let history = library.join("metadata/reading-history");
        std::fs::create_dir_all(&history).unwrap();
        std::fs::write(history.join("visits.log"), visits).unwrap();
        let list = async |filter, text: &str, library_filter| {
            let period = HistoryPeriod::LastSevenDays;
            list_history(&state, period, as_of, filter, text.into(), library_filter)
                .await
                .map(|visited| visited.len())
        };
        let words = |text: &str| {
            Some(LibraryFilter {
                text: text.into(),
                ..Default::default()
            })
        };

        // Without the index, the files decide. Only a library filter needs the index.
        assert_eq!(list(EntityFilter::Unread, "", None).await.unwrap(), 2);
        assert_eq!(list(EntityFilter::Unread, "bbbb", None).await.unwrap(), 1);
        assert!(list(EntityFilter::Unread, "", words("bbbb")).await.is_err());

        // An empty index has not yet applied that the articles are unread.
        let lock = library::acquire_lock(&LibraryLocation::local(library)).unwrap();
        EmbeddingsDb::open_writer(&LibraryLocation::local(library), &lock)
            .await
            .unwrap();
        state.open_index_reader(false).await;
        assert_eq!(list(EntityFilter::Unread, "", None).await.unwrap(), 0);
        assert_eq!(list(EntityFilter::All, "", None).await.unwrap(), 2);
        let filtered = list(EntityFilter::Unread, "", words("bbbb")).await;
        assert_eq!(filtered.unwrap(), 0);

        // Turning indexing off brings the files back.
        state.library.write().unwrap().document_indexing = false;
        assert_eq!(list(EntityFilter::Unread, "", None).await.unwrap(), 2);
    }

    #[tokio::test]
    async fn backup_failure_prevents_conversion_and_retry_can_publish() {
        use std::os::unix::fs::PermissionsExt;

        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("Library");
        std::fs::create_dir(&dir).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let source = LibraryVersion::new(0, 18);
        let target = LibraryVersion::new(0, 19);
        drop(
            library::open(&LibraryLocation::local(&dir), source)
                .unwrap()
                .unwrap(),
        );
        let reader = Mutex::new(Err(ClosedIndex::Preparing));
        let phases = Mutex::new(Vec::new());

        let permissions = std::fs::metadata(folder.path()).unwrap().permissions();
        std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
        let result = perform_upgrade(
            &LibraryLocation::local(&dir),
            target,
            Some(folder.path()),
            &reader,
            &unchanged,
            |progress| {
                phases.lock().unwrap().push(progress.phase);
            },
        )
        .await;
        std::fs::set_permissions(folder.path(), permissions).unwrap();
        assert!(
            matches!(result, UpgradeState::Failed { message, .. } if message.contains("Could not back up"))
        );
        assert!(matches!(
            phases.lock().unwrap().as_slice(),
            [library::UpgradePhase::BackingUp]
        ));
        assert!(
            LibraryManifest::read(&dir)
                .unwrap()
                .unwrap()
                .matches_version(source)
        );

        let result = perform_upgrade(
            &LibraryLocation::local(&dir),
            target,
            Some(folder.path()),
            &reader,
            &unchanged,
            |_| {},
        )
        .await;
        assert!(matches!(result, UpgradeState::Succeeded { .. }));
        assert!(
            LibraryManifest::read(&dir)
                .unwrap()
                .unwrap()
                .matches_version(target)
        );
        assert!(std::fs::read_dir(folder.path()).unwrap().any(|entry| {
            entry
                .unwrap()
                .path()
                .extension()
                .is_some_and(|extension| extension == "tgz")
        }));
    }

    #[tokio::test]
    async fn recovery_preserves_reads_after_conversion_and_restart_failures() {
        let (dir, _) = fixture();
        let state = crate::test_app_state::test_state(dir.path().into());
        let target = LibraryVersion::new(0, 19);
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let db = xaga_core::embeddings::EmbeddingsDb::open_writer(
            &LibraryLocation::local(dir.path()),
            &lock,
        )
        .await
        .unwrap();
        *state.embeddings_read.lock().unwrap() = Ok(db);
        drop(lock);
        std::fs::write(library::favorites_path(dir.path()), "bad: [").unwrap();
        let failed = perform_upgrade(
            &LibraryLocation::local(dir.path()),
            target,
            None,
            &state.embeddings_read,
            &unchanged,
            |_| {},
        )
        .await;
        assert!(matches!(
            failed,
            UpgradeState::Failed {
                read_error: None,
                ..
            }
        ));
        *state.library_upgrade.lock().unwrap() = failed;
        assert!(state.is_library_read_only());
        let index = state.open_index().await.unwrap();
        assert!(index.read(|_| async { Ok(()) }).await.is_ok());
        drop(index);
        std::fs::remove_file(library::favorites_path(dir.path())).unwrap();
        let success = perform_upgrade(
            &LibraryLocation::local(dir.path()),
            target,
            None,
            &state.embeddings_read,
            &unchanged,
            |_| {},
        )
        .await;
        assert!(matches!(
            success,
            UpgradeState::Succeeded {
                read_error: None,
                ..
            }
        ));
        *state.library_upgrade.lock().unwrap() = success;
        let spawned = std::cell::Cell::new(false);
        let saved_failure = restart_upgraded_library(
            &state,
            target,
            || Err("fixture settings failure".into()),
            || {
                spawned.set(true);
                Ok(())
            },
        )
        .await;
        assert!(saved_failure.is_err());
        assert!(!spawned.get());
        assert!(matches!(
            *state.library_upgrade.lock().unwrap(),
            UpgradeState::Succeeded {
                restarting: false,
                ..
            }
        ));
        let spawn_failure = restart_upgraded_library(
            &state,
            target,
            || Ok(()),
            || Err(std::io::Error::other("fixture spawn failure")),
        )
        .await;
        assert!(spawn_failure.is_err());
        assert!(state.is_library_read_only());
        let db = state.embeddings_read.lock().unwrap().clone().unwrap();
        assert!(db.all_entities_counts().await.is_ok());
        assert!(db.list_entries_by_ids(&["fixture".into()]).await.is_ok());
        assert!(
            restart_upgraded_library(&state, target, || Ok(()), || Ok(()))
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn failed_reader_recovery_is_explicit_and_retry_restores_it() {
        let (dir, _) = fixture();
        let state = crate::test_app_state::test_state(dir.path().into());
        let target = LibraryVersion::new(0, 19);
        std::fs::write(
            library::index_path(&LibraryLocation::local(dir.path())),
            "fixture corrupt cache",
        )
        .unwrap();
        std::fs::write(library::favorites_path(dir.path()), "bad: [").unwrap();
        let failed = perform_upgrade(
            &LibraryLocation::local(dir.path()),
            target,
            None,
            &state.embeddings_read,
            &unchanged,
            |_| {},
        )
        .await;
        assert!(matches!(
            failed,
            UpgradeState::Failed {
                read_error: Some(_),
                ..
            }
        ));
        *state.library_upgrade.lock().unwrap() = failed;
        assert!(matches!(
            state.open_index().await.err(),
            Some(AppError::IndexUnavailable)
        ));
        assert_eq!(state.index_status(), IndexStatus::Failed);
        std::fs::remove_file(library::index_path(&LibraryLocation::local(dir.path()))).unwrap();
        std::fs::remove_file(library::favorites_path(dir.path())).unwrap();
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        drop(
            xaga_core::embeddings::EmbeddingsDb::open_writer(
                &LibraryLocation::local(dir.path()),
                &lock,
            )
            .await
            .unwrap(),
        );
        drop(lock);
        let retry = perform_upgrade(
            &LibraryLocation::local(dir.path()),
            target,
            None,
            &state.embeddings_read,
            &unchanged,
            |_| {},
        )
        .await;
        assert!(matches!(
            retry,
            UpgradeState::Succeeded {
                read_error: None,
                ..
            }
        ));
        *state.library_upgrade.lock().unwrap() = retry;
        let index = state.open_index().await.unwrap();
        assert!(index.read(|_| async { Ok(()) }).await.is_ok());
        drop(index);
    }

    // Invoked by the process test below, with only a disposable settings path.
    #[tokio::test]
    async fn successor_startup_child() {
        let Some(settings_path) = std::env::var_os("XAGA_UPGRADE_TEST_SETTINGS") else {
            return;
        };
        let settings: crate::UserSettings =
            serde_json::from_slice(&std::fs::read(&settings_path).unwrap()).unwrap();
        let path = PathBuf::from(settings.library.unwrap());
        let (writer, error) = crate::startup::library_writer_for_startup(
            &LibraryLocation::local(&path),
            LibraryVersion::new(0, 19),
        );
        assert!(error.is_none());
        let result = serde_json::json!({"path": path, "writable": writer.is_some()});
        std::fs::write(
            std::env::var_os("XAGA_UPGRADE_TEST_RESULT").unwrap(),
            serde_json::to_vec(&result).unwrap(),
        )
        .unwrap();
        if let Some(writer) = writer {
            writer.shutdown().await;
        }
    }

    #[tokio::test]
    async fn successor_process_uses_saved_library_and_normal_lock_ownership() {
        let (dir, _) = fixture();
        let state = crate::test_app_state::test_state(dir.path().into());
        let target = LibraryVersion::new(0, 19);
        *state.library_upgrade.lock().unwrap() = perform_upgrade(
            &LibraryLocation::local(dir.path()),
            target,
            None,
            &state.embeddings_read,
            &unchanged,
            |_| {},
        )
        .await;
        let account = tempfile::tempdir().unwrap();
        let settings_path = account.path().join("settings.json");
        let result_path = account.path().join("successor.json");
        let mut baseline = None;
        for contended in [false, true] {
            let contender = contended
                .then(|| library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap());
            assert!(
                restart_upgraded_library(
                    &state,
                    target,
                    || {
                        let (outcome, fresh) = crate::settings::update_settings_file(
                            &state.account_lock,
                            &settings_path,
                            baseline,
                            |s| s.library = Some(dir.path().to_string_lossy().into_owned()),
                        )
                        .map_err(|e| e.to_string())?;
                        baseline = fresh;
                        assert!(matches!(outcome, SettingsOutcome::Written(_)));
                        Ok(())
                    },
                    || {
                        let status = std::process::Command::new(std::env::current_exe()?)
                            .args([
                                "--exact",
                                "commands::library::tests::successor_startup_child",
                                "--nocapture",
                            ])
                            .env("XAGA_UPGRADE_TEST_SETTINGS", &settings_path)
                            .env("XAGA_UPGRADE_TEST_RESULT", &result_path)
                            .status()?;
                        assert!(status.success());
                        Ok(())
                    }
                )
                .await
                .unwrap()
            );
            let result: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&result_path).unwrap()).unwrap();
            assert_eq!(result["path"], dir.path().to_string_lossy().as_ref());
            assert_eq!(result["writable"], !contended);
            assert!(state.is_library_read_only());
            drop(contender);
        }
    }

    #[tokio::test]
    async fn app_submission_rechecks_path_lock_and_manifest_and_prevents_duplicates() {
        let (dir, selected) = fixture();
        let target = LibraryVersion::new(0, 19);
        let mut operation = UpgradeState::Idle;
        assert!(
            reserve_upgrade(&mut operation, &selected, &dir.path().join("other"), target).is_err()
        );
        assert!(matches!(operation, UpgradeState::Idle));
        assert!(reserve_upgrade(&mut operation, &selected, dir.path(), target).is_ok());
        assert!(matches!(
            reserve_upgrade(&mut operation, &selected, dir.path(), target),
            Err(UpgradeState::Running { .. })
        ));
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        let reader = Mutex::new(Err(ClosedIndex::Preparing));
        assert!(matches!(
            perform_upgrade(
                &LibraryLocation::local(dir.path()),
                target,
                None,
                &reader,
                &unchanged,
                |_| {}
            )
            .await,
            UpgradeState::Failed { .. }
        ));
        assert_eq!(
            LibraryManifest::read(dir.path())
                .unwrap()
                .unwrap()
                .migration_target(),
            None
        );
        drop(lock);
        // An external converter changed the target after submission.
        let lock = library::acquire_lock(&LibraryLocation::local(dir.path())).unwrap();
        drop(
            LibraryManifest::begin_upgrade(dir.path(), LibraryVersion::new(0, 20), &lock).unwrap(),
        );
        drop(lock);
        assert!(matches!(
            perform_upgrade(
                &LibraryLocation::local(dir.path()),
                target,
                None,
                &reader,
                &unchanged,
                |_| {}
            )
            .await,
            UpgradeState::Failed { .. }
        ));
        assert_eq!(
            LibraryManifest::read(dir.path())
                .unwrap()
                .unwrap()
                .migration_target(),
            Some(LibraryVersion::new(0, 20))
        );
    }
    #[tokio::test]
    async fn app_failure_retry_and_cli_share_results_and_reopen_through_normal_lock_checks() {
        let (app_dir, _) = fixture();
        let (cli_dir, _) = fixture();
        let target = LibraryVersion::new(0, 19);
        let reader = Mutex::new(Err(ClosedIndex::Preparing));
        std::fs::write(library::favorites_path(app_dir.path()), "bad: [").unwrap();
        assert!(matches!(
            perform_upgrade(
                &LibraryLocation::local(app_dir.path()),
                target,
                None,
                &reader,
                &unchanged,
                |_| {}
            )
            .await,
            UpgradeState::Failed { .. }
        ));
        assert!(
            library::open(&LibraryLocation::local(app_dir.path()), target)
                .unwrap()
                .is_none()
        );
        std::fs::remove_file(library::favorites_path(app_dir.path())).unwrap();
        let phases = Mutex::new(Vec::new());
        let result = perform_upgrade(
            &LibraryLocation::local(app_dir.path()),
            target,
            None,
            &reader,
            &unchanged,
            |p| phases.lock().unwrap().push(p.phase),
        )
        .await;
        let UpgradeState::Succeeded { report, .. } = result else {
            panic!("app retry failed")
        };
        assert!(!phases.lock().unwrap().is_empty());
        let lock = library::acquire_lock(&LibraryLocation::local(cli_dir.path())).unwrap();
        let cli_report = library::upgrade_library(
            &LibraryLocation::local(cli_dir.path()),
            &lock,
            target,
            &unchanged,
            |_| {},
        )
        .await;
        assert_eq!(
            serde_json::to_value(report).unwrap(),
            serde_json::to_value(cli_report).unwrap()
        );
        assert_eq!(
            std::fs::read(app_dir.path().join("metadata/library.yaml")).unwrap(),
            std::fs::read(cli_dir.path().join("metadata/library.yaml")).unwrap()
        );
        // Migration completion cannot bypass another writer on normal reopen.
        let other_writer = library::acquire_lock(&LibraryLocation::local(app_dir.path())).unwrap();
        assert!(
            library::open(&LibraryLocation::local(app_dir.path()), target)
                .unwrap()
                .is_none()
        );
        drop(other_writer);
        assert!(
            library::open(&LibraryLocation::local(app_dir.path()), target)
                .unwrap()
                .is_some()
        );
    }
}

// A failed restart can be retried; simultaneous requests spawn only one successor.
struct RestartGuard(std::sync::Arc<std::sync::Mutex<UpgradeState>>);
impl Drop for RestartGuard {
    fn drop(&mut self) {
        if let UpgradeState::Succeeded { restarting, .. } = &mut *self.0.lock().unwrap() {
            *restarting = false;
        }
    }
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}
