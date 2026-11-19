//! Tracks tabs that show a page wong generated instead of the site itself:
//! the reader view and error pages.
//!
//! Both are loaded with `loadHTMLString` and the site's address as base URL,
//! so WebKit sees an ordinary navigation to that address. To tell them
//! apart, wong marks the tab as *pending* when it loads the generated
//! page, together with the navigation WebKit started for it; when that
//! navigation commits the tab becomes *active*. Any other commit in the
//! tab means the user moved on, and the mark is dropped. Each mark keeps
//! the original address (to leave the reader, or to retry after an error).
//!
//! The mark used to become active at the tab's next commit, whatever had
//! committed. A navigation that started before the generated page
//! arrived (the user picked a bookmark, a held load was released) and
//! committed in its place was then taken for the error page: it was not
//! recorded as a visit, Reload loaded the failed address, and that
//! address was saved for the tab (ADR 0035, F18).
//!
//! The bookkeeping is generic over what is kept (`Original`) and over the
//! navigation handle (`Navigation`), so it is tested without WebKit.

use std::collections::HashMap;

/// One kind of generated page across the tabs of a window, by page key.
pub struct PageOverrides<Original, Navigation> {
    pending: HashMap<usize, Pending<Original, Navigation>>,
    active: HashMap<usize, Original>,
}

/// A generated page on its way into a tab.
struct Pending<Original, Navigation> {
    original: Original,
    /// The navigation that loads the generated page. `None` when WebKit
    /// gave none back; the tab's next commit then counts, as before.
    navigation: Option<Navigation>,
}

// By hand: a derived `Default` would require both parameters to have one.
impl<Original, Navigation> Default for PageOverrides<Original, Navigation> {
    fn default() -> Self {
        PageOverrides {
            pending: HashMap::new(),
            active: HashMap::new(),
        }
    }
}

impl<Original: Clone, Navigation> PageOverrides<Original, Navigation> {
    /// Call when the generated page is loaded into `tab`, with the
    /// navigation `loadHTMLString` returned.
    pub fn mark_pending(&mut self, tab: usize, original: Original, navigation: Option<Navigation>) {
        self.pending.insert(
            tab,
            Pending {
                original,
                navigation,
            },
        );
    }

    /// Call on every committed navigation of `tab`. `is_committed` says
    /// whether a pending page's navigation is the one that committed.
    pub fn navigation_committed(&mut self, tab: usize, is_committed: impl Fn(&Navigation) -> bool) {
        let generated_page = self
            .pending
            .remove(&tab)
            .filter(|pending| pending.navigation.as_ref().is_none_or(&is_committed));
        match generated_page {
            Some(pending) => {
                self.active.insert(tab, pending.original);
            }
            None => {
                self.active.remove(&tab);
            }
        }
    }

    /// Whether `tab` shows the generated page or is about to.
    pub fn is_marked(&self, tab: usize) -> bool {
        self.pending.contains_key(&tab) || self.active.contains_key(&tab)
    }

    /// Whether `tab` currently shows the generated page.
    pub fn is_active(&self, tab: usize) -> bool {
        self.active.contains_key(&tab)
    }

    /// Ends the generated page for `tab` and returns its original
    /// address, if it was showing one.
    pub fn take_active(&mut self, tab: usize) -> Option<Original> {
        self.active.remove(&tab)
    }

    /// The original address behind the generated page, without ending it.
    pub fn original(&self, tab: usize) -> Option<Original> {
        self.active.get(&tab).cloned()
    }

    /// Forgets a closed tab.
    pub fn forget(&mut self, tab: usize) {
        self.pending.remove(&tab);
        self.active.remove(&tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAB: usize = 1;
    const FAILED: &str = "https://down.example/";

    /// Marks with navigations named by numbers.
    fn overrides() -> PageOverrides<&'static str, u32> {
        PageOverrides::default()
    }

    #[test]
    fn the_generated_page_becomes_active_when_its_own_navigation_commits() {
        let mut errors = overrides();
        assert!(!errors.is_marked(TAB));
        errors.mark_pending(TAB, FAILED, Some(7));
        assert!(!errors.is_active(TAB));
        assert!(errors.is_marked(TAB));
        errors.navigation_committed(TAB, |navigation| *navigation == 7);
        assert!(errors.is_active(TAB));
        assert!(errors.is_marked(TAB));
        assert_eq!(errors.original(TAB), Some(FAILED));
        // The next page ends it.
        errors.navigation_committed(TAB, |navigation| *navigation == 8);
        assert!(!errors.is_active(TAB));
    }

    #[test]
    fn another_page_committing_first_is_not_taken_for_the_generated_one() {
        let mut errors = overrides();
        errors.mark_pending(TAB, FAILED, Some(7));
        // The user opened a bookmark before the error page arrived.
        errors.navigation_committed(TAB, |navigation| *navigation == 9);
        assert!(!errors.is_active(TAB));
        assert_eq!(errors.original(TAB), None);
        // The mark is gone: a later commit does not revive it.
        errors.navigation_committed(TAB, |navigation| *navigation == 7);
        assert!(!errors.is_active(TAB));
    }

    #[test]
    fn without_a_navigation_handle_the_next_commit_counts() {
        let mut reader = overrides();
        reader.mark_pending(TAB, FAILED, None);
        reader.navigation_committed(TAB, |_| false);
        assert!(reader.is_active(TAB));
        assert_eq!(reader.take_active(TAB), Some(FAILED));
        assert!(!reader.is_active(TAB));
    }

    #[test]
    fn tabs_are_kept_apart_and_closed_tabs_forgotten() {
        let mut errors = overrides();
        errors.mark_pending(TAB, FAILED, Some(7));
        errors.navigation_committed(2, |_| true);
        assert!(!errors.is_active(2));
        errors.navigation_committed(TAB, |navigation| *navigation == 7);
        errors.forget(TAB);
        assert!(!errors.is_active(TAB));
    }
}
