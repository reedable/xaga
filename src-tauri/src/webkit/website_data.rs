//! Removal of the website data WebKit keeps for this app on macOS.
//!
//! WebKit chooses the folders, by bundle identifier. A store that was used in
//! this run stays in use for a while after its last window closes, so WebKit
//! deletes its records in place and its folder is removed at a later launch.
//!
//! Call the functions that take a `MainThreadMarker` after the first webview
//! exists: WebKit crashes when its stores are listed before it has started. Call
//! the functions that delete folders before that.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    ptr::NonNull,
};

use block2::RcBlock;
use objc2::{MainThreadMarker, msg_send, rc::Retained, sel};
use objc2_foundation::{
    NSArray, NSBundle, NSDate, NSError, NSProcessInfo, NSSet, NSString, NSUUID,
};
use objc2_web_kit::{WKWebsiteDataRecord, WKWebsiteDataStore};

pub type StoreId = [u8; 16];

/// Wraps a one-time callback for a WebKit completion block, which is `Fn`.
fn once<T>(callback: impl FnOnce(T) + 'static) -> impl Fn(T) + 'static {
    let callback = Cell::new(Some(callback));
    move |value| {
        if let Some(callback) = callback.take() {
            callback(value);
        }
    }
}

/// Every kind of data, including records WebKit does not list publicly, such as
/// the sites it has observed for tracking prevention.
fn data_types(mtm: MainThreadMarker) -> Retained<NSSet<NSString>> {
    let class = objc2::class!(WKWebsiteDataStore);
    if class
        .class_method(sel!(_allWebsiteDataTypesIncludingPrivate))
        .is_some()
    {
        // SAFETY: the class method takes no arguments and returns an NSSet of strings.
        return unsafe { msg_send![class, _allWebsiteDataTypesIncludingPrivate] };
    }
    // SAFETY: main thread.
    unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) }
}

fn store_ids(mtm: MainThreadMarker, done: impl FnOnce(Vec<StoreId>) + 'static) {
    let done = once(done);
    let block = RcBlock::new(move |ids: NonNull<NSArray<NSUUID>>| {
        // SAFETY: WebKit passes a live array for the duration of the callback.
        let ids = unsafe { ids.as_ref() };
        done(ids.to_vec().iter().map(|id| id.as_bytes()).collect());
    });
    // SAFETY: main thread; the block matches the declared signature.
    unsafe { WKWebsiteDataStore::fetchAllDataStoreIdentifiers(&block, mtm) };
}

/// Deletes a store's records and reports whether none remain.
fn clear(
    store: Retained<WKWebsiteDataStore>,
    mtm: MainThreadMarker,
    done: impl FnOnce(bool) + 'static,
) {
    let types = data_types(mtm);
    let checked_store = store.clone();
    let checked_types = types.clone();
    let removed = once(move |()| {
        let done = once(done);
        let block = RcBlock::new(move |records: NonNull<NSArray<WKWebsiteDataRecord>>| {
            // SAFETY: WebKit passes a live array for the duration of the callback.
            done(unsafe { records.as_ref() }.is_empty());
        });
        // SAFETY: completion handlers run on the main thread.
        unsafe {
            checked_store.fetchDataRecordsOfTypes_completionHandler(&checked_types, &block);
        }
    });
    let block = RcBlock::new(move || removed(()));
    // SAFETY: main thread; the store is retained until the check completes.
    unsafe {
        store.removeDataOfTypes_modifiedSince_completionHandler(
            &types,
            &NSDate::distantPast(),
            &block,
        );
    }
}

fn clear_each(
    mut stores: Vec<Retained<WKWebsiteDataStore>>,
    mtm: MainThreadMarker,
    cleared: bool,
    done: impl FnOnce(bool) + 'static,
) {
    match stores.pop() {
        None => done(cleared),
        // Boxed so the recursive callback has one type.
        Some(store) => clear(
            store,
            mtm,
            Box::new(move |empty: bool| {
                let done: Box<dyn FnOnce(bool)> = Box::new(done);
                clear_each(stores, mtm, cleared && empty, done);
            }) as Box<dyn FnOnce(bool)>,
        ),
    }
}

/// Clears the default store and every named store except `main_store`, and
/// reports whether all of them are empty.
pub fn clear_websites(
    mtm: MainThreadMarker,
    main_store: StoreId,
    done: impl FnOnce(bool) + 'static,
) {
    store_ids(mtm, move |ids| {
        // SAFETY: main thread; completion handlers also run there.
        let mut stores = vec![unsafe { WKWebsiteDataStore::defaultDataStore(mtm) }];
        stores.extend(
            ids.into_iter()
                .filter(|id| *id != main_store)
                .map(|id| unsafe {
                    WKWebsiteDataStore::dataStoreForIdentifier(&NSUUID::from_bytes(id), mtm)
                }),
        );
        clear_each(stores, mtm, true, done);
    });
}

/// Deletes the stores that `is_kept` rejects. A store in use has its records
/// deleted now and is found again by the next call. Reports whether every
/// rejected store is gone or empty.
pub fn remove_unkept(
    mtm: MainThreadMarker,
    is_kept: impl Fn(&StoreId) -> bool + 'static,
    done: impl FnOnce(bool) + 'static,
) {
    store_ids(mtm, move |mut ids| {
        ids.retain(|id| !is_kept(id));
        remove_each(ids, mtm, true, Box::new(done));
    });
}

fn remove_each(
    mut ids: Vec<StoreId>,
    mtm: MainThreadMarker,
    removed: bool,
    done: Box<dyn FnOnce(bool)>,
) {
    let Some(id) = ids.pop() else {
        return done(removed);
    };
    let next = once(move |error: *mut NSError| {
        if error.is_null() {
            return remove_each(ids, mtm, removed, done);
        }
        // SAFETY: completion handlers run on the main thread.
        let store =
            unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&NSUUID::from_bytes(id), mtm) };
        clear(store, mtm, move |empty| {
            remove_each(ids, mtm, removed && empty, done);
        });
    });
    let block = RcBlock::new(next);
    // SAFETY: main thread; the block matches the declared signature.
    unsafe {
        WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(
            &NSUUID::from_bytes(id),
            &block,
            mtm,
        );
    }
}

/// WebKit uses the bundle identifier, or the process name without a bundle.
fn identity() -> String {
    NSBundle::mainBundle()
        .bundleIdentifier()
        .unwrap_or_else(|| NSProcessInfo::processInfo().processName())
        .to_string()
}

/// The folder where WebKit keeps this app's website stores.
pub fn webkit_directory() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join("Library/WebKit").join(identity()))
}

/// The folders of the default store, which no Xaga webview uses now.
pub fn default_store_directories() -> Vec<PathBuf> {
    let caches = dirs::cache_dir().map(|caches| caches.join(identity()).join("WebKit"));
    let data = webkit_directory().map(|webkit| webkit.join("WebsiteData"));
    caches.into_iter().chain(data).collect()
}

fn retired(directory: &Path) -> PathBuf {
    directory.with_extension("removing")
}

/// Deletes a folder that was moved aside at launch and is still there, and
/// reports whether it is gone.
pub fn finish_removing(directory: &Path) -> bool {
    let retired = retired(directory);
    // The launch deletion can still be running, so only the outcome counts.
    let _ = std::fs::remove_dir_all(&retired);
    matches!(retired.try_exists(), Ok(false))
}

/// Removes a folder that WebKit does not have open. Call before creating a
/// webview: the folder is moved aside at once and deleted in the background.
pub fn remove_leftover(directory: &Path) -> std::io::Result<()> {
    let retired = retired(directory);
    match std::fs::rename(directory, &retired) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        // An interrupted deletion can still occupy the retired name.
        Err(_) if retired.exists() => std::fs::remove_dir_all(directory)?,
        Err(error) => return Err(error),
    }
    if retired.exists() {
        std::thread::spawn(move || {
            // The next launch retries whatever remains.
            let _ = std::fs::remove_dir_all(retired);
        });
    }
    Ok(())
}

/// Marks a clear that the next launch must finish. Kept beside the stores, so
/// that it applies only to this app identity.
const CLEAR_MARKER: &str = "xaga-clear-at-launch";

/// Asks the next launch to delete the website stores' files. WebKit keeps some
/// open, and its databases can hold deleted site names in unused pages.
pub fn request_clear_at_launch(webkit: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(webkit)?;
    std::fs::write(webkit.join(CLEAR_MARKER), "")
}

/// Finishes a requested clear by deleting every store's folder except
/// `main_store`. Call before WebKit starts. After an error the request stays,
/// so the next launch retries.
pub fn finish_clear_at_launch(webkit: &Path, main_store: StoreId) -> std::io::Result<()> {
    let marker = webkit.join(CLEAR_MARKER);
    if !marker.try_exists()? {
        return Ok(());
    }
    remove_directory(&webkit.join("WebsiteData"))?;
    let main_store = NSUUID::from_bytes(main_store).to_string();
    match std::fs::read_dir(webkit.join("WebsiteDataStore")) {
        Ok(stores) => {
            for store in stores {
                let store = store?;
                let is_main = store
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&main_store);
                if store.file_type()?.is_dir() && !is_main {
                    remove_directory(&store.path())?;
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    std::fs::remove_file(marker)
}

fn remove_directory(directory: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(directory) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
