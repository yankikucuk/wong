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

use super::workspace_tabs::WaitingTabs;
use super::{BrowserWindowController, OPEN_WINDOWS, page_key};
use crate::model::address_input;
use crate::model::tab_sleep::{TabState, should_sleep};
use crate::services::settings;

/// What a sleeping tab needs to come back.
pub struct SleepInfo {
    /// WebKit's opaque back-forward state (`interactionState`); `None`
    /// for a tab restored from the session, which only has an address.
    history: Option<Retained<AnyObject>>,
    /// The address the tab slept on, shown and loaded when it wakes.
    url: Option<Retained<NSURL>>,
    /// The name the tab list shows while the tab sleeps.
    title: String,
}

/// Sleeping tabs by page key, and when each tab was last left (or opened).
#[derive(Default)]
pub struct SleepBook {
    sleeping: HashMap<usize, SleepInfo>,
    last_left: HashMap<usize, Instant>,
}

impl BrowserWindowController {
    /// Runs the rule over every window's tabs (a timer calls this): the
    /// shown workspace's and those of the workspaces that wait. The
    /// waiting ones used to be skipped, so exactly the tabs left alone
    /// longest kept their pages and processes (ADR 0035, F07).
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
            controller.sleep_idle_waiting_tabs(setting);
        }
    }

    /// The rule for the open tabs of workspaces that are not shown.
    fn sleep_idle_waiting_tabs(&self, setting: crate::model::tab_sleep::SleepAfter) {
        // Collected first: putting a tab to sleep creates and releases
        // web views, which must not happen while the list is borrowed.
        let idle: Vec<(String, usize, Retained<WKWebView>)> = self
            .ivars()
            .waiting_workspaces
            .borrow()
            .iter()
            .filter_map(|workspace| match &workspace.tabs {
                WaitingTabs::Open(tabs) => Some((workspace, tabs)),
                WaitingTabs::Saved { .. } => None,
            })
            .flat_map(|(workspace, tabs)| {
                tabs.iter()
                    .enumerate()
                    .filter(|(index, web_view)| {
                        let state = self.tab_state(web_view, tabs.is_pinned(*index), false);
                        should_sleep(setting, state)
                    })
                    .map(|(index, web_view)| (workspace.id.clone(), index, web_view.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        for (workspace_id, index, old) in idle {
            let new = self.asleep_replacement(&old);
            let mut waiting = self.ivars().waiting_workspaces.borrow_mut();
            let Some(workspace) = waiting
                .iter_mut()
                .find(|workspace| workspace.id == workspace_id)
            else {
                continue;
            };
            if let WaitingTabs::Open(tabs) = &mut workspace.tabs {
                tabs.replace(index, new.clone());
            }
            for member in workspace.split.iter_mut() {
                if ptr::eq(&**member, &*old) {
                    *member = new.clone();
                }
            }
        }
    }

    /// Tab menu > Put Tab to Sleep: now, whatever the idle time, unless
    /// the tab must stay awake.
    pub(super) fn sleep_tab_now(&self, index: usize) {
        let state = self.sleep_state(index);
        let must_stay_awake = state.is_shown
            || state.is_playing_sound
            || state.is_capturing
            || state.is_loading
            || state.is_asleep;
        if !must_stay_awake {
            self.sleep_tab(index);
        }
    }

    /// Whether `web_view`'s tab is asleep (an empty web view waiting to
    /// be shown).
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
            (Some(history), url) => {
                // The restored history loads the page the tab slept on.
                // A wong:// page there must be let in as when wong first
                // loaded it; the trust it had belonged to the released
                // web view.
                if let Some(url) = url {
                    self.trust_internal_load(web_view, &url);
                }
                unsafe { web_view.setInteractionState(Some(&history)) }
            }
            (None, Some(url)) => self.load_on_wongs_behalf(web_view, &url),
            (None, None) => {}
        }
    }

    /// The tab closed: what was kept for its sleep goes.
    pub(super) fn forget_sleep(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        let mut book = self.ivars().sleep.borrow_mut();
        book.sleeping.remove(&key);
        book.last_left.remove(&key);
    }

    /// What the sleep rule needs to know about the tab at `index` of the
    /// shown tab list. A missing tab counts as shown, so it never sleeps.
    fn sleep_state(&self, index: usize) -> TabState {
        let tabs = self.ivars().tabs.borrow();
        let Some(web_view) = tabs.get(index).cloned() else {
            return TabState {
                is_shown: true,
                ..TabState::default()
            };
        };
        let shown = self
            .shown_web_views()
            .iter()
            .any(|shown| ptr::eq(&**shown, &*web_view));
        self.tab_state(&web_view, tabs.is_pinned(index), shown)
    }

    /// What the sleep rule needs to know about `web_view`, a tab of the
    /// shown workspace or of a waiting one.
    fn tab_state(&self, web_view: &WKWebView, is_pinned: bool, is_shown: bool) -> TabState {
        let key = page_key(web_view);
        TabState {
            away_for: self
                .ivars()
                .sleep
                .borrow()
                .last_left
                .get(&key)
                .map(|left| left.elapsed()),
            is_shown,
            is_pinned,
            is_loading: unsafe { web_view.isLoading() },
            is_playing_sound: self.ivars().tab_audio.borrow().indicator(key)
                == super::tab_audio::AudioIndicator::Playing,
            // A call in a tab left alone must not end by itself.
            is_capturing: super::tab_capture::capture_of(web_view).is_capturing(),
            is_asleep: self.is_asleep(web_view),
        }
    }

    /// Gives the tab `web_view` a new web view in its place, made for
    /// the page it shows, and loads that page again from the tab's
    /// history: a sleep and, when the tab is shown, a wake at once. Used
    /// when the page needs another autoplay rule than the web view was
    /// made with (`match_sound_rule`). A tab that is not shown stays
    /// asleep until it is.
    pub(super) fn rebuild_tab(&self, web_view: &WKWebView) {
        let index = self
            .ivars()
            .tabs
            .borrow()
            .position(|tab| ptr::eq(&**tab, web_view));
        let Some(index) = index else {
            return;
        };
        self.sleep_tab(index);
        self.show_selected_tab();
    }

    /// Puts the tab at `index` of the shown tab list to sleep, whatever
    /// the rule says; callers check it first. A tab that already sleeps is
    /// left as it is.
    fn sleep_tab(&self, index: usize) {
        let Some(old) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        // An asleep tab's web view is empty: sleeping it again would keep
        // that empty history in place of the one it slept with, and the
        // tab would wake to nothing.
        if self.is_asleep(&old) {
            return;
        }
        let new = self.asleep_replacement(&old);
        self.ivars().tabs.borrow_mut().replace(index, new.clone());
        self.report_tab_opened(&new);
        self.schedule_refresh();
    }

    /// Puts the tab `old` to sleep: makes the empty web view that takes
    /// its place, hands it what the window keeps about the tab, notes
    /// what the tab needs to come back and releases `old`. The caller
    /// puts the returned web view where `old` was in its tab list.
    fn asleep_replacement(&self, old: &Retained<WKWebView>) -> Retained<WKWebView> {
        let info = SleepInfo {
            history: unsafe { old.interactionState() },
            url: self.page_url(old),
            title: self.display_title(old),
        };
        // Same data store (a container's stays a container's), and the
        // autoplay rule of the page that will load again when the tab
        // wakes (decision 57).
        let store = unsafe { old.configuration().websiteDataStore() };
        let new = self.make_tab_in_store(&store, self.sound_needs_a_click(info.url.as_deref()));
        self.move_tab_identity(old, &new);
        self.release_web_view(old);
        self.ivars()
            .sleep
            .borrow_mut()
            .sleeping
            .insert(page_key(&new), info);
        new
    }

    /// Moves what the window keeps about `old` to `new`: the user's name,
    /// mute, split view membership and place in the recent-use order.
    fn move_tab_identity(&self, old: &WKWebView, new: &Retained<WKWebView>) {
        let ivars = self.ivars();
        // A source tab that slept shows its source again when it wakes.
        crate::services::internal_pages::move_page_source(old, new);
        let custom = self.custom_title(old);
        if !custom.is_empty() {
            self.set_custom_title(new, &custom);
        }
        self.move_folder_membership(old, new);
        self.move_pinned_state(old, new);
        let (old_key, new_key) = (page_key(old), page_key(new));
        if ivars.tab_audio.borrow().is_muted(old_key) {
            ivars.tab_audio.borrow_mut().set_muted(new_key, true);
        }
        for member in ivars.split_group.borrow_mut().iter_mut() {
            if ptr::eq(&**member, old) {
                *member = new.clone();
            }
        }
        // The recent-use order, and a tab selected together with others
        // stays selected.
        for keys in [&ivars.recent_tabs, &ivars.multi_selection] {
            for key in keys.borrow_mut().iter_mut() {
                if *key == old_key {
                    *key = new_key;
                }
            }
        }
        let mut book = ivars.sleep.borrow_mut();
        if let Some(left) = book.last_left.get(&old_key).copied() {
            book.last_left.insert(new_key, left);
        }
    }
}
