//! Putting idle tabs to sleep and waking them (project decision 39); the
//! rule is in `tab_sleep`.
//!
//! Sleeping swaps the tab's web view for a fresh, empty one in the same
//! place of the tab list and releases the old one, which frees its memory
//! and WebKit process. What the tab needs to come back is kept here: its
//! history (`interactionState`), address and title. Everything else the
//! window keys by web view (name, mute, split view, recent use) moves to
//! the new web view. Showing the tab restores the history, which loads the
//! page again.

use std::collections::HashMap;
use std::ptr;
use std::time::Instant;

use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSString, NSURL};
use objc2_web_kit::WKWebView;

use super::{BrowserWindowController, OPEN_WINDOWS, page_key};
use crate::model::address_input;
use crate::model::tab_sleep::{TabState, should_sleep};
use crate::services::settings;

/// What a sleeping tab needs to come back.
pub struct SleepInfo {
    history: Option<Retained<AnyObject>>,
    url: Option<Retained<NSURL>>,
    title: String,
}

/// Sleeping tabs by page key, and when each tab was last left (or opened).
#[derive(Default)]
pub struct SleepBook {
    pub sleeping: HashMap<usize, SleepInfo>,
    pub last_left: HashMap<usize, Instant>,
}

impl BrowserWindowController {
    /// Runs the rule over every window's tabs (a timer calls this).
    pub fn sleep_idle_tabs() {
        let setting = settings::sleep_tabs_after();
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            let count = controller.ivars().tabs.borrow().len();
            for index in 0..count {
                if should_sleep(setting, controller.sleep_state(index)) {
                    controller.sleep_tab(index);
                }
            }
        }
    }

    /// Tab menu > Put Tab to Sleep: now, whatever the idle time, unless
    /// the tab must stay awake.
    pub(super) fn sleep_tab_now(&self, index: usize) {
        let state = self.sleep_state(index);
        if !(state.is_shown || state.is_playing_sound || state.is_loading || state.is_asleep) {
            self.sleep_tab(index);
        }
    }

    pub(super) fn is_asleep(&self, web_view: &WKWebView) -> bool {
        self.ivars()
            .sleep
            .borrow()
            .sleeping
            .contains_key(&page_key(web_view))
    }

    /// A sleeping tab's title, for the tab list.
    pub(super) fn sleeping_title(&self, web_view: &WKWebView) -> Option<String> {
        self.ivars()
            .sleep
            .borrow()
            .sleeping
            .get(&page_key(web_view))
            .map(|info| info.title.clone())
    }

    /// The tab's address: its page's, or the one it slept on.
    pub(super) fn page_url(&self, web_view: &WKWebView) -> Option<Retained<NSURL>> {
        unsafe { web_view.URL() }.or_else(|| {
            self.ivars()
                .sleep
                .borrow()
                .sleeping
                .get(&page_key(web_view))
                .and_then(|info| info.url.clone())
        })
    }

    /// Notes that `web_view` stopped being the front tab (or just opened).
    pub(super) fn stamp_left(&self, key: usize) {
        self.ivars()
            .sleep
            .borrow_mut()
            .last_left
            .insert(key, Instant::now());
    }

    /// Adds a tab at the end, without selecting it, that sleeps until it is
    /// first shown and then loads `url` (session restore). Until then it
    /// shows the site's name.
    pub(super) fn add_sleeping_tab(&self, url: &str) {
        let Some(address) = NSURL::URLWithString(&NSString::from_str(url)) else {
            return;
        };
        let tab = self.make_tab(None);
        self.ivars().tabs.borrow_mut().push(tab.clone());
        self.report_tab_opened(&tab);
        self.ivars().sleep.borrow_mut().sleeping.insert(
            page_key(&tab),
            SleepInfo {
                history: None,
                url: Some(address),
                title: address_input::display_form(url),
            },
        );
    }

    /// Wakes `web_view` if it sleeps: its history comes back and the page
    /// loads.
    pub(super) fn wake_if_asleep(&self, web_view: &WKWebView) {
        let info = self
            .ivars()
            .sleep
            .borrow_mut()
            .sleeping
            .remove(&page_key(web_view));
        let Some(info) = info else { return };
        match (info.history, info.url) {
            // A local file needs its read access granted again, which a
            // restored history does not do; it loads afresh instead.
            (_, Some(url)) if url.isFileURL() => self.load_on_wongs_behalf(web_view, &url),
            (Some(history), _) => unsafe { web_view.setInteractionState(Some(&history)) },
            (None, Some(url)) => self.load_on_wongs_behalf(web_view, &url),
            (None, None) => {}
        }
    }

    pub(super) fn forget_sleep(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        let mut book = self.ivars().sleep.borrow_mut();
        book.sleeping.remove(&key);
        book.last_left.remove(&key);
    }

    fn sleep_state(&self, index: usize) -> TabState {
        let tabs = self.ivars().tabs.borrow();
        let Some(web_view) = tabs.get(index).cloned() else {
            return TabState {
                is_shown: true,
                ..TabState::default()
            };
        };
        let key = page_key(&web_view);
        let shown = self
            .shown_web_views()
            .iter()
            .any(|shown| ptr::eq(&**shown, &*web_view));
        TabState {
            away_for: self
                .ivars()
                .sleep
                .borrow()
                .last_left
                .get(&key)
                .map(|left| left.elapsed()),
            is_shown: shown,
            is_pinned: tabs.is_pinned(index),
            is_loading: unsafe { web_view.isLoading() },
            is_playing_sound: self.ivars().tab_audio.borrow().indicator(key)
                == super::tab_audio::AudioIndicator::Playing,
            is_asleep: self.is_asleep(&web_view),
        }
    }

    fn sleep_tab(&self, index: usize) {
        let Some(old) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let info = SleepInfo {
            history: unsafe { old.interactionState() },
            url: self.page_url(&old),
            title: self.display_title(&old),
        };
        // Same data store (a container's stays a container's).
        let store = unsafe { old.configuration().websiteDataStore() };
        let new = self.make_tab_in_store(&store);
        self.move_tab_identity(&old, &new);
        self.ivars().tabs.borrow_mut().replace(index, new.clone());
        self.release_web_view(&old);
        self.report_tab_opened(&new);
        self.ivars()
            .sleep
            .borrow_mut()
            .sleeping
            .insert(page_key(&new), info);
        self.schedule_refresh();
    }

    /// Moves what the window keeps about `old` to `new`: the user's name,
    /// mute, split view membership and place in the recent-use order.
    fn move_tab_identity(&self, old: &WKWebView, new: &Retained<WKWebView>) {
        let ivars = self.ivars();
        let custom = self.custom_title(old);
        if !custom.is_empty() {
            self.set_custom_title(new, &custom);
        }
        self.move_folder_membership(old, new);
        self.move_pinned_state(old, new);
        if ivars.tab_audio.borrow().is_muted(page_key(old)) {
            ivars.tab_audio.borrow_mut().set_muted(page_key(new), true);
        }
        for member in ivars.split_group.borrow_mut().iter_mut() {
            if ptr::eq(&**member, old) {
                *member = new.clone();
            }
        }
        for key in ivars.recent_tabs.borrow_mut().iter_mut() {
            if *key == page_key(old) {
                *key = page_key(new);
            }
        }
        let left = ivars.sleep.borrow().last_left.get(&page_key(old)).copied();
        if let Some(left) = left {
            ivars
                .sleep
                .borrow_mut()
                .last_left
                .insert(page_key(new), left);
        }
    }
}
