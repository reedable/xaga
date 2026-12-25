//! Clears website data that WebKit saved for a disposable app identity.
//!
//! WebKit keys its folders by bundle identifier, or by process name without a
//! bundle, so the same checks run in a temporary app bundle and as a plain
//! executable. No page is fetched, and only the disposable identities' folders
//! are touched.

#[cfg(target_os = "macos")]
#[path = "../src/website_data.rs"]
mod website_data;
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "../src/webview_policy.rs"]
mod webview_policy;

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("Website data checks apply to macOS only");
}

#[cfg(target_os = "macos")]
fn main() {
    if let Ok(phase) = std::env::var("XAGA_WEBSITE_DATA_PHASE") {
        checks::run(&phase);
        return;
    }
    let executable = std::env::current_exe().unwrap();
    let bundle = tempfile::tempdir().unwrap();
    let bundle_id = format!("app.xaga.test-website-data-{}", std::process::id());
    let contents = bundle.path().join("Disposable.app/Contents");
    std::fs::create_dir_all(contents.join("MacOS")).unwrap();
    let bundled = contents.join("MacOS/disposable");
    std::fs::copy(&executable, &bundled).unwrap();
    std::fs::write(
        contents.join("Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{bundle_id}</string>
<key>CFBundleExecutable</key><string>disposable</string>
<key>CFBundleName</key><string>Another Name</string>
</dict></plist>"#
        ),
    )
    .unwrap();
    let process_name = executable
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();

    // The identities are independent, so check both at once.
    let runs = [(bundled, bundle_id), (executable, process_name)].map(|(program, identity)| {
        std::thread::spawn(move || {
            let _cleanup = Cleanup(identity.clone());
            for phase in ["clear", "next-launch"] {
                let status = std::process::Command::new(&program)
                    .env("XAGA_WEBSITE_DATA_PHASE", phase)
                    .env("XAGA_WEBSITE_DATA_IDENTITY", &identity)
                    .status()
                    .unwrap();
                assert!(status.success(), "{identity}: {phase}");
            }
            println!("PASS: website data cleared for {identity}");
        })
    });
    for run in runs {
        run.join().unwrap();
    }
}

/// Deletes the folders WebKit created for a disposable identity.
#[cfg(target_os = "macos")]
struct Cleanup(String);

#[cfg(target_os = "macos")]
impl Drop for Cleanup {
    fn drop(&mut self) {
        let library = dirs::home_dir().unwrap().join("Library");
        for folder in ["WebKit", "Caches", "HTTPStorages"] {
            let _ = std::fs::remove_dir_all(library.join(folder).join(&self.0));
        }
        let cookies = format!("{}.binarycookies", self.0);
        let _ = std::fs::remove_file(library.join("HTTPStorages").join(cookies));
    }
}

#[cfg(target_os = "macos")]
mod checks {
    use std::{
        cell::RefCell,
        ptr::NonNull,
        rc::Rc,
        time::{Duration, Instant},
    };

    use block2::RcBlock;
    use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSArray, NSDate, NSRect, NSRunLoop, NSString, NSURL, NSUUID};
    use objc2_web_kit::{
        WKWebView, WKWebViewConfiguration, WKWebsiteDataRecord, WKWebsiteDataStore,
    };

    use super::{website_data, webview_policy::MAIN_STORE_ID};

    const KEPT: [u8; 16] = [0x11; 16];
    const REMOVED: [u8; 16] = [0x22; 16];

    fn wait<T: 'static>(start: impl FnOnce(Box<dyn FnOnce(T)>)) -> T {
        let result = Rc::new(RefCell::new(None));
        let output = result.clone();
        start(Box::new(move |value| {
            *output.borrow_mut() = Some(value);
        }));
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(value) = result.borrow_mut().take() {
                return value;
            }
            assert!(Instant::now() < deadline, "WebKit did not answer");
            spin(0.02);
        }
    }

    fn spin(seconds: f64) {
        NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
    }

    fn named(id: [u8; 16], mtm: MainThreadMarker) -> Retained<WKWebsiteDataStore> {
        unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&NSUUID::from_bytes(id), mtm) }
    }

    fn records(store: &WKWebsiteDataStore, mtm: MainThreadMarker) -> usize {
        wait(|done| {
            let done = RefCell::new(Some(done));
            let block = RcBlock::new(move |records: NonNull<NSArray<WKWebsiteDataRecord>>| {
                let count = unsafe { records.as_ref() }.len();
                if let Some(done) = done.borrow_mut().take() {
                    done(count);
                }
            });
            unsafe {
                store.fetchDataRecordsOfTypes_completionHandler(
                    &WKWebsiteDataStore::allWebsiteDataTypes(mtm),
                    &block,
                );
            }
        })
    }

    /// Opens a page that saves a cookie and local storage, and waits for the record.
    fn open_page(store: &WKWebsiteDataStore, mtm: MainThreadMarker) -> Retained<WKWebView> {
        let base = NSURL::URLWithString(&NSString::from_str("https://example.org/")).unwrap();
        let view = unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            config.setWebsiteDataStore(store);
            let view = WKWebView::initWithFrame_configuration(
                WKWebView::alloc(mtm),
                NSRect::ZERO,
                &config,
            );
            view.loadHTMLString_baseURL(
                &NSString::from_str(
                    "<script>localStorage.setItem('a', 'b'); document.cookie = 'a=b; max-age=9999'</script>",
                ),
                Some(&base),
            );
            view
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while records(store, mtm) == 0 {
            assert!(Instant::now() < deadline, "the page saved no data");
            spin(0.1);
        }
        view
    }

    fn store_ids(mtm: MainThreadMarker) -> Vec<[u8; 16]> {
        let mut ids: Vec<[u8; 16]> = wait(|done| {
            let done = RefCell::new(Some(done));
            let block = RcBlock::new(move |ids: NonNull<NSArray<NSUUID>>| {
                let ids = unsafe { ids.as_ref() }.to_vec();
                if let Some(done) = done.borrow_mut().take() {
                    done(ids.iter().map(|id| id.as_bytes()).collect());
                }
            });
            unsafe { WKWebsiteDataStore::fetchAllDataStoreIdentifiers(&block, mtm) };
        });
        ids.sort_unstable();
        ids
    }

    pub fn run(phase: &str) {
        let mtm = MainThreadMarker::new().expect("main thread");
        let _app = NSApplication::sharedApplication(mtm);
        let identity = std::env::var("XAGA_WEBSITE_DATA_IDENTITY").unwrap();
        let caches = website_data::default_cache_directory().unwrap();
        assert_eq!(
            caches,
            dirs::cache_dir().unwrap().join(&identity).join("WebKit")
        );
        match phase {
            "clear" => clear(mtm, &identity),
            "next-launch" => next_launch(mtm, &caches),
            _ => unreachable!(),
        }
    }

    fn clear(mtm: MainThreadMarker, identity: &str) {
        let default = unsafe { WKWebsiteDataStore::defaultDataStore(mtm) };
        let (kept, main, removed) = (
            named(KEPT, mtm),
            named(MAIN_STORE_ID, mtm),
            named(REMOVED, mtm),
        );
        // The pages stay open throughout.
        let _pages = [&default, &kept, &main].map(|store| open_page(store, mtm));
        let saved = dirs::home_dir()
            .unwrap()
            .join("Library/WebKit")
            .join(identity);
        assert!(saved.is_dir(), "WebKit did not use the expected identity");

        assert!(wait(|done| {
            website_data::clear_websites(mtm, MAIN_STORE_ID, done)
        }));
        assert_eq!(records(&default, mtm), 0);
        assert_eq!(records(&kept, mtm), 0);
        assert_ne!(records(&main, mtm), 0, "main window state must stay");

        // A website removed while its page is open loses its records at once.
        let _page = open_page(&removed, mtm);
        assert!(wait(|done| {
            website_data::remove_unkept(mtm, |id| [KEPT, MAIN_STORE_ID].contains(id), done)
        }));
        assert_eq!(records(&removed, mtm), 0);
    }

    fn next_launch(mtm: MainThreadMarker, caches: &std::path::Path) {
        assert!(caches.is_dir(), "the default store left caches");
        website_data::remove_leftover_caches(caches).unwrap();
        assert!(!caches.exists());
        assert!(website_data::finish_removing_leftover_caches(caches));
        // Repeating it with nothing left is not an error.
        website_data::remove_leftover_caches(caches).unwrap();

        // WebKit must start before its stores are listed.
        let _webkit = unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) };
        assert_eq!(store_ids(mtm), [KEPT, REMOVED, MAIN_STORE_ID]);
        assert!(wait(|done| {
            website_data::remove_unkept(mtm, |id| [KEPT, MAIN_STORE_ID].contains(id), done)
        }));
        assert_eq!(store_ids(mtm), [KEPT, MAIN_STORE_ID]);
        // Main window state goes too once nothing keeps it.
        assert!(wait(|done| website_data::remove_unkept(
            mtm,
            |_| false,
            done
        )));
        assert!(store_ids(mtm).is_empty());
    }
}
