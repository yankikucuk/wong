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
    pub fn current_session() -> session::Session {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        let windows = windows
            .iter()
            .filter(|controller| controller.ivars().mode == BrowsingMode::Standard)
            .filter_map(|controller| {
                let (saved, selected) = controller.saved_tabs(
                    &controller.ivars().tabs.borrow(),
                    &controller.ivars().split_group.borrow(),
                );
                (!saved.is_empty()).then(|| session::WindowSession {
                    tabs: saved,
                    selected,
                    workspace: controller.workspace_id(),
                    other_workspaces: controller.saved_waiting_workspaces(),
                    folders: controller.saved_folders(),
                })
            })
            .collect();
        session::Session { windows }
    }

    /// Takes the most recently closed tab's address (⇧⌘T).
    pub fn pop_closed_tab() -> Option<String> {
        CLOSED_TABS.with_borrow_mut(Vec::pop)
    }

    /// Forgets the recently closed tabs (clearing history removes them too).
    pub fn forget_closed_tabs() {
        CLOSED_TABS.with_borrow_mut(Vec::clear);
    }

    pub fn has_closed_tabs() -> bool {
        CLOSED_TABS.with_borrow(|closed| !closed.is_empty())
    }

    /// Opens a window whose tabs load `initial_inputs`, with tab `selected`
    /// in front.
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
        let controller = Self::new(mode, mtm);
        controller.start_in_workspace(&workspace);
        controller.build_window(mtm);
        OPEN_WINDOWS.with_borrow_mut(|windows| windows.push(controller.clone()));
        if mode == BrowsingMode::Standard {
            extensions::window_opened(&controller);
        }
        if let Some(window) = controller.ivars().window.get() {
            window.makeKeyAndOrderFront(None);
        }
        let initial_urls: Vec<String> = initial_inputs
            .iter()
            .filter_map(|input| address_input::resolve(input, settings::search_engine()))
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
                    if let Some(url) = address_input::resolve(address, settings::search_engine()) {
                        let opened = controller.routed_workspace(&url).is_some_and(|target| {
                            controller.switch_workspace_opening(&target, Some(&url))
                        });
                        if !opened {
                            controller.open_new_tab(Some(&url));
                        }
                    }
                }
                if let Some(window) = controller.ivars().window.get() {
                    window.makeKeyAndOrderFront(None);
                }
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
            .original(web_view)
            .or_else(|| self.ivars().error_pages.borrow().original(web_view));
        original
            .or_else(|| {
                self.page_url(web_view)
                    .filter(|url| !internal_pages::is_start_page(url))
            })
            .and_then(|url| url.absoluteString())
            .map(|address| address.to_string())
            .or_else(|| Self::held_address(web_view))
            .filter(|address| address != "about:blank")
    }

    /// Adds a closed tab to ⇧⌘T's list; private windows never do.
    pub(super) fn remember_closed(&self, address: String) {
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        CLOSED_TABS.with_borrow_mut(|closed| {
            closed.push(address);
            if closed.len() > MAXIMUM_CLOSED_TABS {
                closed.remove(0);
            }
        });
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
