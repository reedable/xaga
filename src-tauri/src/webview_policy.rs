//! Native macOS policy, applied before constructing a WKWebView.
//!
//! An HTTP proxy does not contain WebRTC or all speculative DNS lookups.
//! Disable these in the engine, including subframes, before loading content.

use objc2::{
    MainThreadMarker, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
    sel,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSString, NSUUID};
use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};

pub const INDEXED_DB_POLICY_ERROR: &str = "IndexedDB restriction could not be enforced";

pub fn configuration() -> Result<Retained<WKWebViewConfiguration>, String> {
    let mtm = MainThreadMarker::new().ok_or("WebView policy requires the main thread")?;
    // SAFETY: created on the main thread, before any WebView uses it.
    let config = unsafe { WKWebViewConfiguration::new(mtm) };
    // SAFETY: the configuration owns live WKPreferences; we are on the main
    // thread. These WebKit SPI selectors take/return Objective-C BOOL. Check
    // availability and read back the value; never load content unprotected.
    unsafe {
        let prefs = config.preferences();
        if !prefs.respondsToSelector(sel!(_setPeerConnectionEnabled:))
            || !prefs.respondsToSelector(sel!(_peerConnectionEnabled))
        {
            return Err("WebKit cannot enforce Xaga's WebRTC policy".into());
        }
        let _: () = msg_send![&*prefs, _setPeerConnectionEnabled: Bool::NO];
        let enabled: Bool = msg_send![&*prefs, _peerConnectionEnabled];
        if enabled.as_bool() {
            return Err("WebKit did not disable WebRTC".into());
        }
        // Speculative DNS can bypass an HTTP proxy on some WebKit versions.
        // Disable it in the engine too; a page's dns-prefetch hint must not
        // resolve .local before the proxy ever receives a request.
        if !prefs.respondsToSelector(sel!(_setDNSPrefetchingEnabled:))
            || !prefs.respondsToSelector(sel!(_dnsPrefetchingEnabled))
        {
            return Err("WebKit cannot enforce Xaga's DNS prefetch policy".into());
        }
        let _: () = msg_send![&*prefs, _setDNSPrefetchingEnabled: Bool::NO];
        let enabled: Bool = msg_send![&*prefs, _dnsPrefetchingEnabled];
        if enabled.as_bool() {
            return Err("WebKit did not disable DNS prefetch".into());
        }
    }
    Ok(config)
}

fn disable_indexed_db(config: &WKWebViewConfiguration) -> Result<(), String> {
    // SAFETY: the loader supplies its main-thread configuration before creating a webview.
    // Check each private WebKit selector before using its declared Objective-C signature.
    unsafe {
        let prefs = config.preferences();
        let class = objc2::class!(WKPreferences);
        if class.class_method(sel!(_features)).is_none()
            || !prefs.respondsToSelector(sel!(_setEnabled:forFeature:))
            || !prefs.respondsToSelector(sel!(_isEnabledForFeature:))
        {
            return Err("WebKit cannot configure IndexedDB".into());
        }
        let features: Retained<NSArray<AnyObject>> = msg_send![class, _features];
        for feature in features.to_vec() {
            let has_key: Bool = msg_send![&*feature, respondsToSelector: sel!(key)];
            if !has_key.as_bool() {
                continue;
            }
            let key: Retained<NSString> = msg_send![&*feature, key];
            if &*key != objc2_foundation::ns_string!("IndexedDBAPIEnabled") {
                continue;
            }
            let _: () = msg_send![&*prefs, _setEnabled: Bool::NO, forFeature: &*feature];
            let enabled: Bool = msg_send![&*prefs, _isEnabledForFeature: &*feature];
            if enabled.as_bool() {
                return Err("WebKit did not disable IndexedDB".into());
            }
            return Ok(());
        }
    }
    Err("WebKit does not expose its IndexedDB preference".into())
}

pub fn loader_configuration(
    identifier: Option<[u8; 16]>,
    indexed_db_allowed: bool,
) -> Result<Retained<WKWebViewConfiguration>, String> {
    let config = configuration()?;
    if !indexed_db_allowed {
        disable_indexed_db(&config).map_err(|err| {
            log::warn!("IndexedDB policy unavailable: {err}");
            INDEXED_DB_POLICY_ERROR.to_owned()
        })?;
    }
    let mtm = MainThreadMarker::new().ok_or("WebView policy requires the main thread")?;
    // Wry uses an explicitly supplied configuration's data store, ignoring its
    // incognito/data_store_identifier builder options. Preserve that isolation.
    // SAFETY: main thread; named data stores are available on our macOS 14+
    // deployment target. The configuration retains the supplied store.
    unsafe {
        let store = match identifier {
            Some(bytes) => {
                WKWebsiteDataStore::dataStoreForIdentifier(&NSUUID::from_bytes(bytes), mtm)
            }
            None => WKWebsiteDataStore::nonPersistentDataStore(mtm),
        };
        config.setWebsiteDataStore(&store);
    };
    Ok(config)
}

/// Proxy configuration belongs to the data store. Give each trusted UI webview
/// its own store so configuring one cannot change a loader's network policy.
pub fn ui_configuration() -> Result<Retained<WKWebViewConfiguration>, String> {
    let config = configuration()?;
    let mtm = MainThreadMarker::new().ok_or("UI policy requires main thread")?;
    // SAFETY: the main-thread configuration retains its own ephemeral store.
    unsafe {
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
    }
    Ok(config)
}
