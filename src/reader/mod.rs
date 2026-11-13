//! Reader view: the article of a page as clean, readable text.
//!
//! Extraction uses Mozilla's Readability (Apache-2.0, `vendor/`), the
//! library behind Firefox's reader view. It runs inside WebKit's client
//! content world, a JavaScript environment the page's own scripts cannot
//! see or tamper with. The result is rendered by `page::render` and loaded
//! into the same tab with the article's address as base URL, so relative
//! images still resolve; the reader page itself runs no scripts.
//!
//! The window controller tracks which tabs show the reader and leaves it by
//! reloading the original page.

mod page;

use block2::RcBlock;
use objc2::Message;
use objc2::runtime::AnyObject;
use objc2_foundation::{MainThreadMarker, NSError, NSString, NSURL};
use objc2_web_kit::{WKContentWorld, WKWebView};

const READABILITY_JS: &str = include_str!("vendor/Readability.js");

/// Function body passed to `callAsyncJavaScript`: defines Readability, runs
/// it on a copy of the document (Readability changes the DOM it reads) and
/// returns the article as JSON, or null when the page has no article.
fn extraction_script() -> String {
    format!(
        "{READABILITY_JS}\n\
         const article = new Readability(document.cloneNode(true)).parse();\n\
         if (!article) {{ return null; }}\n\
         return JSON.stringify({{ title: article.title, byline: article.byline, siteName: article.siteName,\n\
                                  content: article.content, lang: article.lang, dir: article.dir }});"
    )
}

/// Extracts the article of the page in `web_view` and, when there is one,
/// shows it as the reader page. `on_shown` runs right before the reader
/// page loads (so the caller can mark the tab); `on_failure` when the page
/// has no article.
pub fn show(
    web_view: &WKWebView,
    mtm: MainThreadMarker,
    on_shown: impl Fn() + 'static,
    on_failure: impl Fn() + 'static,
) {
    let Some(base_url) = (unsafe { web_view.URL() }) else {
        return;
    };
    let target = web_view.retain();
    let completion = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
        // SAFETY: WebKit passes a valid object or null.
        let json = unsafe { result.as_ref() }
            .and_then(|object| object.downcast_ref::<NSString>())
            .map(|json| json.to_string());
        let article = json.and_then(|json| serde_json::from_str::<page::Article>(&json).ok());
        match article {
            Some(article)
                if article
                    .content
                    .as_deref()
                    .is_some_and(|content| !content.trim().is_empty()) =>
            {
                on_shown();
                let html = page::render(&article);
                unsafe {
                    target.loadHTMLString_baseURL(&NSString::from_str(&html), Some(&base_url))
                };
            }
            _ => on_failure(),
        }
    });
    let world = unsafe { WKContentWorld::defaultClientWorld(mtm) };
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(&extraction_script()),
            None,
            None,
            &world,
            Some(&completion),
        );
    }
}

/// Leaves the reader by loading the original page again.
pub fn hide(web_view: &WKWebView, original: &NSURL) {
    let request = objc2_foundation::NSURLRequest::requestWithURL(original);
    unsafe { web_view.loadRequest(&request) };
}
