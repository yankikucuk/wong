//! ⌘-click and middle-click on links that a page's own script follows
//! (Yankı, 2026-11-20).
//!
//! A plain `<a href>` clicked with ⌘ reaches the navigation policy with
//! the ⌘ flag and opens in a background tab. Many sites instead answer the
//! click in script, with `location.href = …` or `window.open(…)`; WebKit
//! then reports a navigation of type "other" without the modifier, so the
//! link used to open in the same tab or in a tab in front. The window
//! remembers the last ⌘-click or middle-click on a page for a moment, and
//! a script navigation from that page right after it opens in a
//! background tab, as Chrome and Firefox do for `window.open`.
//!
//! Pure Rust and tested; the browser window records the clicks and asks.

use std::time::{Duration, Instant};

/// How long after the click a script navigation still counts as its
/// answer. A page answers a click at once; a later navigation (a timed
/// redirect, say) is the page's own and stays in its tab.
pub const ANSWER_TIME: Duration = Duration::from_secs(1);

/// A ⌘-click or middle-click on the page identified by `page`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModifiedClick {
    /// The clicked page's identity (the web view's address in memory).
    pub page: usize,
    /// When the mouse button came up.
    pub at: Instant,
}

impl ModifiedClick {
    /// Whether a navigation that `page` starts at `now` follows this
    /// click: the same page, and within `ANSWER_TIME`.
    pub fn is_answered_by(self, page: usize, now: Instant) -> bool {
        self.page == page && now.saturating_duration_since(self.at) <= ANSWER_TIME
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_navigation_right_after_the_click_follows_it() {
        let at = Instant::now();
        let click = ModifiedClick { page: 7, at };
        assert!(click.is_answered_by(7, at));
        assert!(click.is_answered_by(7, at + Duration::from_millis(300)));
        assert!(click.is_answered_by(7, at + ANSWER_TIME));
    }

    #[test]
    fn a_late_navigation_is_the_page_s_own() {
        let at = Instant::now();
        let click = ModifiedClick { page: 7, at };
        assert!(!click.is_answered_by(7, at + ANSWER_TIME + Duration::from_millis(1)));
    }

    #[test]
    fn another_page_s_navigation_does_not_follow_the_click() {
        let at = Instant::now();
        let click = ModifiedClick { page: 7, at };
        assert!(!click.is_answered_by(8, at));
    }
}
