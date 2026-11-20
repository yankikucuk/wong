//! Essentials and pinned tab homes (project decision 42), like Zen's.
//!
//! - **Essentials** are pinned tabs every workspace of the window shares.
//!   Switching workspace takes them out of the tab list being left and puts
//!   them first among the pinned tabs of the one shown, so they are always
//!   in the sidebar's grid. A tab keeps its own data store, so an Essential
//!   from a container workspace keeps that container's cookies.
//! - **Pinned tab home:** pinning a tab remembers its address; when the tab
//!   has gone elsewhere, its menu offers Back to Pinned Page.
//!
//! Both are kept by page key and saved with the session (`essential` and
//! `home` on saved tabs).

use std::collections::HashMap;

use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2_foundation::{NSString, NSURL};
use objc2_web_kit::WKWebView;

use super::{BrowserWindowController, page_key};
use crate::model::tab_list::AfterClose;

/// Essentials (in order) and pinned tabs' home addresses, by page key.
#[derive(Default)]
pub struct PinnedBook {
    pub essentials: Vec<usize>,
    pub homes: HashMap<usize, String>,
}

impl BrowserWindowController {
    /// Whether `web_view`'s tab is an Essential.
    pub(super) fn is_essential(&self, web_view: &WKWebView) -> bool {
        self.ivars()
            .pinned_book
            .borrow()
            .essentials
            .contains(&page_key(web_view))
    }

    /// Tab menu > Add to Essentials / Remove from Essentials. Adding pins
    /// the tab and moves it to the front of the grid; removing keeps it
    /// pinned in this workspace.
    pub(super) fn toggle_essential(&self, index: usize) {
        let Some(web_view) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let key = page_key(&web_view);
        if self.is_essential(&web_view) {
            self.ivars()
                .pinned_book
                .borrow_mut()
                .essentials
                .retain(|essential| *essential != key);
        } else {
            let pinned_at = {
                let mut tabs = self.ivars().tabs.borrow_mut();
                if tabs.is_pinned(index) {
                    Some(index)
                } else {
                    tabs.set_pinned(index, true)
                }
            };
            self.remember_home(&web_view);
            if let Some(position) = pinned_at {
                self.ivars().tabs.borrow_mut().move_tab(position, 0);
            }
            self.ivars()
                .pinned_book
                .borrow_mut()
                .essentials
                .insert(0, key);
        }
        self.schedule_refresh();
    }

    /// Before a workspace switch: takes the Essentials out of the shown
    /// tab list, in their order.
    pub(super) fn take_essentials(&self) -> Vec<Retained<WKWebView>> {
        let keys = self.ivars().pinned_book.borrow().essentials.clone();
        let mut taken: Vec<(usize, Retained<WKWebView>)> = Vec::new();
        loop {
            let position = self
                .ivars()
                .tabs
                .borrow()
                .position(|tab| keys.contains(&page_key(tab)));
            let Some(position) = position else { break };
            let closed = self.ivars().tabs.borrow_mut().close(position);
            if let Some(AfterClose::Closed(web_view) | AfterClose::ClosedLast(web_view)) = closed {
                // Leaves the screen until the next workspace shows it.
                web_view.removeFromSuperview();
                let order = keys
                    .iter()
                    .position(|key| *key == page_key(&web_view))
                    .unwrap_or(usize::MAX);
                taken.push((order, web_view));
            }
        }
        taken.sort_by_key(|(order, _)| *order);
        taken.into_iter().map(|(_, web_view)| web_view).collect()
    }

    /// After a workspace switch: the Essentials go first in its tab list.
    pub(super) fn bring_essentials(&self, essentials: Vec<Retained<WKWebView>>) {
        if !essentials.is_empty() {
            self.ivars()
                .tabs
                .borrow_mut()
                .insert_pinned_front(essentials);
        }
    }

    /// Pinning or unpinning `index`: a pinned tab remembers its address;
    /// an unpinned one forgets it and stops being an Essential.
    pub(super) fn pin_changed(&self, index: usize) {
        let Some(web_view) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let pinned = self.ivars().tabs.borrow().is_pinned(index);
        if pinned {
            self.remember_home(&web_view);
        } else {
            let key = page_key(&web_view);
            let mut book = self.ivars().pinned_book.borrow_mut();
            book.homes.remove(&key);
            book.essentials.retain(|essential| *essential != key);
        }
    }

    /// Keeps the address `web_view` shows as its pinned home, unless it
    /// has one already: re-pinning a tab that left its home keeps the
    /// first one.
    fn remember_home(&self, web_view: &WKWebView) {
        if let Some(address) = self.page_url(web_view).and_then(|url| url.absoluteString()) {
            self.ivars()
                .pinned_book
                .borrow_mut()
                .homes
                .entry(page_key(web_view))
                .or_insert_with(|| address.to_string());
        }
    }

    /// The pinned tab's home address.
    pub(super) fn pinned_home(&self, web_view: &WKWebView) -> Option<String> {
        self.ivars()
            .pinned_book
            .borrow()
            .homes
            .get(&page_key(web_view))
            .cloned()
    }

    /// Whether the pinned tab shows something other than its home.
    pub(super) fn has_left_home(&self, web_view: &WKWebView) -> bool {
        let current = self
            .page_url(web_view)
            .and_then(|url| url.absoluteString())
            .map(|address| address.to_string());
        self.pinned_home(web_view)
            .is_some_and(|home| current.as_deref() != Some(home.as_str()))
    }

    /// Tab menu > Back to Pinned Page.
    pub(super) fn go_home(&self, index: usize) {
        let Some(web_view) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let Some(home) = self.pinned_home(&web_view) else {
            return;
        };
        if let Some(url) = NSURL::URLWithString(&NSString::from_str(&home)) {
            self.load_on_wongs_behalf(&web_view, &url);
        }
    }

    /// Restoring a saved tab: Essential mark and home.
    pub(super) fn restore_pinned_state(&self, web_view: &WKWebView, essential: bool, home: &str) {
        let key = page_key(web_view);
        let mut book = self.ivars().pinned_book.borrow_mut();
        if essential && !book.essentials.contains(&key) {
            book.essentials.push(key);
        }
        if !home.is_empty() {
            book.homes.insert(key, home.to_string());
        }
    }

    /// A sleeping tab got a new web view.
    pub(super) fn move_pinned_state(&self, old: &WKWebView, new: &WKWebView) {
        let (old, new) = (page_key(old), page_key(new));
        let mut book = self.ivars().pinned_book.borrow_mut();
        for key in &mut book.essentials {
            if *key == old {
                *key = new;
            }
        }
        if let Some(home) = book.homes.remove(&old) {
            book.homes.insert(new, home);
        }
    }

    /// The tab closed or left for another workspace: it is no longer an
    /// Essential and has no home.
    pub(super) fn forget_pinned_state(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        let mut book = self.ivars().pinned_book.borrow_mut();
        book.essentials.retain(|essential| *essential != key);
        book.homes.remove(&key);
    }
}
