//! Built-in pages under the `wong://` scheme: `wong://history`,
//! `wong://bookmarks` and the new tab page `wong://start`.
//!
//! The pages are HTML, CSS and JavaScript compiled into the binary
//! (`assets/`), served by a `WKURLSchemeHandler`. Their data and actions go
//! through `fetch` calls to `api/` routes on the same page (see `routes.rs`),
//! which only answer requests made by a `wong://` page.
//!
//! Web pages cannot navigate to `wong://` either; the window controller only
//! lets internal pages open when the user asked for them (menu, address
//! field, back/forward). See `BrowserWindowController::decide_policy`.

mod routes;

use crate::services::change_notices::{self, Change};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{
    MainThreadMarker, NSData, NSDictionary, NSHTTPURLResponse, NSString, NSURL,
};
use objc2_web_kit::{WKURLSchemeHandler, WKURLSchemeTask, WKWebView, WKWebViewConfiguration};

/// The URL scheme of internal pages.
pub const SCHEME: &str = "wong";
pub const HISTORY_URL: &str = "wong://history/";
pub const BOOKMARKS_URL: &str = "wong://bookmarks/";
/// The new tab page; private windows add `?private=1` (no history shown).
pub const START_URL: &str = "wong://start/";
pub const PRIVATE_START_URL: &str = "wong://start/?private=1";
/// A link on the new tab page that focuses the address field (decision
/// 43); never loaded, the window answers it.
pub const FOCUS_ADDRESS_URL: &str = "wong://action/focus-address";

/// A link on the empty new tab page that opens Import Bookmarks (decision
/// 45); never loaded, the window answers it.
pub const IMPORT_BOOKMARKS_URL: &str = "wong://action/import-bookmarks";

/// A link on the "can't show this file" page (decision 48): opens the
/// tab's local file in the app macOS uses for it. Never loaded.
pub const OPEN_IN_DEFAULT_APP_URL: &str = "wong://action/open-in-default-app";

/// Whether `url` asks to open the tab's file in its default app.
pub fn is_open_in_default_app(url: &NSURL) -> bool {
    url.absoluteString()
        .is_some_and(|address| address.to_string() == OPEN_IN_DEFAULT_APP_URL)
}

/// Whether `url` asks to import bookmarks.
pub fn is_import_bookmarks(url: &NSURL) -> bool {
    url.absoluteString()
        .is_some_and(|address| address.to_string() == IMPORT_BOOKMARKS_URL)
}

/// Whether `url` asks to focus the address field.
pub fn is_focus_address(url: &NSURL) -> bool {
    url.absoluteString()
        .is_some_and(|address| address.to_string() == FOCUS_ADDRESS_URL)
}

define_class!(
    /// Serves `wong://` requests. Answers synchronously, so stopping a task
    /// has nothing to cancel.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongInternalPageHandler"]
    pub struct InternalPageHandler;

    unsafe impl NSObjectProtocol for InternalPageHandler {}

    unsafe impl WKURLSchemeHandler for InternalPageHandler {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start_task(&self, _web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            answer(task);
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop_task(&self, _web_view: &WKWebView, _task: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }
);

thread_local! {
    static HANDLER: std::cell::OnceCell<Retained<InternalPageHandler>> = const { std::cell::OnceCell::new() };
}

/// Registers the `wong://` handler on a configuration. Every tab's
/// configuration gets the same handler object.
pub fn register(configuration: &WKWebViewConfiguration, mtm: MainThreadMarker) {
    let handler = HANDLER.with(|cell| {
        cell.get_or_init(|| unsafe { msg_send![InternalPageHandler::alloc(mtm), init] })
            .clone()
    });
    unsafe {
        configuration.setURLSchemeHandler_forURLScheme(
            Some(ProtocolObject::from_ref(&*handler)),
            &NSString::from_str(SCHEME),
        );
    }
}

/// Whether `url` is the new tab page, which counts as an empty tab: the
/// address field stays empty and nothing about it is kept.
pub fn is_start_page(url: &NSURL) -> bool {
    is_internal_url(url) && url.host().is_some_and(|host| host.to_string() == "start")
}

/// Whether `url` is an internal page.
pub fn is_internal_url(url: &NSURL) -> bool {
    url.scheme()
        .is_some_and(|scheme| scheme.to_string() == SCHEME)
}

fn answer(task: &ProtocolObject<dyn WKURLSchemeTask>) {
    let request = unsafe { task.request() };
    let Some(url) = request.URL() else { return };
    let method = request
        .HTTPMethod()
        .map(|method| method.to_string())
        .unwrap_or_else(|| "GET".into());
    let page = url.host().map(|host| host.to_string()).unwrap_or_default();
    let path = url.path().map(|path| path.to_string()).unwrap_or_default();
    let query = url
        .query()
        .map(|query| routes::parse_query(&query.to_string()))
        .unwrap_or_default();
    // The page that started the request: the page itself for a navigation,
    // the requesting page for fetch().
    let from_internal_page = request
        .mainDocumentURL()
        .is_some_and(|document| is_internal_url(&document));

    let response = routes::respond(&routes::Request {
        method: &method,
        page: &page,
        path: &path,
        query,
        from_internal_page,
    });

    let headers = NSDictionary::from_retained_objects(
        &[
            &*NSString::from_str("Content-Type"),
            &*NSString::from_str("Content-Security-Policy"),
            &*NSString::from_str("Cache-Control"),
        ],
        &[
            NSString::from_str(response.content_type),
            NSString::from_str(routes::CONTENT_SECURITY_POLICY),
            NSString::from_str("no-store"),
        ],
    );
    let Some(http_response) = NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
        NSHTTPURLResponse::alloc(),
        &url,
        response.status,
        Some(&NSString::from_str("HTTP/1.1")),
        Some(&headers),
    ) else {
        return;
    };
    if method == "POST" && response.status == 200 {
        change_notices::post(Change::Library);
    }
    unsafe {
        task.didReceiveResponse(&http_response);
        task.didReceiveData(&NSData::with_bytes(&response.body));
        task.didFinish();
    }
}
