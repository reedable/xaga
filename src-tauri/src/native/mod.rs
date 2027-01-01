//! Native-only orchestration: operations that act on a file the user picks in a
//! native dialog. The app shell (menu) starts most of them. A command can start one
//! too, but it never passes or receives the path.
//!
//! These take ambient authority (a filesystem path) that must not come from the
//! renderer. Each `*_dialog` helper opens the file dialog on the Rust side and
//! calls the corresponding orchestration function directly, so there is no
//! `#[tauri::command]` for a compromised webview to invoke. Completion is
//! reported to the frontend via an event carrying the pre-refactor payload
//! (`{ result?, error? }`): the UI refreshes on success and shows the error on
//! failure, exactly as when the JS layer drove the call.
//!
//! See docs/architecture/security/command_surface.md (why) and
//! docs/architecture/runtime/layer_ownership.md (why the orchestration stays here).

pub(crate) mod bookmarks;
pub(crate) mod feeds;

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use xaga_core::persistence::bookmarks::ExportedArticles;

use crate::AppState;

/// Convert the dialog's picked file to a `PathBuf`, or `None` (cancelled / bad
/// path) — in which case no work runs and no event fires.
fn picked_path(picked: Option<tauri_plugin_dialog::FilePath>) -> Option<PathBuf> {
    match picked?.into_path() {
        Ok(p) => Some(p),
        Err(e) => {
            log::warn!("dialog returned an unusable path: {e}");
            None
        }
    }
}

/// Asks where to save a backup of `library`, or returns `None` if the user cancels.
pub(crate) async fn choose_backup_folder(app: &AppHandle, library: &Path) -> Option<PathBuf> {
    loop {
        let mut picker = app.dialog().file();
        if let Some(parent) = library
            .canonicalize()
            .ok()
            .as_deref()
            .and_then(Path::parent)
        {
            picker = picker.set_directory(parent);
        }
        let (picked, folder) = tokio::sync::oneshot::channel();
        #[cfg(desktop)]
        picker.pick_folder(|folder| {
            let _ = picked.send(folder);
        });
        // iOS refuses the upgrade that asks for a folder.
        #[cfg(mobile)]
        drop((picker, picked));
        let folder = picked_path(folder.await.ok()?)?;
        if !xaga_core::library::is_in_library(library, &folder) {
            return Some(folder);
        }
        let (closed, message) = tokio::sync::oneshot::channel();
        app.dialog()
            .message("Choose a folder outside the library.")
            .title("The backup cannot be saved inside the library")
            .kind(MessageDialogKind::Warning)
            .show(|_| {
                let _ = closed.send(());
            });
        let _ = message.await;
    }
}

pub(crate) fn import_feeds_dialog(app: &AppHandle) {
    let app = app.clone();
    app.dialog()
        .file()
        .add_filter("OPML", &["opml", "xml"])
        .pick_file(move |picked| {
            let Some(path) = picked_path(picked) else {
                return;
            };
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                let outcome = match feeds::import_feeds(&app, state.inner(), &path).await {
                    Ok(result) => crate::events::Outcome {
                        result: Some(result),
                        error: None,
                    },
                    Err(e) => {
                        log::warn!("import_feeds: {}", e.code());
                        crate::events::Outcome {
                            result: None,
                            error: Some(e.import_export_error()),
                        }
                    }
                };
                crate::events::emit_app(&app, crate::events::AppEvent::FeedsImported(outcome));
            });
        });
}

pub(crate) fn export_feeds_dialog(app: &AppHandle) {
    let app = app.clone();
    app.dialog()
        .file()
        .add_filter("OPML", &["opml"])
        .set_file_name("feeds.opml")
        .save_file(move |picked| {
            let Some(path) = picked_path(picked) else {
                return;
            };
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                let error = feeds::export_feeds(state.inner(), &path).await.err();
                if let Some(ref e) = error {
                    log::warn!("export_feeds: {}", e.code());
                }
                crate::events::emit_app(
                    &app,
                    crate::events::AppEvent::FeedsExported(crate::events::Outcome {
                        result: None,
                        error: error
                            .as_ref()
                            .map(crate::error::AppError::import_export_error),
                    }),
                );
            });
        });
}

pub(crate) fn import_bookmarks_dialog(app: &AppHandle) {
    let app = app.clone();
    app.dialog()
        .file()
        .add_filter("Bookmarks", &["html", "htm"])
        .pick_file(move |picked| {
            let Some(path) = picked_path(picked) else {
                return;
            };
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                let emit = |event| crate::events::emit_domain(&app, event);
                let outcome = match bookmarks::import_bookmarks(state.inner(), &path, emit).await {
                    Ok(result) => crate::events::Outcome {
                        result: Some(result),
                        error: None,
                    },
                    Err(e) => {
                        log::warn!("import_bookmarks: {}", e.code());
                        crate::events::Outcome {
                            result: None,
                            error: Some(e.import_export_error()),
                        }
                    }
                };
                crate::events::emit_app(&app, crate::events::AppEvent::BookmarksImported(outcome));
            });
        });
}

/// Exports every Saved article.
pub(crate) fn export_saved_articles_dialog(app: &AppHandle) {
    export_articles_dialog(app, ExportedArticles::Saved, "Saved Articles.html".into());
}

/// Exports the articles of one Tag. `tag_name` only suggests the file name.
pub(crate) fn export_tagged_articles_dialog(app: &AppHandle, tag_id: String, tag_name: &str) {
    let file_name = bookmarks::tag_file_name(tag_name);
    export_articles_dialog(app, ExportedArticles::Tagged(tag_id), file_name);
}

fn export_articles_dialog(app: &AppHandle, articles: ExportedArticles, file_name: String) {
    let app = app.clone();
    app.dialog()
        .file()
        .add_filter("Bookmarks", &["html"])
        .set_file_name(file_name)
        .save_file(move |picked| {
            let Some(path) = picked_path(picked) else {
                return;
            };
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                let error = bookmarks::export_articles(state.inner(), &articles, &path)
                    .await
                    .err();
                if let Some(ref e) = error {
                    log::warn!("export_articles: {}", e.code());
                }
                crate::events::emit_app(
                    &app,
                    crate::events::AppEvent::BookmarksExported(crate::events::Outcome {
                        result: None,
                        error: error
                            .as_ref()
                            .map(crate::error::AppError::import_export_error),
                    }),
                );
            });
        });
}
