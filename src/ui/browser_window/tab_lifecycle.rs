//! Creating, showing, selecting and closing tabs; pinning and muting them.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;
use objc2_web_kit::WKWebExtensionTabChangedProperties;

impl BrowserWindowController {
    // MARK: Tabs
    /// A tab whose data lives in `store` (a container's), set up like the
    /// window's own tabs. `sound_needs_a_click` is the autoplay rule of
    /// the page the tab is made for (`sound_needs_a_click`).
    pub(super) fn make_tab_in_store(
        &self,
        store: &objc2_web_kit::WKWebsiteDataStore,
        sound_needs_a_click: bool,
    ) -> Retained<WKWebView> {
        let mtm = self.mtm();
        let configuration =
            web_view_configuration::make_configuration(store, sound_needs_a_click, mtm);
        self.install_page_scripts(&configuration);
        // Web extensions run in standard windows only.
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::attach(&configuration);
        }
        self.make_web_view(&configuration)
    }

    /// Creates a web view wired to this controller. `configuration` is set
    /// when WebKit supplies one (pages opening a new window); otherwise the
    /// tab gets a configuration of its own in the shown workspace's store.
    pub(super) fn make_tab(
        &self,
        configuration: Option<&WKWebViewConfiguration>,
    ) -> Retained<WKWebView> {
        let Some(configuration) = configuration else {
            // The shown workspace's container, or the window's store.
            let store = self.data_store_for_container(&self.workspace_container(None));
            // The page is not known yet, so the tab starts with what
            // Settings says about sound; a site with its own rule gets a
            // web view made for it when it loads (`match_sound_rule`).
            return self.make_tab_in_store(&store, settings::block_autoplay_with_sound());
        };
        // WebKit gives a pop-up its opener's configuration, and the copy
        // keeps the opener's own content controller object. Blocking rules
        // are switched per site on that controller
        // (`content_blocking::configure_for_page`), so sharing it would let
        // the pop-up's site turn blocking off in the opener (decision 46
        // audit). The pop-up gets a controller of its own with the same
        // scripts.
        let controller = unsafe { WKUserContentController::new(self.mtm()) };
        unsafe { configuration.setUserContentController(&controller) };
        // A tab with no page: no YouTube page to reload.
        let _ = content_blocking::configure_for_page(
            &controller,
            None,
            content_blocking::PageSource::Site,
        );
        self.install_page_scripts(configuration);
        self.make_web_view(configuration)
    }

    /// Adds wong's scripts and message channels to `configuration`'s
    /// content controller: per-tab mute and the playing-sound speaker,
    /// Boosts and Zaps (decision 39), the scroll edge, what was
    /// right-clicked for the context menu, readable JSON (decision 48)
    /// and saving and filling logins (decision 80).
    fn install_page_scripts(&self, configuration: &WKWebViewConfiguration) {
        let mtm = self.mtm();
        let mode = self.ivars().mode;
        tab_audio::install(configuration, mtm);
        site_style_views::install(configuration, mode, mtm);
        page_scroll::install(configuration, mtm);
        page_menu::install(configuration, mtm);
        json_viewer::install(configuration, mtm);
        password_fill::install(configuration, mode, mtm);
    }

    /// The tab's web view for `configuration`, wired to this controller.
    fn make_web_view(&self, configuration: &WKWebViewConfiguration) -> Retained<WKWebView> {
        // Every tab's page can be ⌘-clicked (`modified_clicks`).
        super::modified_clicks::install_monitor();
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), INITIAL_WINDOW_SIZE);
        // A web view whose context menu wong can change (`page_menu`).
        let web_view = page_menu::PageWebView::for_tab(frame, configuration, self.mtm());
        unsafe {
            web_view.setAllowsBackForwardNavigationGestures(true);
            web_view.setAllowsMagnification(true);
        }
        web_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        self.wire_web_view(&web_view);
        crate::services::crash_journal::note("tab opened");
        web_view
    }

    /// Makes this controller the one `web_view` answers to: its
    /// delegates and the observer of its title, address and progress.
    /// For a web view made here, and for one that arrives from another
    /// window with its page (`tab_moving`); [`Self::unwire_web_view`]
    /// undoes it.
    pub(super) fn wire_web_view(&self, web_view: &WKWebView) {
        unsafe {
            web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(self)));
            web_view.setUIDelegate(Some(ProtocolObject::from_ref(self)));
        }
        // Inspectable only with the Developer switch on, and never in a
        // private window (decision 57).
        self.apply_inspectability(web_view);
        for key_path in OBSERVED_KEY_PATHS {
            unsafe {
                web_view.addObserver_forKeyPath_options_context(
                    self,
                    &NSString::from_str(key_path),
                    NSKeyValueObservingOptions::New,
                    ptr::null_mut(),
                );
            }
        }
        // Idle time for tab sleeping counts from here until first shown.
        self.stamp_left(page_key(web_view));
    }

    /// Adds a tab at the end, selects it and loads `url` or focuses the
    /// address field.
    pub(super) fn open_new_tab(&self, url: Option<&str>) {
        let tab = self.make_tab(None);
        self.ivars().tabs.borrow_mut().push_and_select(tab.clone());
        self.report_tab_opened(&tab);
        self.show_selected_tab();
        match url {
            Some(url) => self.load_in_selected_tab(url),
            None => {
                // An empty tab shows the new tab page, with the cursor in
                // the address field ready for typing.
                self.load_in_selected_tab(self.start_page_address());
                self.focus_address();
            }
        }
    }

    /// The new tab page of this window's kind: a private window's says
    /// that it is private.
    pub(super) fn start_page_address(&self) -> &'static str {
        match self.ivars().mode {
            BrowsingMode::Standard => internal_pages::START_URL,
            BrowsingMode::Private => internal_pages::PRIVATE_START_URL,
        }
    }

    /// The web views of the tabs at `indices` in the shown tab list,
    /// skipping indices that are out of range.
    pub(super) fn web_views_at(&self, indices: &[usize]) -> Vec<Retained<WKWebView>> {
        let tabs = self.ivars().tabs.borrow();
        indices
            .iter()
            .filter_map(|index| tabs.get(*index).cloned())
            .collect()
    }

    /// Closes the tab at `index` (pinned or not): its address is kept for
    /// Reopen Closed Tab, its web view released, and the next tab shown,
    /// or the window's next workspace with tabs when it was the last.
    pub(super) fn close_tab_at(&self, index: usize) {
        let address = self
            .ivars()
            .tabs
            .borrow()
            .get(index)
            .and_then(|tab| self.address_to_keep(tab));
        if let Some(address) = address {
            self.remember_closed(address);
        }
        let closed = self.ivars().tabs.borrow_mut().close(index);
        match closed {
            Some(AfterClose::Closed(web_view)) => {
                self.release_web_view(&web_view);
                self.show_selected_tab();
            }
            Some(AfterClose::ClosedLast(web_view)) => {
                self.release_web_view(&web_view);
                self.after_last_tab_closed();
            }
            None => {}
        }
    }

    /// The shown workspace has no tab left. The window closes, like
    /// Safari, only when none of its other workspaces holds tabs;
    /// otherwise it shows the next workspace that does. Closing it there
    /// discarded those workspaces' tabs, pins and folders without a word
    /// (ADR 0035, F02).
    pub(super) fn after_last_tab_closed(&self) {
        if let Some(next) = self.next_workspace_with_tabs() {
            self.switch_workspace(&next);
        } else if let Some(window) = self.ivars().window.get() {
            window.close();
        }
    }

    /// What "Clear" would close now (`TabList::clear_plan`). `None` when
    /// there is nothing to clear, and always in private windows: their
    /// closed tabs are never remembered, so Clear could not be undone
    /// there.
    pub(super) fn clear_plan(&self) -> Option<ClearPlan> {
        if self.ivars().mode == BrowsingMode::Private {
            return None;
        }
        self.ivars()
            .tabs
            .borrow()
            .clear_plan(|tab| self.address_to_keep(tab).is_none())
    }

    /// The sidebar's "Clear" and Window > Clear Tabs (decision 55): closes
    /// the shown workspace's unpinned tabs without asking. Each one is
    /// remembered like a tab closed by hand, so Reopen Closed Tab brings
    /// them back one by one, last closed first. Pinned tabs and
    /// Essentials stay; when none would be left, a new tab opens first,
    /// because a window does not stay open without a tab.
    pub(super) fn clear_workspace_tabs(&self) {
        let Some(plan) = self.clear_plan() else {
            return;
        };
        let targets = self.web_views_at(&plan.close);
        if plan.opens_new_tab {
            self.open_new_tab(None);
        }
        self.close_tabs_together(&targets);
    }

    /// Closes `targets` in one step: they leave the tab list together,
    /// each is remembered for Reopen Closed Tab and released, and the
    /// window is brought up to date once.
    ///
    /// Closing them one after the other rebuilt the tab list once per
    /// tab, and each close showed the next tab, which woke a sleeping one
    /// and started its page load only for it to be closed by the next
    /// step (ADR 0035, F09).
    pub(super) fn close_tabs_together(&self, targets: &[Retained<WKWebView>]) {
        let indices: Vec<usize> = targets
            .iter()
            .filter_map(|target| self.index_of_web_view(target))
            .collect();
        if indices.is_empty() {
            return;
        }
        let closed = self.ivars().tabs.borrow_mut().close_many(&indices);
        for web_view in &closed {
            if let Some(address) = self.address_to_keep(web_view) {
                self.remember_closed(address);
            }
            self.release_web_view(web_view);
        }
        if self.ivars().tabs.borrow().is_empty() {
            self.after_last_tab_closed();
        } else {
            self.show_selected_tab();
        }
    }

    /// Puts the selected tab's web view into the page container.
    pub(super) fn show_selected_tab(&self) {
        // A preview belongs to the tab it was opened from.
        self.close_glance_if_tab_changed();
        // So does the password bar's offer (decision 80).
        self.show_password_bar_for_selected_tab();
        self.refresh_scroll_edge();
        let ivars = self.ivars();
        let (Some(container), Some(selected)) =
            (ivars.page_container.get(), self.selected_web_view())
        else {
            return;
        };
        let already_shown =
            unsafe { selected.superview() }.is_some_and(|parent| ptr::eq(&*parent, &**container));
        if !already_shown {
            crate::services::crash_journal::note(format!(
                "tab selected: {}",
                crate::services::crash_journal::site_of_url(
                    self.page_url(&selected).as_deref(),
                    self.is_private()
                )
            ));
            if let Some(bar) = ivars.find_bar.get() {
                bar.hide();
            }
            // The site panel and the Boost editor are about the page
            // that was shown.
            self.dismiss_page_panel();
            if ivars.mode == BrowsingMode::Standard {
                extensions::tab_activated(&selected, self);
                // Per-tab actions (`pageAction.show`, a tab's badge)
                // follow the selected tab.
                self.refresh_extension_buttons();
            }
        }
        self.note_tab_shown(&selected);
        for shown in self.shown_web_views() {
            self.wake_if_asleep(&shown);
        }
        // The selected tab alone, or its split group; the waiting note
        // stays on top. The page fills the card; `window_layout` keeps the
        // card below the toolbar and tab strip.
        let waiting_note = ivars
            .waiting_view
            .get()
            .map(|waiting| -> &NSView { &waiting.root });
        self.place_web_views(container, &self.shown_web_views(), waiting_note);

        // Show this tab's address before the field may take focus: once it
        // is being edited, refreshing leaves the text alone, and switching
        // to an empty tab would keep the previous tab's address.
        self.refresh_address_field();
        if let Some(window) = ivars.window.get() {
            // The new tab page counts as empty: focus goes to the address.
            let has_page =
                unsafe { selected.URL() }.is_some_and(|url| !internal_pages::is_start_page(&url));
            if has_page {
                window.makeFirstResponder(Some(&selected));
            } else {
                self.focus_address();
            }
        }
        self.refresh_now();
    }

    /// Detaches everything that points back at this controller before the
    /// web view is released, and stops what it loads.
    pub(super) fn release_web_view(&self, web_view: &WKWebView) {
        crate::services::crash_journal::note("tab closed");
        page_menu::forget(web_view);
        internal_pages::forget_page_source(web_view);
        self.forget_password_state(web_view);
        unsafe { web_view.stopLoading() };
        // Each tab has a content controller of its own (`make_tab`), and
        // WebKit kept it alive, with its scripts, as long as wong's message
        // handlers stayed registered on it: one controller per closed or
        // slept tab for the rest of the run (measured 2026-11-19,
        // docs/KNOWN-ISSUES.md). A released web view never loads again, so
        // nothing listens on these channels any more.
        unsafe {
            web_view
                .configuration()
                .userContentController()
                .removeAllScriptMessageHandlers();
        }
        self.unwire_web_view(web_view);
    }

    /// Takes `web_view` out of this window without touching its page:
    /// everything this controller keeps about the tab is forgotten and
    /// the web view no longer answers to it. A released tab goes through
    /// here, and so does one that moves to another window with its page
    /// (`tab_moving`), which that window then wires to itself.
    pub(super) fn unwire_web_view(&self, web_view: &WKWebView) {
        HELD_LOADS.with_borrow_mut(|held| held.retain(|(tab, _)| !ptr::eq(&**tab, web_view)));
        self.forget_in_split(web_view);
        self.forget_custom_title(web_view);
        self.forget_sleep(web_view);
        self.forget_folder_membership(web_view);
        self.forget_pinned_state(web_view);
        self.forget_readable(web_view);
        let ivars = self.ivars();
        let key = page_key(web_view);
        ivars.scrolled_pages.borrow_mut().remove(&key);
        ivars
            .recent_tabs
            .borrow_mut()
            .retain(|recent| *recent != key);
        // A page key is the web view's address, which a later tab can get
        // again: left in the selection, a closed tab's key made that new
        // tab "selected" with the others (ADR 0035, F19).
        ivars
            .multi_selection
            .borrow_mut()
            .retain(|selected| *selected != key);
        if ivars.mode == BrowsingMode::Standard {
            extensions::tab_closed(web_view, ivars.window_is_closing.get());
        }
        ivars.reader_pages.borrow_mut().forget(key);
        ivars.password_pages.borrow_mut().remove(&key);
        ivars.error_pages.borrow_mut().forget(key);
        ivars.generated_page_loads.borrow_mut().remove(&key);
        ivars.failed_connections.borrow_mut().remove(&key);
        ivars.posted_pages.borrow_mut().remove(&key);
        ivars.trusted_internal_loads.borrow_mut().forget(key);
        ivars.tab_audio.borrow_mut().forget(key);
        for key_path in OBSERVED_KEY_PATHS {
            unsafe { web_view.removeObserver_forKeyPath(self, &NSString::from_str(key_path)) };
        }
        unsafe {
            web_view.setNavigationDelegate(None);
            web_view.setUIDelegate(None);
        }
        web_view.removeFromSuperview();
    }

    /// The selected tab's web view; `None` only while a window is being
    /// built or torn down.
    pub fn selected_web_view(&self) -> Option<Retained<WKWebView>> {
        self.ivars().tabs.borrow().selected().cloned()
    }

    // MARK: Navigation and address field
    /// Loads an already resolved URL string. Invalid URLs are ignored; the
    /// address field keeps what the user typed so they can fix it.
    pub(super) fn load_in_selected_tab(&self, url: &str) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
            return;
        };
        // Loads started here come from the user (address field, menus,
        // launch arguments), so internal pages may open.
        self.load_on_wongs_behalf(&web_view, &url);
    }

    /// Loads `url` in `web_view` when wong itself decided to (the address
    /// field, menus, waking a sleeping tab, a pinned tab going home), so
    /// an internal page may open there. Loads that a page asked for
    /// (links, pop-ups, link hints) must use `load_url` instead.
    pub(super) fn load_on_wongs_behalf(&self, web_view: &WKWebView, url: &NSURL) {
        self.trust_internal_load(web_view, url);
        // Auto-fill counts this load as wong's own, which clears a tab's
        // taint (ADR 0048, "Phase 2", rule 5).
        super::password_fill::note_own_load(web_view, url);
        load_url(web_view, url);
    }

    /// Notes that wong itself is about to take `web_view` to `url`: an
    /// internal page there may open once (`may_open_internal_page`), and
    /// any trust left from an earlier load of the tab goes when `url` is a
    /// website. Used by every load wong starts, and by a sleeping tab that
    /// wakes from its history, which is just as much wong's own doing.
    pub(super) fn trust_internal_load(&self, web_view: &WKWebView, url: &NSURL) {
        let tab = page_key(web_view);
        let mut trusted = self.ivars().trusted_internal_loads.borrow_mut();
        if internal_pages::is_internal_url(url) {
            trusted.trust(tab, absolute_address(url));
        } else {
            trusted.forget(tab);
        }
    }

    // MARK: Pinned and muted tabs
    /// Pins an unpinned tab or unpins a pinned one.
    pub(super) fn toggle_pinned(&self, index: usize) {
        let mut tabs = self.ivars().tabs.borrow_mut();
        let pinned = tabs.is_pinned(index);
        let moved_to = tabs.set_pinned(index, !pinned);
        drop(tabs);
        if let Some(position) = moved_to {
            // Homes and Essentials follow the pin (decision 42).
            self.pin_changed(position);
            // Extensions hear of the pin and of the move it made.
            if let Some(web_view) = self.ivars().tabs.borrow().get(position).cloned() {
                self.report_tab_state(&web_view, WKWebExtensionTabChangedProperties::Pinned);
            }
            self.report_tab_moved(index, position);
        }
        self.schedule_refresh();
    }

    /// Mutes a tab or unmutes it, in every frame that reported so far;
    /// frames that appear later ask for the state themselves.
    pub(super) fn toggle_muted(&self, index: usize) {
        let Some(web_view) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let key = page_key(&web_view);
        let muted = !self.ivars().tab_audio.borrow().is_muted(key);
        let frames = self.ivars().tab_audio.borrow_mut().set_muted(key, muted);
        let world = tab_audio::content_world(self.mtm());
        let call = NSString::from_str(&tab_audio::set_muted_call(muted));
        for frame in frames {
            unsafe {
                web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                    &call,
                    Some(&frame),
                    &world,
                    None,
                );
            }
        }
        self.report_tab_state(&web_view, WKWebExtensionTabChangedProperties::Muted);
        self.schedule_refresh();
    }

    /// A frame of `web_view` reported whether it is audible. Returns whether
    /// its tab is muted, which the script applies. Called by the shared
    /// message handler in `tab_audio`.
    pub(super) fn tab_audio_reported(
        web_view: &WKWebView,
        report: tab_audio::AudioReport,
        frame: Retained<objc2_web_kit::WKFrameInfo>,
    ) -> bool {
        // Also for tabs of a workspace that is not shown and for a link
        // preview. Looking in the shown tabs only, a muted tab that
        // navigated while its workspace waited was told "not muted" and
        // played aloud, and a tab whose sound ended there kept its
        // speaker and never slept (ADR 0035, F06).
        let owner = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| controller.holds_web_view(web_view))
                .cloned()
        });
        let Some(controller) = owner else {
            return false;
        };
        let key = page_key(web_view);
        let before = controller.ivars().tab_audio.borrow().indicator(key);
        let muted = controller
            .ivars()
            .tab_audio
            .borrow_mut()
            .report(key, report, frame);
        if controller.ivars().tab_audio.borrow().indicator(key) != before {
            controller.report_tab_state(web_view, WKWebExtensionTabChangedProperties::PlayingAudio);
            controller.schedule_refresh();
        }
        muted
    }

    /// Moves the tab at `from` towards `to` (`TabList::move_tab` keeps it
    /// in its pinned or unpinned group) and tells extensions where it
    /// went: dragging a tab and Move Tab Left / Right.
    pub(super) fn move_tab_and_report(&self, from: usize, to: usize) {
        let moved = self.ivars().tabs.borrow().get(from).cloned();
        self.ivars().tabs.borrow_mut().move_tab(from, to);
        if let Some(landed) = moved.and_then(|web_view| self.index_of_web_view(&web_view)) {
            self.report_tab_moved(from, landed);
        }
    }

    /// Asks every frame that said it plays sound whether it still does,
    /// in all windows (a timer calls this once a minute). A frame that
    /// was removed from its page cannot tell wong that its sound ended;
    /// its tab then showed the speaker, and stayed awake, until the page
    /// navigated (ADR 0035, F14). Such a frame fails to answer and is
    /// forgotten here.
    pub fn check_playing_tabs() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            let playing = controller.ivars().tab_audio.borrow().playing_tabs();
            if playing.is_empty() {
                continue;
            }
            for web_view in controller.every_web_view() {
                if playing.contains(&page_key(&web_view)) {
                    controller.check_audible_frames(&web_view);
                }
            }
        }
    }

    /// Asks each frame of `web_view` that last reported sound whether it
    /// still plays, and forgets those that say no or cannot answer. When
    /// that silences the tab, the speaker goes and extensions hear that
    /// the tab is no longer audible, as when the script reports it.
    fn check_audible_frames(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        let frames = self.ivars().tab_audio.borrow().audible_frames(key);
        let world = tab_audio::content_world(self.mtm());
        let call = NSString::from_str(tab_audio::IS_AUDIBLE_CALL);
        for (frame_id, frame) in frames {
            let controller = self.retain();
            let page = web_view.retain();
            let answered =
                block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                    // SAFETY: WebKit passes the script's value, or null with
                    // an error when the frame is gone.
                    let still_audible = unsafe { result.as_ref() }
                        .and_then(|value| value.downcast_ref::<objc2_foundation::NSNumber>())
                        .is_some_and(|number| number.boolValue());
                    if still_audible {
                        return;
                    }
                    // The frame id is unique to one document, so an answer
                    // that arrives after the tab moved on removes nothing.
                    let audio = &controller.ivars().tab_audio;
                    let before = audio.borrow().indicator(key);
                    audio.borrow_mut().frame_fell_silent(key, &frame_id);
                    if audio.borrow().indicator(key) != before {
                        controller.report_tab_state(
                            &page,
                            WKWebExtensionTabChangedProperties::PlayingAudio,
                        );
                        controller.schedule_refresh();
                    }
                });
            unsafe {
                web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                    &call,
                    Some(&frame),
                    &world,
                    Some(&answered),
                );
            }
        }
    }

    /// Window menu titles that follow the selected tab: Pin/Unpin and
    /// Mute/Unmute.
    pub(super) fn update_tab_menu_titles(&self, item: &NSMenuItem) {
        let action = item.action();
        let tabs = self.ivars().tabs.borrow();
        let Some(index) = tabs.selected_index() else {
            return;
        };
        if action == Some(sel!(togglePinSelectedTab:)) {
            let title = if tabs.is_pinned(index) {
                Text::MenuUnpinTab
            } else {
                Text::MenuPinTab
            };
            item.setTitle(&NSString::from_str(text(title)));
        } else if action == Some(sel!(toggleMuteSelectedTab:)) {
            let muted = tabs.selected().is_some_and(|web_view| {
                self.ivars().tab_audio.borrow().is_muted(page_key(web_view))
            });
            let title = if muted {
                Text::MenuUnmuteTab
            } else {
                Text::MenuMuteTab
            };
            item.setTitle(&NSString::from_str(text(title)));
        }
    }

    /// Where `web_view` is in the shown tab list; `None` for a tab of a
    /// waiting workspace, the link preview and other windows' tabs.
    pub fn index_of_web_view(&self, web_view: &WKWebView) -> Option<usize> {
        self.ivars()
            .tabs
            .borrow()
            .position(|tab| ptr::eq(&**tab, web_view))
    }

    /// Whether `web_view` is the selected tab.
    pub fn is_selected_web_view(&self, web_view: &WKWebView) -> bool {
        self.selected_web_view()
            .is_some_and(|selected| ptr::eq(&*selected, web_view))
    }

    /// Selects and shows the tab of `web_view` when it is in the shown
    /// tab list (web extensions, split panes).
    pub fn select_web_view(&self, web_view: &WKWebView) {
        if let Some(index) = self.index_of_web_view(web_view) {
            self.ivars().tabs.borrow_mut().select(index);
            self.show_selected_tab();
        }
    }

    /// Closes the tab of `web_view` when it is in the shown tab list (web
    /// extensions' `tabs.remove`).
    pub fn close_web_view(&self, web_view: &WKWebView) {
        if let Some(index) = self.index_of_web_view(web_view) {
            self.close_tab_at(index);
        }
    }
}

impl BrowserWindowController {
    /// What ⌘W does to the selected tab (`TabList::close_shortcut`): closes
    /// it, or keeps a pinned tab and shows the first unpinned one.
    pub(super) fn close_tab_with_shortcut(&self) {
        let shortcut = self.ivars().tabs.borrow().close_shortcut();
        match shortcut {
            Some(CloseShortcut::Close(index)) => self.close_tab_at(index),
            Some(CloseShortcut::Select(index)) => {
                self.ivars().tabs.borrow_mut().select(index);
                self.show_selected_tab();
            }
            Some(CloseShortcut::Stay) | None => {}
        }
    }
}
