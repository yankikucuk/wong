//! Tracks tabs that show a page wong generated instead of the site itself:
//! the reader view and error pages.
//!
//! Both are loaded with `loadHTMLString` and the site's address as base URL,
//! so WebKit sees an ordinary navigation to that address. To tell them
//! apart, wong marks the tab as *pending* right before loading the
//! generated page; when that navigation commits the tab becomes *active*.
//! Any other commit in the tab means the user moved on, and the mark is
//! dropped. Each mark keeps the original address (to leave the reader, or
//! to retry after an error).

use std::collections::HashMap;

use objc2::rc::Retained;
use objc2_foundation::NSURL;
use objc2_web_kit::WKWebView;

/// One kind of generated page across the tabs of a window.
#[derive(Default)]
pub struct PageOverrides {
    pending: HashMap<usize, Retained<NSURL>>,
    active: HashMap<usize, Retained<NSURL>>,
}

impl PageOverrides {
    /// Call right before loading the generated page into `web_view`.
    pub fn mark_pending(&mut self, web_view: &WKWebView, original: Retained<NSURL>) {
        self.pending.insert(key(web_view), original);
    }

    /// Call on every committed navigation of `web_view`.
    pub fn navigation_committed(&mut self, web_view: &WKWebView) {
        let key = key(web_view);
        match self.pending.remove(&key) {
            Some(original) => {
                self.active.insert(key, original);
            }
            None => {
                self.active.remove(&key);
            }
        }
    }

    /// Whether `web_view` currently shows the generated page.
    pub fn is_active(&self, web_view: &WKWebView) -> bool {
        self.active.contains_key(&key(web_view))
    }

    /// Ends the generated page for `web_view` and returns its original
    /// address, if it was showing one.
    pub fn take_active(&mut self, web_view: &WKWebView) -> Option<Retained<NSURL>> {
        self.active.remove(&key(web_view))
    }

    /// The original address behind the generated page, without ending it.
    pub fn original(&self, web_view: &WKWebView) -> Option<Retained<NSURL>> {
        self.active.get(&key(web_view)).cloned()
    }

    /// Forgets a closed tab.
    pub fn forget(&mut self, web_view: &WKWebView) {
        let key = key(web_view);
        self.pending.remove(&key);
        self.active.remove(&key);
    }
}

/// Identifies a tab's web view; valid while the tab is open.
fn key(web_view: &WKWebView) -> usize {
    web_view as *const WKWebView as usize
}
