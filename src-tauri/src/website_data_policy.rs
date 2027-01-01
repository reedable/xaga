//! Which website data Xaga keeps, and when it deletes the rest.

#[cfg(not(target_os = "macos"))]
use crate::error::AppError;
#[cfg(not(target_os = "macos"))]
use tauri::AppHandle;

/// Whether this run's main window uses the persistent store. WebKit cannot
/// remove it until the next launch.
pub(crate) struct MainStoreOpen(pub(crate) bool);

#[cfg(target_os = "macos")]
mod native {
    use std::time::Duration;

    use objc2::MainThreadMarker;
    use tauri::{AppHandle, Manager};
    use tokio::sync::oneshot;

    use super::MainStoreOpen;
    use crate::{
        article_loader::domain_store_id,
        error::AppError,
        webkit::{website_data, webview_policy::MAIN_STORE_ID},
    };

    const CLEAR_TIMEOUT: Duration = Duration::from_secs(30);

    /// Deletes data of websites that are no longer kept, and main window state
    /// once its preference is off. The next launch retries anything left.
    pub(crate) fn remove_unkept(app: &AppHandle) {
        let main_store_open = app.try_state::<MainStoreOpen>().is_some_and(|open| open.0);
        let scheduled = app.run_on_main_thread(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            // Another process can have changed the preferences, and an unreadable
            // file must not look like an empty list of kept websites.
            let Some(settings) = crate::settings::settings_path()
                .ok()
                .and_then(|path| crate::settings::read_settings(&path))
            else {
                log::warn!("website data: settings are unavailable; nothing was removed");
                return;
            };
            let keep_main = main_store_open || settings.persist_main_window_view();
            let kept: Vec<_> = settings
                .allowed_domains
                .iter()
                .flatten()
                .map(|domain| domain_store_id(domain))
                .chain(keep_main.then_some(MAIN_STORE_ID))
                .collect();
            website_data::remove_unkept(
                mtm,
                move |id| kept.contains(id),
                |removed| {
                    if !removed {
                        log::warn!("website data: some unkept data remains until the next launch");
                    }
                },
            );
        });
        if let Err(error) = scheduled {
            log::warn!("website data: removal was not scheduled: {error}");
        }
    }

    /// Finishes a clear that relaunched Xaga, and deletes the default store that
    /// earlier versions used.
    pub(crate) fn delete_before_webkit_starts(app: &AppHandle) {
        if let Some(webkit) = website_data::webkit_directory()
            && let Err(error) = website_data::finish_clear_at_launch(&webkit, MAIN_STORE_ID)
        {
            use tauri_plugin_dialog::DialogExt;
            log::error!("startup: website data was not cleared: {}", error.kind());
            app.dialog()
                .message("Xaga tries again the next time you open it.")
                .title("Some website data couldn’t be cleared.")
                .kind(tauri_plugin_dialog::MessageDialogKind::Error)
                .show(|_| {});
        }
        for directory in website_data::default_store_directories() {
            if let Err(error) = website_data::remove_leftover(&directory) {
                log::warn!(
                    "startup: leftover website data was not removed: {}",
                    error.kind()
                );
            }
        }
    }

    /// Clears website data and relaunches Xaga, which deletes the emptied files.
    /// After an error Xaga keeps running.
    pub(crate) async fn clear(app: &AppHandle) -> Result<(), AppError> {
        let (tx, rx) = oneshot::channel();
        app.run_on_main_thread(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            website_data::clear_websites(mtm, MAIN_STORE_ID, move |cleared| {
                let _ = tx.send(cleared);
            });
        })
        .map_err(|error| error.to_string())?;
        match tokio::time::timeout(CLEAR_TIMEOUT, rx).await {
            Ok(Ok(true)) => {}
            _ => return Err(AppError::WebsiteDataRemains),
        }
        let ready = tokio::task::spawn_blocking(|| {
            website_data::default_store_directories()
                .iter()
                .all(|directory| website_data::finish_removing(directory))
                && website_data::webkit_directory()
                    .is_some_and(|webkit| website_data::request_clear_at_launch(&webkit).is_ok())
        })
        .await;
        if !matches!(ready, Ok(true)) {
            return Err(AppError::WebsiteDataRemains);
        }
        crate::begin_shutdown(app, true, true);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub(crate) use native::{clear, delete_before_webkit_starts, remove_unkept};

#[cfg(not(target_os = "macos"))]
pub(crate) fn remove_unkept(_app: &AppHandle) {}

#[cfg(not(target_os = "macos"))]
pub(crate) async fn clear(_app: &AppHandle) -> Result<(), AppError> {
    Err(AppError::WebsiteDataRemains)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use crate::webkit::website_data::{
        finish_clear_at_launch, finish_removing, request_clear_at_launch,
    };

    #[test]
    fn a_requested_clear_keeps_other_folders_and_retries_after_a_failure() {
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        let webkit = root.path().join("app");
        let store = |name: &str| webkit.join("WebsiteDataStore").join(name);
        let main = store("3a3f461d-3983-49ea-838b-0c49af69afc4");
        let website = store("11111111-1111-1111-1111-111111111111");
        let rules = webkit.join("ContentRuleLists");
        let default = webkit.join("WebsiteData");
        for directory in [&main, &website, &rules, &default] {
            std::fs::create_dir_all(directory).unwrap();
            std::fs::write(directory.join("record"), "example.org").unwrap();
        }
        let finish =
            || finish_clear_at_launch(&webkit, crate::webkit::webview_policy::MAIN_STORE_ID);

        // An ordinary launch keeps every store.
        finish().unwrap();
        assert!(website.exists() && default.exists());

        request_clear_at_launch(&webkit).unwrap();
        let set_mode = |mode| {
            std::fs::set_permissions(&website, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set_mode(0o500);
        assert!(finish().is_err());
        assert!(website.exists());
        set_mode(0o700);
        finish().unwrap();
        assert!(!website.exists() && !default.exists());
        assert!(main.join("record").exists() && rules.join("record").exists());

        // The request is done, so a later launch keeps new data.
        std::fs::create_dir_all(&website).unwrap();
        finish().unwrap();
        assert!(website.exists());
    }

    #[test]
    fn leftover_data_that_cannot_be_deleted_are_not_reported_as_gone() {
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("WebKit");
        assert!(finish_removing(&directory));

        let locked = root.path().join("WebKit.removing/locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("record"), "data").unwrap();
        let set_mode = |mode| {
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set_mode(0o500);
        assert!(!finish_removing(&directory));
        set_mode(0o700);
        assert!(finish_removing(&directory));
    }
}
