//! Opening windows, restoring the saved session and reopening closed tabs.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    /// Opens a new browser window in the given mode and brings it to front.
    ///
    /// Each entry of `initial_inputs` opens in its own tab, resolved like
    /// typed address field text. With none, the window starts with one empty
    /// tab and the address field takes focus.
    pub fn open(mode: BrowsingMode, initial_inputs: &[String], mtm: MainThreadMarker) {
        Self::open_selecting(mode, initial_inputs, 0, None, mtm);
    }

    /// Recreates the windows of a saved session (standard windows only),
    /// with their pinned and muted tabs.
    pub fn restore_session(saved: &session::Session, mtm: MainThreadMarker) {
        for window in &saved.windows {
            let addresses: Vec<String> =
                window.tabs.iter().map(|tab| tab.address.clone()).collect();
            let controller = Self::open_selecting(
                BrowsingMode::Standard,
                &addresses,
                window.selected,
                Some(&window.workspace),
                mtm,
            );
            controller.keep_saved_workspaces(&window.other_workspaces);
            controller.restore_folders(&window.folders);
            controller.restore_tab_states(&window.tabs);
        }
    }

    /// Pins, mutes and splits restored tabs. The saved tabs are already in tab
    /// order (pinned first), so tab `index` belongs to `saved[index]`; if
    /// an address could not be opened the counts differ and nothing is
    /// applied rather than marking the wrong tabs.
    pub(super) fn restore_tab_states(&self, saved: &[session::SavedTab]) {
        let web_views: Vec<Retained<WKWebView>> =
            self.ivars().tabs.borrow().iter().cloned().collect();
        if web_views.len() != saved.len() {
            return;
        }
        // The marked tabs form the split view again (decision 38).
        let split: Vec<Retained<WKWebView>> = web_views
            .iter()
            .zip(saved)
            .filter(|(_, tab)| tab.split)
            .map(|(web_view, _)| web_view.clone())
            .take(split_view::MAXIMUM_PANES)
            .collect();
        if split.len() > 1 {
            *self.ivars().split_group.borrow_mut() = split;
            self.show_selected_tab();
        }
        for (index, (web_view, tab)) in web_views.iter().zip(saved).enumerate() {
            if tab.pinned {
                self.ivars().tabs.borrow_mut().set_pinned(index, true);
            }
            if tab.muted {
                self.ivars()
                    .tab_audio
                    .borrow_mut()
                    .set_muted(page_key(web_view), true);
            }
            if !tab.title.is_empty() {
                self.set_custom_title(web_view, &tab.title);
            }
            self.restore_folder_membership(web_view, &tab.folder);
            self.restore_pinned_state(web_view, tab.essential, &tab.home);
        }
        self.schedule_refresh();
    }

    /// The open standard windows and their tabs, for saving at quit.
    /// Private windows are left out on purpose.
    ///
    /// While no open window has anything to save, the session is the
    /// standard window closed last (`Session::of_windows`): closing the
    /// last window and quitting used to start the next launch empty.
    pub fn current_session() -> session::Session {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        let open = windows
            .iter()
            .filter_map(|controller| controller.window_session())
            .collect();
        LAST_CLOSED_WINDOW
            .with_borrow(|last_closed| session::Session::of_windows(open, last_closed.as_ref()))
    }

    /// This window as the session stores it: the shown workspace's tabs
    /// and those of its other workspaces. `None` for private windows and
    /// for windows with nothing worth saving in any workspace.
    pub(super) fn window_session(&self) -> Option<session::WindowSession> {
        if self.ivars().mode != BrowsingMode::Standard {
            return None;
        }
        let (tabs, selected) = self.saved_tabs(
            &self.ivars().tabs.borrow(),
            &self.ivars().split_group.borrow(),
        );
        let other_workspaces = self.saved_waiting_workspaces();
        // A window that shows only a new tab page is still worth saving
        // when its other workspaces hold tabs (ADR 0035, F02).
        if tabs.is_empty() && other_workspaces.is_empty() {
            return None;
        }
        Some(session::WindowSession {
            tabs,
            selected,
            workspace: self.workspace_id(),
            other_workspaces,
            folders: self.saved_folders(),
        })
    }

    /// Keeps this window, which is about to close, as the one the session
    /// falls back to (`current_session`). Must run before its tabs are
    /// released. A standard window that closes with nothing to save (its
    /// last tab was closed) clears the fallback: the owner emptied it on
    /// purpose, and an older closed window must not come back instead.
    pub(super) fn remember_as_last_closed_window(&self) {
        if self.ivars().mode == BrowsingMode::Standard {
            LAST_CLOSED_WINDOW.set(self.window_session());
        }
    }

    /// Takes the most recently closed tab's address (⇧⌘T).
    pub fn pop_closed_tab() -> Option<String> {
        CLOSED_TABS.with_borrow_mut(Vec::pop)
    }

    /// Forgets the recently closed tabs and the window closed last
    /// (clearing history removes them too).
    pub fn forget_closed_tabs() {
        CLOSED_TABS.with_borrow_mut(Vec::clear);
        LAST_CLOSED_WINDOW.set(None);
    }

    /// Whether Reopen Closed Tab has anything to bring back.
    pub fn has_closed_tabs() -> bool {
        CLOSED_TABS.with_borrow(|closed| !closed.is_empty())
    }

    /// Opens a window whose tabs load `initial_inputs`, with tab `selected`
    /// in front (the first tab when there is no such tab).
    /// `workspace` is the workspace to show (a restored window's); `None`
    /// takes the front window's. It is set before any tab opens, because
    /// a workspace's container decides where its tabs keep their data.
    pub(super) fn open_selecting(
        mode: BrowsingMode,
        initial_inputs: &[String],
        selected: usize,
        workspace: Option<&str>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        // New windows open in the workspace of the front window.
        let workspace = workspace.map(str::to_string).unwrap_or_else(|| {
            Self::front_standard_window()
                .map(|window| window.workspace_id())
                .unwrap_or_default()
        });
        let controller = Self::new(mode, None, mtm);
        controller.start_in_workspace(&workspace);
        controller.build_window(mtm);
        OPEN_WINDOWS.with_borrow_mut(|windows| windows.push(controller.clone()));
        if mode == BrowsingMode::Standard {
            extensions::window_opened(&controller);
        }
        controller.bring_to_front();
        let initial_urls: Vec<String> = initial_inputs
            .iter()
            .filter_map(|input| address_input::resolve(input, &controller.search_engines()))
            .collect();
        if initial_urls.is_empty() {
            controller.open_new_tab(None);
        } else {
            // Every tab starts asleep and only the one shown first loads;
            // the others load when they are first shown. Restoring eighty
            // tabs therefore starts one page, not eighty, and the tab list
            // is built once instead of once per tab.
            for url in &initial_urls {
                controller.add_sleeping_tab(url);
            }
            // Show the first address (like opening several links at once),
            // or the tab that was selected when the session was saved.
            let mut tabs = controller.ivars().tabs.borrow_mut();
            if !tabs.select(selected) {
                tabs.select(0);
            }
            drop(tabs);
            controller.show_selected_tab();
        }
        controller
    }

    /// Opens `addresses` as new tabs in the frontmost browser window, or in
    /// a new window when none is open.
    pub fn open_in_front_window(addresses: &[String], mtm: MainThreadMarker) {
        let front = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| {
                    controller
                        .ivars()
                        .window
                        .get()
                        .is_some_and(|window| window.isKeyWindow())
                })
                .or_else(|| windows.last())
                .cloned()
        });
        match front {
            Some(controller) => {
                for address in addresses {
                    if let Some(url) = address_input::resolve(address, &controller.search_engines())
                    {
                        let opened = controller.routed_workspace(&url).is_some_and(|target| {
                            controller.switch_workspace_opening(&target, Some(&url))
                        });
                        if !opened {
                            controller.open_new_tab(Some(&url));
                        }
                    }
                }
                controller.bring_to_front();
            }
            None => Self::open(BrowsingMode::Standard, addresses, mtm),
        }
    }

    // MARK: Closed tabs and sessions
    /// The address worth reopening for a tab: the article behind a reader
    /// view, the address behind an error page, a page still waiting for
    /// protection, or simply the page. `None` for empty tabs.
    pub(super) fn address_to_keep(&self, web_view: &WKWebView) -> Option<String> {
        let original = self
            .ivars()
            .reader_pages
            .borrow()
            .original(page_key(web_view))
            .or_else(|| {
                self.ivars()
                    .error_pages
                    .borrow()
                    .original(page_key(web_view))
            });
        original
            .or_else(|| {
                self.page_url(web_view)
                    .filter(|url| !internal_pages::is_start_page(url))
                    // A page's source is kept in memory only.
                    .filter(|url| !internal_pages::is_source_page(url))
            })
            .and_then(|url| url.absoluteString())
            .map(|address| address.to_string())
            .or_else(|| Self::held_address(web_view))
            .filter(|address| address != "about:blank")
    }

    /// Adds a closed tab to ⇧⌘T's list; private windows never do. Only
    /// addresses a tab can be opened on again are kept: with no window
    /// open, anything else (`blob:`, an extension's page) was handed to
    /// the address rules and came back as a web search for the address.
    pub(super) fn remember_closed(&self, address: String) {
        if self.ivars().mode == BrowsingMode::Private || !session::is_restorable(&address) {
            return;
        }
        CLOSED_TABS.with_borrow_mut(|closed| {
            closed.push(address);
            if closed.len() > MAXIMUM_CLOSED_TABS {
                closed.remove(0);
            }
        });
    }

    /// Puts this window in front of the app's other windows.
    pub fn bring_to_front(&self) {
        if let Some(window) = self.ivars().window.get() {
            window.makeKeyAndOrderFront(None);
        }
    }

    /// The controller of `window` while it is an open browser window: for
    /// the app-wide event monitors, which see events of every window.
    pub(super) fn for_window(window: &NSWindow) -> Option<Retained<Self>> {
        OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| {
                    controller
                        .ivars()
                        .window
                        .get()
                        .is_some_and(|own| ptr::eq(&**own, window))
                })
                .cloned()
        })
    }

    /// Open standard windows (extensions never see private windows).
    pub fn standard_windows() -> Vec<Retained<BrowserWindowController>> {
        OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .filter(|controller| controller.ivars().mode == BrowsingMode::Standard)
                .cloned()
                .collect()
        })
    }

    /// The tab on screen in the front standard window: where Settings
    /// reads a QR code from "the current tab" (ADR 0049). Private windows
    /// are never used for it.
    pub fn front_standard_tab() -> Option<Retained<WKWebView>> {
        Self::front_standard_window()?.selected_web_view()
    }

    /// The key standard window, or the last opened one.
    pub fn front_standard_window() -> Option<Retained<BrowserWindowController>> {
        let windows = Self::standard_windows();
        windows
            .iter()
            .find(|controller| {
                controller
                    .ivars()
                    .window
                    .get()
                    .is_some_and(|window| window.isKeyWindow())
            })
            .or_else(|| windows.last())
            .cloned()
    }
}

impl BrowserWindowController {
    /// Stores the window's size for the next window to open at (see
    /// `window_setup::opening_window_size`). A full-screen window is the
    /// screen's size, not one the user chose, so it is not stored.
    pub(super) fn remember_window_size(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return;
        }
        let size = window.frame().size;
        crate::services::settings::set_window_size(crate::model::window_size::WindowSize::new(
            size.width,
            size.height,
        ));
    }
}

impl BrowserWindowController {
    /// Opens the tab closed last again, in a new tab that takes the
    /// keyboard (so a floating address bar left open goes away).
    pub(super) fn reopen_last_closed_tab(&self) {
        if let Some(address) = Self::pop_closed_tab() {
            self.open_new_tab(Some(&address));
            // The floating address bar of the tab being left (an empty
            // new tab keeps it open for typing) must not stay over the
            // page that comes back: the page takes the keyboard, which
            // ends the editing and puts the bar away.
            self.give_page_focus();
        }
    }
}
