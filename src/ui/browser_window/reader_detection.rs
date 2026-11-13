//! Whether a page reads like an article (decision 43, item 2): the reader
//! button only shows where the reader view has something to offer, as in
//! Safari.
//!
//! After a page finishes loading, a small script in WebKit's client world
//! (out of the page's reach) scores the page the way Mozilla's
//! `isProbablyReaderable` does: visible paragraphs, `<pre>` blocks and
//! article bodies longer than 140 characters add the square root of their
//! extra length. Mozilla counts a page reaching 20 as readable; wong asks
//! for 30, since short notice pages such as example.com (five paragraphs
//! just over 140 characters) passed 20 and offered an empty reader view.
//! The answer is kept per tab until the next page commits.

use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_foundation::{NSError, NSNumber, NSString};
use objc2_web_kit::{WKContentWorld, WKWebView};

use super::{BrowserWindowController, page_key};

/// Shortest counted block (Mozilla's) and the score to reach (stricter).
const SCRIPT: &str = r#"(() => {
  const minimumLength = 140;
  const minimumScore = 30;
  const nodes = document.querySelectorAll("p, pre, article");
  let score = 0;
  for (const node of nodes) {
    const style = window.getComputedStyle(node);
    if (style.display === "none" || style.visibility === "hidden") continue;
    const hint = (node.className + " " + node.id).toLowerCase();
    if (/comment|footer|sidebar|menu|nav|share|related|promo|ad-/.test(hint)) continue;
    const length = node.textContent.trim().length;
    if (length < minimumLength) continue;
    score += Math.sqrt(length - minimumLength);
    if (score > minimumScore) return true;
  }
  return false;
})()"#;

impl BrowserWindowController {
    /// A page finished loading: asks whether it reads like an article.
    pub(super) fn check_readable(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        self.ivars().readable_pages.borrow_mut().remove(&key);
        let controller = self.retain();
        let handler = block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit passes the script's value or null.
            let readable = unsafe { result.as_ref() }
                .and_then(|value| value.downcast_ref::<NSNumber>())
                .is_some_and(|number| number.boolValue());
            if readable {
                controller.ivars().readable_pages.borrow_mut().insert(key);
                controller.schedule_refresh();
            }
        });
        unsafe {
            web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(SCRIPT),
                None,
                &WKContentWorld::defaultClientWorld(self.mtm()),
                Some(&handler),
            );
        }
    }

    /// A new page committed in the tab: its old answer no longer holds.
    pub(super) fn forget_readable(&self, web_view: &WKWebView) {
        self.ivars()
            .readable_pages
            .borrow_mut()
            .remove(&page_key(web_view));
    }

    /// Whether the reader button is offered for the shown tab: the page
    /// reads like an article, or the reader view is already open.
    pub(super) fn offers_reader(&self) -> bool {
        self.selected_shows_reader()
            || self.selected_web_view().is_some_and(|web_view| {
                self.ivars()
                    .readable_pages
                    .borrow()
                    .contains(&page_key(&web_view))
            })
    }
}
