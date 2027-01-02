//! Replaces the open library without restarting Xaga.
//! See docs/architecture/runtime/single_writer_library_lock.md.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::Manager;
use xaga_core::events::DomainEvent;
use xaga_core::library::{
    LibraryLocation, LibraryManifest, LibraryReadOnlyCause, LibraryStatus, LibraryVersion,
};
use xaga_core::library_writer::LibraryWriter;

use crate::commands::library::UpgradeState;
use crate::error::AppError;
use crate::events::AppEvent;
use crate::startup::{library_document_indexing, library_writer_for_startup};
use crate::{AppState, EmbeddingStartupState, LibraryHandle, SettingsOutcome};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum SwitchError {
    /// The open library is being upgraded, or Xaga is closing or already switching.
    #[error("a library upgrade, switch, or shutdown is in progress")]
    Busy,
    /// The folder is not a library that this version can open.
    #[error("the library cannot be opened by this version")]
    Unsupported,
}

impl From<SwitchError> for AppError {
    fn from(error: SwitchError) -> Self {
        match error {
            SwitchError::Busy => Self::LibraryBusy,
            SwitchError::Unsupported => Self::LibraryUnsupported,
        }
    }
}

/// Keeps the open library in place while a command uses it. A command that can wait takes
/// this as an argument, so it never starts in one library and finishes in another: a
/// switch waits for every use to end, and a command that arrives meanwhile is refused.
pub(crate) struct LibraryUse {
    _use: tokio::sync::OwnedRwLockReadGuard<()>,
}

impl LibraryUse {
    pub(crate) fn start(state: &AppState) -> Result<Self, SwitchError> {
        Arc::clone(&state.library_uses)
            .try_read_owned()
            .map(|guard| Self { _use: guard })
            .map_err(|_| SwitchError::Busy)
    }
}

impl<'de, R: tauri::Runtime> tauri::ipc::CommandArg<'de, R> for LibraryUse {
    fn from_command(
        command: tauri::ipc::CommandItem<'de, R>,
    ) -> Result<Self, tauri::ipc::InvokeError> {
        let state = command.message.webview_ref().state::<AppState>();
        Self::start(&state).map_err(|error| AppError::from(error).into())
    }
}

/// Refuses library commands until the page of the new library loads. Dropped before then,
/// it gives the open library back to its page.
struct Switching<'a> {
    app: &'a tauri::AppHandle,
    active: &'a AtomicBool,
    done: bool,
}

impl<'a> Switching<'a> {
    fn start(app: &'a tauri::AppHandle, active: &'a AtomicBool) -> Result<Self, SwitchError> {
        if active.swap(true, Ordering::SeqCst) {
            return Err(SwitchError::Busy);
        }
        crate::events::emit_app(app, AppEvent::LibrarySwitching(true));
        Ok(Self {
            app,
            active,
            done: false,
        })
    }
}

impl Drop for Switching<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.active.store(false, Ordering::SeqCst);
            crate::events::emit_app(self.app, AppEvent::LibrarySwitching(false));
        }
    }
}

/// Called when the main window starts to show a page. A page of the old library is gone.
pub(crate) fn finish(state: &AppState) {
    state.library_switching.store(false, Ordering::SeqCst);
}

/// Opens the library at `target`, saves it as the one to open at startup under `saved`,
/// and loads a new page in the main window. Until the old library closes, an error leaves
/// it open.
pub(crate) async fn switch(
    app: &tauri::AppHandle,
    target: &Path,
    saved: String,
) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    let version = &app.package_info().version;
    let version = LibraryVersion::new(version.major, version.minor);
    check(&state, target, version)?;
    let settings_path = crate::settings::settings_path()?;
    let mut switching = Switching::start(app, &state.library_switching)?;
    let _uses = state.library_uses.write().await;
    let _transition = state.indexing_transition.lock().await;
    check(&state, target, version)?;
    match crate::update_settings(&state, |settings| settings.library = Some(saved))? {
        SettingsOutcome::StaleView(fresh) => return Err(crate::stale_view_error(&state, &fresh)),
        SettingsOutcome::Written(_) => {}
    }
    replace_library(&state, target, version).await?;
    switching.done = true;

    announce(app, &state);
    crate::startup::start_document_indexing(app, settings_path);
    close_windows_of_old_library(app);
    if let Some(main) = app.get_webview_window("main") {
        // Replaces the page, so nothing that it read from the old library remains. WebKit
        // keeps the history state when the address stays the same. That state names the
        // open article, which the new page would load from the web if its library lacks it.
        if let Err(error) =
            main.eval("window.history.replaceState(null, '', '/'); window.location.replace('/')")
        {
            log::error!("library switch: could not load the page: {error}");
            finish(&state);
        }
    }
    Ok(())
}

fn announce(app: &tauri::AppHandle, state: &AppState) {
    let writer = state.writer();
    #[cfg(desktop)]
    {
        if let Err(error) = crate::desktop::library_menu::update_imports(app, writer.is_some()) {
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
            is_library_read_only: writer.is_none(),
        },
    );
    if let Some(writer) = writer {
        crate::startup::forward_tag_updates(app, &writer);
    }
}

/// Article loaders have nowhere to deliver their page, and Settings shows the old library.
fn close_windows_of_old_library(app: &tauri::AppHandle) {
    app.state::<crate::article_loader::PendingRequests>()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clear();
    for (label, window) in app.webview_windows() {
        if label == "settings" || label.starts_with("loader-") {
            let _ = window.destroy();
        }
    }
}

/// Makes a library in an empty folder, as at startup. Other folders stay as they are.
pub(crate) fn create_if_empty(target: &Path, version: LibraryVersion) {
    if matches!(LibraryManifest::read(target), Ok(None))
        && let Err(error) = xaga_core::library::open(&LibraryLocation::local(target), version)
    {
        log::error!("library switch: could not create a library: {error}");
    }
}

/// What a folder on the device holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(not(any(mobile, test)), allow(dead_code))]
pub(crate) enum CopiedLibraryContents {
    Library,
    /// A library that this version of Xaga cannot open.
    UnsupportedLibrary,
    /// Nothing. Opening the folder makes a new library in it.
    Empty,
    /// Files that are not a library. Xaga leaves them alone.
    Other,
}

/// A folder that the user made or copied on the device.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct CopiedLibrary {
    /// The name of its folder.
    name: String,
    is_open: bool,
    contents: CopiedLibraryContents,
}

/// The folders in `folder`, by name. Hidden folders, such as the one that the Files app
/// keeps deleted items in, are left out.
#[cfg(any(mobile, test))]
pub(crate) fn list_copied_libraries(
    folder: &Path,
    open: &Path,
    version: LibraryVersion,
) -> std::io::Result<Vec<CopiedLibrary>> {
    let mut libraries = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !path.is_dir() || name.starts_with('.') {
            continue;
        }
        libraries.push(CopiedLibrary {
            name: name.to_owned(),
            is_open: path == open,
            contents: contents(&path, version),
        });
    }
    libraries.sort_by_key(|library| library.name.to_lowercase());
    Ok(libraries)
}

#[cfg(any(mobile, test))]
fn contents(path: &Path, version: LibraryVersion) -> CopiedLibraryContents {
    if !LibraryStatus::read(path, version, false).open_blocked {
        CopiedLibraryContents::Library
    } else if !matches!(LibraryManifest::read(path), Ok(None)) {
        CopiedLibraryContents::UnsupportedLibrary
    } else if matches!(
        xaga_core::library::is_empty(&LibraryLocation::local(path)),
        Ok(true)
    ) {
        CopiedLibraryContents::Empty
    } else {
        CopiedLibraryContents::Other
    }
}

/// The folder called `name` directly inside `folder`. Any other path is refused.
#[cfg(any(mobile, test))]
pub(crate) fn copied_library_path(folder: &Path, name: &str) -> Option<std::path::PathBuf> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(std::path::Component::Normal(part)), None) if part == name => Some(folder.join(name)),
        _ => None,
    }
}

fn check(state: &AppState, target: &Path, version: LibraryVersion) -> Result<(), SwitchError> {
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
    Ok(())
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
    check(state, target, version)?;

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
    state.library_open_gate.store(false, Ordering::SeqCst);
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
    async fn a_command_that_uses_the_library_holds_back_a_switch() {
        let library = new_library();
        let state = writable_state(library.path()).await;
        let running = LibraryUse::start(&state).unwrap();
        let also_running = LibraryUse::start(&state).unwrap();

        let waiting = state.library_uses.write();
        tokio::pin!(waiting);
        let short = std::time::Duration::from_millis(20);
        assert!(tokio::time::timeout(short, &mut waiting).await.is_err());
        assert!(
            LibraryUse::start(&state).is_err(),
            "a command that arrives while a switch waits is refused"
        );
        drop((running, also_running));
        let switching = waiting.await;
        assert!(LibraryUse::start(&state).is_err());
        drop(switching);
        assert!(LibraryUse::start(&state).is_ok());
    }

    #[test]
    fn lists_every_visible_folder_and_says_what_it_holds() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["work", "Home"] {
            let path = folder.path().join(name);
            std::fs::create_dir(&path).unwrap();
            create_if_empty(&path, version());
        }
        for name in ["models", "photos", "future", ".Trash"] {
            std::fs::create_dir(folder.path().join(name)).unwrap();
        }
        std::fs::write(folder.path().join("photos/photo.jpg"), "").unwrap();
        std::fs::write(folder.path().join("future/library.yaml"), "unknown: true\n").unwrap();
        std::fs::write(folder.path().join("notes.txt"), "").unwrap();

        let open = folder.path().join("work");
        let libraries = list_copied_libraries(folder.path(), &open, version()).unwrap();
        let listed: Vec<_> = libraries
            .iter()
            .map(|library| (library.name.as_str(), library.is_open, library.contents))
            .collect();
        use CopiedLibraryContents::{Empty, Library, Other, UnsupportedLibrary};
        assert_eq!(
            listed,
            [
                ("future", false, UnsupportedLibrary),
                ("Home", false, Library),
                ("models", false, Empty),
                ("photos", false, Other),
                ("work", true, Library),
            ]
        );

        assert_eq!(copied_library_path(folder.path(), "work"), Some(open));
        for name in ["", ".", "..", "/etc", "../work", "work/..", "work/"] {
            assert_eq!(copied_library_path(folder.path(), name), None, "{name:?}");
        }
    }

    #[test]
    fn creates_a_library_only_in_an_empty_folder() {
        let folder = tempfile::tempdir().unwrap();
        let can_open = |path: &Path| !LibraryStatus::read(path, version(), false).open_blocked;
        let new = folder.path().join("new");
        std::fs::create_dir(&new).unwrap();
        create_if_empty(&new, version());
        assert!(can_open(&new));

        let other = folder.path().join("other");
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("photo.jpg"), "").unwrap();
        create_if_empty(&other, version());
        assert!(!can_open(&other));
        assert_eq!(std::fs::read_dir(&other).unwrap().count(), 1);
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
