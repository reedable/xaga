//! Direct WebKit downloads on the loader's isolated view. No model response is
//! navigated into a document, including JSON, HTML errors and redirect bodies.
use crate::loader_download::LoaderDownloads;
use block2::RcBlock;
use objc2::{
    DeclaredClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject,
};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSObject, NSObjectProtocol, NSProgressReporting, NSString,
    NSURL, NSURLRequest, NSURLResponse,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate, WKDownloadRedirectPolicy, WKWebView};
use std::{cell::RefCell, collections::HashMap, ptr::NonNull, sync::Arc};
use tauri::Manager;

thread_local! {
    static ACTIVE: RefCell<HashMap<String, Retained<ModelDownloadDelegate>>> = RefCell::new(HashMap::new());
}
struct DownloadState {
    id: String,
    url: String,
    app: tauri::AppHandle,
    downloads: LoaderDownloads,
    proxy: Arc<xaga_core::network_proxy::ScopedProxy>,
    download: RefCell<Option<Retained<WKDownload>>>,
    redirect: RefCell<Option<RcBlock<dyn Fn(WKDownloadRedirectPolicy)>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DownloadState]
    struct ModelDownloadDelegate;
    unsafe impl NSObjectProtocol for ModelDownloadDelegate {}
    unsafe impl WKDownloadDelegate for ModelDownloadDelegate {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn destination(
            &self,
            _download: &WKDownload,
            response: &NSURLResponse,
            _name: &NSString,
            completion: &block2::DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            let state = self.ivars();
            // Response metadata is a refusal hint, never the validator selector.
            let status = response
                .downcast_ref::<NSHTTPURLResponse>()
                .map(|http| http.statusCode());
            let final_url = response
                .URL()
                .and_then(|url| url.absoluteString())
                .map(|url| url.to_string())
                .unwrap_or_else(|| state.url.clone());
            if !status.is_some_and(|status| (200..300).contains(&status)) {
                state
                    .downloads
                    .observe_native(true, false, &state.url, &final_url, None, None);
                state.downloads.fail(match status {
                    Some(status) => format!("model download received HTTP {status}"),
                    None => "model download received a non-HTTP response".into(),
                });
                completion.call((std::ptr::null_mut(),));
                return;
            }
            match state.downloads.request(&state.url) {
                Ok(path) => {
                    state.downloads.observe_native(
                        true,
                        true,
                        &state.url,
                        &final_url,
                        Some(path.to_string_lossy().into_owned()),
                        None,
                    );
                    let destination =
                        NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
                    completion.call((Retained::as_ptr(&destination).cast_mut(),));
                }
                Err(reason) => {
                    state.downloads.rejected(reason);
                    state
                        .downloads
                        .fail("cannot start model download staging".into());
                    completion.call((std::ptr::null_mut(),));
                }
            }
        }
        #[unsafe(method(download:willPerformHTTPRedirection:newRequest:decisionHandler:))]
        fn redirect(
            &self,
            _download: &WKDownload,
            _response: &NSHTTPURLResponse,
            request: &NSURLRequest,
            decision: &block2::DynBlock<dyn Fn(WKDownloadRedirectPolicy)>,
        ) {
            let state = self.ivars();
            let url = {
                request
                    .URL()
                    .and_then(|url| url.absoluteString())
                    .map(|url| url.to_string())
            };
            let Some(url) = url.and_then(|url| url.parse::<tauri::Url>().ok()) else {
                state
                    .downloads
                    .fail("model redirect has an invalid destination".into());
                decision.call((WKDownloadRedirectPolicy::Cancel,));
                return;
            };
            state.downloads.redirect(url.as_str());
            *state.redirect.borrow_mut() = Some(decision.copy());
            let proxy = state.proxy.clone();
            let downloads = state.downloads.clone();
            let id = state.id.clone();
            let app = state.app.clone();
            // DNS and policy checks run away from the native UI thread. Keep
            // the Objective-C decision block on that thread until the result.
            tauri::async_runtime::spawn(async move {
                let result = tokio::select! {
                    result = proxy.validate_destination(&url) => result,
                    _ = async {
                        while downloads.is_pending() { tokio::time::sleep(std::time::Duration::from_millis(100)).await; }
                    } => Err("download was cancelled".into()),
                };
                let _ = app.run_on_main_thread(move || {
                    ACTIVE.with(|active| {
                        let active = active.borrow();
                        if let Some(delegate) = active.get(&id) {
                            let state = delegate.ivars();
                            let allow = result.is_ok() && state.downloads.is_pending();
                            if let Err(error) = result {
                                state
                                    .downloads
                                    .fail(format!("model redirect refused: {error}"));
                            }
                            if let Some(decision) = state.redirect.borrow_mut().take() {
                                decision.call((if allow {
                                    WKDownloadRedirectPolicy::Allow
                                } else {
                                    WKDownloadRedirectPolicy::Cancel
                                },));
                            }
                        }
                    })
                });
            });
        }
        #[unsafe(method(downloadDidFinish:))]
        fn finished(&self, _download: &WKDownload) {
            self.ivars().downloads.observe_native(
                false,
                false,
                &self.ivars().url,
                &self.ivars().url,
                None,
                Some(true),
            );
            self.ivars().downloads.finish(&self.ivars().url, true);
        }
        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn failed(&self, _download: &WKDownload, error: &NSError, _resume: Option<&NSData>) {
            self.ivars().downloads.observe_native(
                false,
                false,
                &self.ivars().url,
                &self.ivars().url,
                None,
                Some(false),
            );
            self.ivars().downloads.fail(format!(
                "WebKit model download failed: {}",
                error.localizedDescription()
            ));
        }
    }
);

pub(crate) fn start(
    window: &tauri::WebviewWindow,
    id: String,
    url: String,
    downloads: LoaderDownloads,
    proxy: Arc<xaga_core::network_proxy::ScopedProxy>,
) -> Result<(), String> {
    let app = window.app_handle().clone();
    window
        .with_webview(move |platform| {
            if !downloads.is_pending() {
                return;
            }
            let mtm =
                MainThreadMarker::new().expect("native loader download runs on the main thread");
            let state = DownloadState {
                id: id.clone(),
                url: url.clone(),
                app,
                downloads: downloads.clone(),
                proxy,
                download: RefCell::new(None),
                redirect: RefCell::new(None),
            };
            let allocated = ModelDownloadDelegate::alloc(mtm).set_ivars(state);
            let delegate: Retained<ModelDownloadDelegate> =
                unsafe { msg_send![super(allocated), init] };
            ACTIVE.with(|active| active.borrow_mut().insert(id.clone(), delegate));
            let request_url = NSURL::URLWithString(&NSString::from_str(&url))
                .expect("native request URL was validated");
            let request = NSURLRequest::requestWithURL(&request_url);
            let completion = RcBlock::new(move |download: NonNull<WKDownload>| {
                ACTIVE.with(|active| {
                    if let Some(delegate) = active.borrow().get(&id) {
                        let download = unsafe { download.as_ref() };
                        unsafe {
                            download.setDelegate(Some(ProtocolObject::from_ref(&**delegate)));
                        }
                        *delegate.ivars().download.borrow_mut() = Some(download.retain());
                        let progress = download.progress();
                        let downloads = delegate.ivars().downloads.clone();
                        tauri::async_runtime::spawn(async move {
                            while downloads.is_pending() {
                                let received = progress.completedUnitCount().max(0) as u64;
                                let total = u64::try_from(progress.totalUnitCount())
                                    .ok()
                                    .filter(|value| *value > 0);
                                downloads.progress(received, total);
                                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                            }
                        });
                    } else {
                        unsafe {
                            download.as_ref().cancel(None);
                        }
                    }
                });
            });
            // SAFETY: platform owns this live WKWebView on the main thread. Starting
            // a download does not navigate the blank view or create a renderer.
            unsafe {
                let view = &*platform.inner().cast::<WKWebView>();
                view.startDownloadUsingRequest_completionHandler(&request, &completion);
            }
        })
        .map_err(|error| error.to_string())
}

pub(crate) fn cancel(id: &str) {
    // Release the registry borrow before invoking native callbacks.
    let delegate = ACTIVE.with(|active| active.borrow_mut().remove(id));
    if let Some(delegate) = delegate {
        if let Some(decision) = delegate.ivars().redirect.borrow_mut().take() {
            decision.call((WKDownloadRedirectPolicy::Cancel,));
        }
        if let Some(download) = delegate.ivars().download.borrow_mut().take() {
            unsafe {
                download.setDelegate(None);
                download.cancel(None);
            }
        }
    }
}
