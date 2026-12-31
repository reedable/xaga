//! WebKit capture transport. Publisher scripts share the DOM with capture code,
//! but have a separate JavaScript world and cannot access this message handler.

use block2::{DynBlock, RcBlock};
use dispatch2::MainThreadBound;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_foundation::{NSData, NSError, NSObject, NSObjectProtocol, NSString, NSUUID, ns_string};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController,
    WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};
use std::{ptr::null_mut, sync::LazyLock};
use tauri::{
    Manager, WebviewWindow,
    http::{HeaderMap, HeaderValue},
    ipc::{CallbackFn, InvokeBody, InvokeMessage, InvokeResponse, InvokeResponseBody},
    webview::InvokeRequest,
};

// This credential stays inside Rust. It is carried only on the synthetic
// Tauri request created by the isolated WebKit handler.
const AUTH_HEADER: &str = "x-xaga-capture-authorization";
static AUTH_VALUE: LazyLock<HeaderValue> = LazyLock::new(|| {
    HeaderValue::from_str(&NSUUID::UUID().UUIDString().to_string())
        .expect("a UUID is a valid header value")
});

pub(crate) fn authorizes(message: &InvokeMessage<tauri::Wry>) -> bool {
    !message.webview_ref().label().starts_with("loader-")
        || message.headers().get(AUTH_HEADER) == Some(&*AUTH_VALUE)
}

struct LoaderView {
    app: tauri::AppHandle,
    label: String,
}

#[derive(serde::Deserialize)]
struct CaptureRequest {
    command: String,
    args: serde_json::Map<String, serde_json::Value>,
}

type Reply = DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = LoaderView]
    struct CaptureHandler;

    unsafe impl NSObjectProtocol for CaptureHandler {}

    unsafe impl WKScriptMessageHandlerWithReply for CaptureHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn receive(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
            reply: &Reply,
        ) {
            if let Err(error) = self.dispatch(message, reply) {
                reject_reply(reply, error);
            }
        }
    }
);

impl CaptureHandler {
    fn dispatch(&self, message: &WKScriptMessage, reply: &Reply) -> Result<(), &'static str> {
        use objc2::DeclaredClass;

        let LoaderView { app, label } = self.ivars();
        // SAFETY: WebKit calls the handler on the main thread.
        let (body, url) = unsafe {
            let frame = message.frameInfo();
            if !frame.isMainFrame() {
                return Err("Capture requires the main frame");
            }
            let url = frame.request().URL().and_then(|url| url.absoluteString());
            (message.body(), url)
        };
        let url: tauri::Url = url
            .and_then(|url| url.to_string().parse().ok())
            .filter(|url: &tauri::Url| matches!(url.scheme(), "http" | "https"))
            .ok_or("Capture requires an HTTP or HTTPS document")?;
        let body = body
            .downcast::<NSString>()
            .map_err(|_| "Invalid capture message")?;
        let CaptureRequest { command, args } =
            serde_json::from_str(&body.to_string()).map_err(|_| "Invalid capture message")?;
        if !crate::command_policy::is_invoke_allowed(label, &command) {
            return Err("Invalid capture command");
        }
        let window = app
            .get_webview_window(label)
            .ok_or("Capture window closed")?;
        let mut headers = HeaderMap::new();
        headers.insert(AUTH_HEADER, AUTH_VALUE.clone());
        let request = InvokeRequest {
            cmd: command,
            callback: CallbackFn(0),
            error: CallbackFn(0),
            url,
            body: InvokeBody::Json(serde_json::Value::Object(args)),
            headers,
            invoke_key: app.invoke_key().into(),
        };

        // SAFETY: WebKit supplies a valid block for this call. Copy it before
        // an asynchronous command can outlive the handler invocation.
        let reply = unsafe { RcBlock::copy(std::ptr::from_ref(reply).cast_mut()) }
            .ok_or("Capture reply unavailable")?;
        let reply = MainThreadBound::new(reply, self.mtm());
        window.as_ref().clone().on_message(
            request,
            Box::new(move |_, _, response, _, _| {
                dispatch2::DispatchQueue::main().exec_async(move || {
                    let mtm = MainThreadMarker::new().expect("on the main dispatch queue");
                    let reply = reply.into_inner(mtm);
                    match response {
                        InvokeResponse::Ok(InvokeResponseBody::Json(json)) => {
                            let value = NSString::from_str(&json);
                            reply.call((std::ptr::from_ref(&*value).cast_mut().cast(), null_mut()));
                        }
                        InvokeResponse::Ok(InvokeResponseBody::Raw(_)) => {
                            reject_reply(&reply, "Unexpected binary capture reply");
                        }
                        InvokeResponse::Err(error) => {
                            reject_reply(&reply, &error.0.to_string());
                        }
                    }
                });
            }),
        );
        Ok(())
    }
}

fn reject_reply(reply: &Reply, error: &str) {
    let error = NSString::from_str(error);
    reply.call((null_mut(), std::ptr::from_ref(&*error).cast_mut()));
}

pub(crate) fn install(
    configuration: &Retained<WKWebViewConfiguration>,
    app: tauri::AppHandle,
    label: String,
    script: &str,
) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("Capture configuration requires the main thread")?;
    let handler = mtm
        .alloc::<CaptureHandler>()
        .set_ivars(LoaderView { app, label });
    // Keep the capture script's invoke contract across both transports.
    let transport = r#"
window.__XAGA_ISOLATED_CAPTURE__ = true;
window.__TAURI_INTERNALS__ = {
  invoke: async (command, args = {}) => {
    const reply = await window.webkit.messageHandlers.xagaCapture.postMessage(
      JSON.stringify({ command, args })
    );
    return JSON.parse(reply);
  }
};
"#;
    let source = NSString::from_str(&format!("{transport}{script}"));
    // SAFETY: configuration and WebKit objects are accessed on the main thread.
    unsafe {
        let handler: Retained<CaptureHandler> = msg_send![super(handler), init];
        let world = WKContentWorld::defaultClientWorld(mtm);
        let controller = configuration.userContentController();
        controller.addScriptMessageHandlerWithReply_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &world,
            ns_string!("xagaCapture"),
        );
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            mtm.alloc(),
            &source,
            WKUserScriptInjectionTime::AtDocumentStart,
            true,
            &world,
        );
        controller.addUserScript(&script);
    }
    Ok(())
}

pub(crate) fn evaluate(window: &WebviewWindow, script: &str) -> tauri::Result<()> {
    let script = script.to_owned();
    window.with_webview(move |platform| {
        let mtm = MainThreadMarker::new().expect("with_webview executes on the main thread");
        // SAFETY: Tauri provides the live WKWebView for this main-thread callback.
        let webview = unsafe { &*platform.inner().cast::<WKWebView>() };
        unsafe {
            webview.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(&script),
                None,
                &WKContentWorld::defaultClientWorld(mtm),
                None,
            );
        }
    })
}

/// Passes `report` a web archive of the page: its HTML and the resources that WebKit
/// already holds. Creating it sends no request.
pub(crate) fn read_web_archive<R: tauri::Runtime>(
    window: &WebviewWindow<R>,
    max_bytes: usize,
    report: impl FnOnce(Result<Vec<u8>, &'static str>) + Send + 'static,
) -> tauri::Result<()> {
    window.with_webview(move |platform| {
        // SAFETY: Tauri provides the live WKWebView for this main-thread callback.
        let webview = unsafe { &*platform.inner().cast::<WKWebView>() };
        let report = std::cell::Cell::new(Some(report));
        let completion = RcBlock::new(move |data: *mut NSData, _: *mut NSError| {
            let Some(report) = report.take() else { return };
            // SAFETY: WebKit passes a valid object or null for the length of this call.
            report(match unsafe { data.as_ref() } {
                None => Err("WebKit created no archive"),
                Some(data) if data.length() > max_bytes => Err("the archive is too large"),
                Some(data) => Ok(data.to_vec()),
            });
        });
        unsafe { webview.createWebArchiveDataWithCompletionHandler(&completion) };
    })
}

/// Reports whether the loader's page has an earlier or later history entry.
pub(crate) fn history_availability(
    window: &WebviewWindow,
    report: impl FnOnce(bool, bool) + Send + 'static,
) -> tauri::Result<()> {
    window.with_webview(move |platform| {
        // SAFETY: Tauri provides the live WKWebView for this main-thread callback.
        let webview = unsafe { &*platform.inner().cast::<WKWebView>() };
        let (back, forward) = unsafe { (webview.canGoBack(), webview.canGoForward()) };
        report(back, forward);
    })
}

/// Moves the loader's WebKit back-forward list one step. WebKit ignores a step
/// past either end.
pub(crate) fn navigate_history(window: &WebviewWindow, forward: bool) -> tauri::Result<()> {
    window.with_webview(move |platform| {
        // SAFETY: Tauri provides the live WKWebView for this main-thread callback.
        let webview = unsafe { &*platform.inner().cast::<WKWebView>() };
        unsafe {
            if forward {
                webview.goForward();
            } else {
                webview.goBack();
            }
        }
    })
}
