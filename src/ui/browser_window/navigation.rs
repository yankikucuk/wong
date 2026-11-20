//! Deciding where navigations go, recording visits, internal pages, failures
//! and the loading state.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use std::time::Instant;

use super::*;
use crate::model::https_only::{self, HttpVerdict, SessionHosts};
use crate::model::pending_titles::{PendingTitles, SETTLE_TIME};

thread_local! {
    /// Titles pages changed to, until they have settled and are written
    /// to the history (`record_title`). Standard windows only.
    static PENDING_TITLES: RefCell<PendingTitles> = RefCell::new(PendingTitles::default());
    /// Runs while titles are waiting; see `start_title_writes`.
    static TITLE_WRITE_TIMER: RefCell<Option<Retained<objc2_foundation::NSTimer>>> = const { RefCell::new(None) };
}

/// Starts the timer that writes settled titles, unless it runs already.
/// It stops itself when nothing is waiting, so no timer runs while pages
/// keep their titles.
fn start_title_writes() {
    if TITLE_WRITE_TIMER.with_borrow(Option::is_some) {
        return;
    }
    let tick = block2::RcBlock::new(|_timer: ptr::NonNull<objc2_foundation::NSTimer>| {
        write_settled_titles();
    });
    let timer = unsafe {
        objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            SETTLE_TIME.as_secs_f64() / 2.0,
            true,
            &tick,
        )
    };
    TITLE_WRITE_TIMER.set(Some(timer));
}

/// The timer's tick: writes the titles that stopped changing and stops
/// the timer once none are waiting.
fn write_settled_titles() {
    let settled = PENDING_TITLES.with_borrow_mut(|titles| titles.take_settled(Instant::now()));
    for (url, title) in settled {
        library::with_library(|library| library.update_latest_title(&url, &title));
    }
    if PENDING_TITLES.with_borrow(PendingTitles::is_empty)
        && let Some(timer) = TITLE_WRITE_TIMER.take()
    {
        timer.invalidate();
    }
}

/// The scheme, host and port of `url` as one text. Two addresses of a
/// generated page are compared by it: WebKit may hand an address back
/// spelled differently (a `/` added after the host), but never on
/// another origin.
pub(super) fn web_origin_text(url: &NSURL) -> String {
    let scheme = url
        .scheme()
        .map(|scheme| scheme.to_string().to_ascii_lowercase())
        .unwrap_or_default();
    let host = url
        .host()
        .map(|host| host.to_string().to_ascii_lowercase())
        .unwrap_or_default();
    let port = url
        .port()
        .map(|port| port.integerValue().to_string())
        .unwrap_or_default();
    format!("{scheme}://{host}:{port}")
}

impl BrowserWindowController {
    /// Called whenever the blocking rules settle (loaded, compiled, failed,
    /// updated; `content_blocking::start`): gives every tab the lists of
    /// the categories now in use, loads the pages held back meanwhile
    /// unless a category they wait for is still being prepared, and
    /// refreshes every shield and Settings.
    pub fn protection_ready() {
        Self::apply_blocking_to_every_tab();
        if content_blocking::state() != content_blocking::ProtectionState::Starting {
            let held = HELD_LOADS.with_borrow_mut(std::mem::take);
            for (web_view, request) in held {
                unsafe { web_view.loadRequest(&request) };
            }
        }
        Self::library_did_change();
        crate::ui::settings_window::refresh_if_created();
    }

    /// Turns content blocking on or off everywhere (Settings, shield
    /// menu). Every open tab gets the new rules at once; pages held back
    /// while protection started are released.
    pub fn set_protection_enabled(enabled: bool) {
        content_blocking::set_enabled(enabled);
        Self::blocking_changed();
    }

    /// Turns one blocking category on or off (Settings > Privacy). Its
    /// lists are attached to or taken off every tab; a category used for
    /// the first time compiles first, while new page loads wait for it.
    pub fn set_blocking_category_enabled(category: content_blocking::Category, enabled: bool) {
        content_blocking::set_category_enabled(category, enabled);
        Self::blocking_changed();
    }

    /// After a switch changed: every tab gets the lists now in use, and
    /// held pages load at once unless a category is still being prepared
    /// (`protection_ready` follows when it is). When nothing is being
    /// prepared, that is all `protection_ready` does.
    fn blocking_changed() {
        if content_blocking::state() != content_blocking::ProtectionState::Starting {
            Self::protection_ready();
            return;
        }
        Self::apply_blocking_to_every_tab();
        Self::library_did_change();
    }

    /// Attaches the lists now in use to every tab's page, also the tabs
    /// waiting in workspaces that are not shown: they kept the old rules
    /// until their next navigation.
    ///
    /// A YouTube page whose "YouTube ads" script was attached or removed
    /// here is reloaded, after its lists changed: the script acts only on
    /// a new document, and a page left with the new lists but the old
    /// script state runs as "rules only", which can stall its video
    /// (review L1, ADR 0051). This happens when the category or the switch
    /// for all blocking changes, or when the category's lists become
    /// ready; only top-level YouTube pages are reloaded.
    fn apply_blocking_to_every_tab() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in &windows {
            for web_view in controller.every_web_view() {
                let change = controller.apply_blocking_for_shown_page(&web_view);
                if change == content_blocking::ScriptChange::Changed && shows_youtube(&web_view) {
                    unsafe { web_view.reload() };
                }
            }
        }
    }

    /// The address a tab is waiting to load while protection starts.
    pub(super) fn held_address(web_view: &WKWebView) -> Option<String> {
        HELD_LOADS.with_borrow(|held| {
            held.iter()
                .find(|(tab, _)| ptr::eq(&**tab, web_view))
                .and_then(|(_, request)| request.URL())
                .and_then(|url| url.absoluteString())
                .map(|address| address.to_string())
        })
    }

    /// A sidebar bookmark was clicked (its tag is the node's id): a
    /// bookmark opens in the selected tab, a folder shows its contents as
    /// a menu under the row.
    pub(super) fn open_sidebar_bookmark_node(&self, sender: &NSButton) {
        let id = sender.tag() as library::NodeId;
        let node = self
            .ivars()
            .sidebar_bookmarks
            .borrow()
            .iter()
            .find(|node| node.id == id)
            .cloned();
        let Some(node) = node else { return };
        match (&node.kind, &node.url) {
            (library::NodeKind::Bookmark, Some(url)) => self.load_in_selected_tab(url),
            _ => {
                let menu = crate::app::library_menus::menu_for_nodes(
                    &node.title,
                    &node.children,
                    self.mtm(),
                );
                let below_row = NSPoint::new(0.0, sender.bounds().size.height + 4.0);
                menu.popUpMenuPositioningItem_atLocation_inView(None, below_row, Some(sender));
            }
        }
    }

    /// Called after bookmarks or history change elsewhere (bookmarks page,
    /// Add Bookmark sheet) so every sidebar shows the new state.
    pub fn library_did_change() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            controller.ivars().bookmarks_stale.set(true);
            controller.schedule_refresh();
        }
    }

    /// Generated pages (reader, error) that just committed become active;
    /// any other commit means the tab moved on.
    pub(super) fn update_page_overrides_on_commit(
        &self,
        web_view: &WKWebView,
        committed: Option<&WKNavigation>,
    ) {
        let tab = page_key(web_view);
        // Whether a generated page's own navigation is the one that
        // committed.
        let is_committed = |pending: &Retained<WKNavigation>| {
            committed.is_some_and(|committed| ptr::eq(&**pending, committed))
        };
        self.ivars()
            .reader_pages
            .borrow_mut()
            .navigation_committed(tab, is_committed);
        self.ivars()
            .error_pages
            .borrow_mut()
            .navigation_committed(tab, is_committed);
        // A failed connection's certificates are kept only while the tab
        // explains that failure.
        if !self.ivars().error_pages.borrow().is_marked(tab) {
            self.ivars().failed_connections.borrow_mut().remove(&tab);
        }
    }

    // MARK: Loading and errors
    /// Shows an explanation page for a failed page load, unless the
    /// "failure" is a cancellation wong or the user caused.
    pub(super) fn show_failure(&self, web_view: &WKWebView, error: &NSError) {
        let domain = error.domain().to_string();
        let handling = error_page::classify(&domain, error.code());
        let error_page::FailureHandling::ShowPage(kind) = handling else {
            return;
        };
        let failing = error
            .userInfo()
            .objectForKey(&NSString::from_str("NSErrorFailingURLKey"))
            .and_then(|object| object.downcast::<NSURL>().ok());
        let Some(failing) = failing else {
            return;
        };
        let address = failing
            .absoluteString()
            .map(|address| address.to_string())
            .unwrap_or_default();
        let host = failing
            .host()
            .map(|host| host.to_string())
            .unwrap_or_else(|| address.clone());
        let detail = error.localizedDescription().to_string();
        // What the server presented, when a secure connection failed
        // (decision 57): the page says what is wrong with it and offers
        // the certificates. When the connection failed before any
        // certificate arrived (a network filter answering in the site's
        // place, decision 67(b)), the page says that instead and offers
        // nothing to show.
        let is_secure_failure = kind == error_page::FailureKind::InsecureConnection;
        let failed_connection = is_secure_failure
            .then(|| certificate_panel::ShownConnection::failed(&host, error))
            .flatten();
        let reasons = match &failed_connection {
            Some(connection) => connection.problem_sentences(),
            None if is_secure_failure => {
                vec![certificate_panel::ShownConnection::reason_without_certificate(error)]
            }
            None => Vec::new(),
        };
        let reload_keys = self.reload_keys();
        let html = error_page::render_with(
            kind,
            &address,
            &host,
            &detail,
            &error_page::PageContext {
                certificate: error_page::CertificateNotes {
                    reasons: &reasons,
                    offers_certificate: failed_connection.is_some(),
                },
                reload_keys: reload_keys.as_deref(),
            },
        );
        self.show_generated_error_page(web_view, &html, &failing);
        let tab = page_key(web_view);
        let mut failed_connections = self.ivars().failed_connections.borrow_mut();
        match failed_connection {
            Some(connection) => failed_connections.insert(tab, connection),
            None => failed_connections.remove(&tab),
        };
    }

    /// Loads an error page wong made into `web_view` and marks the tab:
    /// `original` is the address the page stands for.
    pub(super) fn show_generated_error_page(
        &self,
        web_view: &WKWebView,
        html: &str,
        original: &NSURL,
    ) {
        // WebKit asks the navigation policy about this load too, with the
        // address it stands for. That one question must not be taken for
        // a visit to the site (`is_generated_page_load`).
        self.ivars()
            .generated_page_loads
            .borrow_mut()
            .insert(page_key(web_view), web_origin_text(original));
        let navigation =
            unsafe { web_view.loadHTMLString_baseURL(&NSString::from_str(html), Some(original)) };
        self.ivars().error_pages.borrow_mut().mark_pending(
            page_key(web_view),
            original.retain(),
            navigation,
        );
    }

    /// The web content process of the page in `web_view` ended: it
    /// crashed, or the system stopped it. The tab used to be left to
    /// WebKit, which shows nothing. It now says what happened and offers
    /// Reload; wong does not load the page again by itself
    /// (`error_page::after_process_ended`).
    pub(super) fn page_process_ended(&self, web_view: &WKWebView) {
        let tab = page_key(web_view);
        // The page's frames went with the process, and what they said
        // about sound with them.
        self.ivars().tab_audio.borrow_mut().page_changed(tab);
        self.forget_readable(web_view);
        let page = unsafe { web_view.URL() };
        let shows_error_page = self.ivars().error_pages.borrow().is_marked(tab);
        let handling = error_page::after_process_ended(page.is_some(), shows_error_page);
        if let (error_page::ProcessEndHandling::ShowPage, Some(page)) = (handling, page) {
            let address = page
                .absoluteString()
                .map(|address| address.to_string())
                .unwrap_or_default();
            let name = if page.isFileURL() {
                address_input::display_form(&address)
            } else {
                page.host()
                    .map(|host| host.to_string())
                    .unwrap_or_else(|| address.clone())
            };
            let reload_keys = self.reload_keys();
            let html = error_page::render_with(
                error_page::FailureKind::PageStopped,
                &address,
                &name,
                "",
                &error_page::PageContext {
                    reload_keys: reload_keys.as_deref(),
                    ..error_page::PageContext::default()
                },
            );
            self.show_generated_error_page(web_view, &html, &page);
        }
        self.schedule_refresh();
    }

    /// The keys of View > Reload Page as its menu item shows them now
    /// ("⌘R"), for the keycap on an error page's retry button; `None`
    /// when the user took the command's shortcut away. Read from the menu
    /// bar, so a changed shortcut (decision 39) is the one the page shows.
    fn reload_keys(&self) -> Option<String> {
        crate::app::menu_shortcuts::entries(self.mtm())
            .into_iter()
            .find(|entry| entry.command == "reloadPage:")
            .and_then(|entry| entry.current)
            .map(|shortcut| shortcut.display())
    }

    /// Explains in `web_view` that the local `file` cannot be shown, with a
    /// button that opens it in its default app (decision 48).
    pub(super) fn show_unsupported_file(&self, web_view: &WKWebView, file: &NSURL) {
        let address = file
            .absoluteString()
            .map(|address| address.to_string())
            .unwrap_or_default();
        let name = address_input::display_form(&address);
        let html = error_page::render(
            error_page::FailureKind::UnsupportedFile,
            &address,
            &name,
            "",
        );
        self.show_generated_error_page(web_view, &html, file);
    }

    /// The "Open in Default App" button: hands the tab's local file to the
    /// app macOS uses for it. Only a file wong failed to show qualifies,
    /// and only a click on the link of the explanation page the tab
    /// itself shows: a page cannot send a tab to the action address to
    /// have a file opened in another app, and neither can a page in
    /// another tab.
    fn open_failed_file_in_default_app(&self, web_view: &WKWebView, action: &WKNavigationAction) {
        if !self.is_click_in_own_error_page(web_view, action) {
            return;
        }
        let file = self
            .ivars()
            .error_pages
            .borrow()
            .original(page_key(web_view));
        if let Some(file) = file.filter(|file| file.isFileURL()) {
            objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&file);
        }
    }

    /// A web view's progress or loading state changed. Background tabs are
    /// ignored (nothing shows their progress), and the toolbar buttons are
    /// redrawn only when the selected tab starts or stops loading; the
    /// loading bar follows every update.
    pub(super) fn progress_changed(&self, web_view: &WKWebView) {
        let is_selected = self
            .selected_web_view()
            .is_some_and(|selected| ptr::eq(&*selected, web_view));
        if !is_selected {
            return;
        }
        let loading = unsafe { web_view.isLoading() };
        if loading == self.ivars().controls_show_loading.get() {
            self.refresh_loading_bar();
        } else {
            self.refresh_loading_state();
        }
    }

    /// Moves the loading bar to the selected tab's progress.
    fn refresh_loading_bar(&self) {
        let selected = self.selected_web_view();
        let loading = selected
            .as_ref()
            .is_some_and(|web_view| unsafe { web_view.isLoading() });
        let progress = selected
            .as_ref()
            .map_or(0.0, |web_view| unsafe { web_view.estimatedProgress() });
        if let (Some((bar, width)), Some(container)) = (
            self.ivars().loading_bar.get(),
            self.ivars().page_container.get(),
        ) {
            bar.setHidden(!loading);
            // Never empty while loading, so the bar shows something at once.
            width.setConstant(container.bounds().size.width * progress.max(0.08));
        }
    }

    /// Shows the selected tab's loading state: the bar, the reload/stop
    /// button and the sidebar controls.
    pub(super) fn refresh_loading_state(&self) {
        let loading = self
            .selected_web_view()
            .is_some_and(|web_view| unsafe { web_view.isLoading() });
        self.ivars().controls_show_loading.set(loading);
        self.refresh_loading_bar();
        self.refresh_sidebar_controls();
        if let Some(item) = self.ivars().reload_item.borrow().as_ref() {
            // The item's view is wong's own icon button (`toolbar`).
            let (symbol, label, action) = reload_look(loading);
            let button = item
                .view()
                .and_then(|view| view.downcast::<NSButton>().ok());
            if let Some(button) = button {
                design::controls::set_symbol(&button, symbol, symbol_size::LARGE, text(label));
                unsafe { button.setAction(Some(action)) };
            }
        }
    }

    /// Switches to the tab already showing the internal page at `url`, or
    /// opens it in a new tab.
    pub(super) fn show_internal_page(&self, url: &str) {
        let page_host = NSURL::URLWithString(&NSString::from_str(url)).and_then(|url| url.host());
        let existing = self.ivars().tabs.borrow().position(|web_view| {
            unsafe { web_view.URL() }.is_some_and(|shown| {
                internal_pages::is_internal_url(&shown) && shown.host() == page_host
            })
        });
        match existing {
            Some(index) => {
                self.ivars().tabs.borrow_mut().select(index);
                self.show_selected_tab();
                if let Some(web_view) = self.selected_web_view() {
                    unsafe { web_view.reload() };
                }
            }
            None => self.open_new_tab(Some(url)),
        }
    }

    /// Whether the navigation WebKit asks about is the generated page
    /// `show_generated_error_page` just loaded into the tab, not a visit
    /// to the address it stands for. The mark is used up by the tab's
    /// next main-frame question whatever it is about, so it lets exactly
    /// one load through, and only one wong started itself: a navigation
    /// that slips in between is asked about after the generated page was
    /// sent to WebKit, which has replaced it by then.
    fn is_generated_page_load(&self, web_view: &WKWebView, destination: &NSURL) -> bool {
        let expected = self
            .ivars()
            .generated_page_loads
            .borrow_mut()
            .remove(&page_key(web_view));
        expected.is_some_and(|expected| expected == web_origin_text(destination))
    }

    /// Runs `body` with the plain http hosts allowed in this window's
    /// browsing mode: one list for all standard windows, one of its own
    /// for each private window (decision 57).
    fn with_http_hosts<Answer>(&self, body: impl FnOnce(&mut SessionHosts) -> Answer) -> Answer {
        match self.ivars().mode {
            BrowsingMode::Private => body(&mut self.ivars().private_http_hosts.borrow_mut()),
            BrowsingMode::Standard => STANDARD_HTTP_HOSTS.with_borrow_mut(body),
        }
    }

    /// wong's https-only rule for a navigation of `web_view`'s own page
    /// (`model::https_only`). The tab's data store matters: overlay
    /// network hosts open over http in a store with a proxy (decision
    /// 60c).
    pub(super) fn http_verdict(&self, web_view: &WKWebView, destination: &NSURL) -> HttpVerdict {
        let scheme = destination
            .scheme()
            .map(|scheme| scheme.to_string())
            .unwrap_or_default();
        let host = destination.host().map(|host| host.to_string());
        // Only plain http is this rule's business; the store is looked
        // up for it alone, not for every https page.
        let proxy = if scheme.eq_ignore_ascii_case("http") {
            store_proxy(web_view)
        } else {
            None
        };
        self.with_http_hosts(|allowed| {
            https_only::decide(&scheme, host.as_deref(), true, allowed, proxy.as_ref())
        })
    }

    /// Explains in `web_view` that `refused` was not opened because it is
    /// plain http, with "Open Anyway". Nothing was sent to the site.
    fn show_http_refusal(&self, web_view: &WKWebView, refused: &NSURL) {
        let address = absolute_address(refused);
        let host = refused
            .host()
            .map(|host| host.to_string())
            .unwrap_or_else(|| address.clone());
        let html = error_page::render(
            error_page::FailureKind::NoSecureConnectionOffered,
            &address,
            &host,
            "",
        );
        self.show_generated_error_page(web_view, &html, refused);
        self.schedule_refresh();
    }

    /// Whether `action` is a click on a link of the error page that
    /// `web_view` itself shows: the only way the action links of wong's
    /// error pages are answered.
    fn is_click_in_own_error_page(
        &self,
        web_view: &WKWebView,
        action: &WKNavigationAction,
    ) -> bool {
        let is_link_click = unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
        let is_from_this_tab = unsafe { action.sourceFrame() }
            .and_then(|frame| unsafe { frame.webView() })
            .is_some_and(|source| ptr::eq(&*source, web_view));
        is_link_click
            && is_from_this_tab
            && self
                .ivars()
                .error_pages
                .borrow()
                .is_active(page_key(web_view))
    }

    /// The "Open Anyway" button: allows the refused site's host over
    /// plain http for the rest of the session (this window's, when it is
    /// private) and loads the address. It only counts as a click on a
    /// link of the explanation page the tab itself shows: a website
    /// cannot send a tab there, and neither can a page in another tab.
    fn open_refused_site_anyway(&self, web_view: &WKWebView, action: &WKNavigationAction) {
        let clicked_here = self.is_click_in_own_error_page(web_view, action);
        let refused = self
            .ivars()
            .error_pages
            .borrow()
            .original(page_key(web_view))
            // Only the explanation page stands for an address the rule
            // refuses; every other error page is about a load that was
            // let through.
            .filter(|refused| self.http_verdict(web_view, refused) == HttpVerdict::Refuse);
        let (true, Some(refused)) = (clicked_here, refused) else {
            return;
        };
        if let Some(host) = refused.host() {
            self.with_http_hosts(|allowed| allowed.allow(&host.to_string()));
        }
        load_url(web_view, &refused);
    }

    /// Records a navigation WebKit asked about, and what wong answered,
    /// in the crash journal: the host and whether it is the main frame,
    /// never the address (decision 71).
    pub(super) fn note_navigation_action(
        &self,
        action: &WKNavigationAction,
        policy: WKNavigationActionPolicy,
    ) {
        let destination = unsafe { action.request() }.URL();
        let frame = match unsafe { action.targetFrame() } {
            Some(frame) if unsafe { frame.isMainFrame() } => "main frame",
            Some(_) => "subframe",
            None => "new window",
        };
        let answer = if policy == WKNavigationActionPolicy::Allow {
            "allowed"
        } else if policy == WKNavigationActionPolicy::Download {
            "download"
        } else {
            "cancelled"
        };
        crate::services::crash_journal::note(format!(
            "navigation started: {} ({frame}, {answer})",
            crate::services::crash_journal::site_of_url(destination.as_deref(), self.is_private())
        ));
    }

    /// Navigation policy for every request a tab makes:
    /// - refuses plain http pages on hosts that are not allowed;
    /// - attaches or drops the blocking rules for the destination site;
    /// - keeps websites from opening `wong://` pages;
    /// - sends ⌘-click and middle-click to a background tab, also when
    ///   the page's script follows the click itself.
    pub(super) fn decide_navigation(
        &self,
        web_view: &WKWebView,
        action: &WKNavigationAction,
    ) -> WKNavigationActionPolicy {
        let request = unsafe { action.request() };
        let destination = request.URL();

        // The "can't show this file" page's button (decision 48). It is
        // checked before the internal page rule because that page has the
        // file's address, not a wong:// one.
        if destination
            .as_deref()
            .is_some_and(internal_pages::is_open_in_default_app)
        {
            self.open_failed_file_in_default_app(web_view, action);
            return WKNavigationActionPolicy::Cancel;
        }

        // The "Open Anyway" button of the plain http explanation; like
        // the button above it lives on a page with the site's address.
        if destination
            .as_deref()
            .is_some_and(internal_pages::is_open_anyway)
        {
            self.open_refused_site_anyway(web_view, action);
            return WKNavigationActionPolicy::Cancel;
        }

        // "Show Certificate" on the "Can't connect securely" page.
        if destination
            .as_deref()
            .is_some_and(internal_pages::is_show_certificate)
        {
            if self.is_click_in_own_error_page(web_view, action) {
                self.show_certificate_panel();
            }
            return WKNavigationActionPolicy::Cancel;
        }

        if destination
            .as_deref()
            .is_some_and(internal_pages::is_internal_url)
            && !self.may_open_internal_page(web_view, action)
        {
            return WKNavigationActionPolicy::Cancel;
        }
        // The new tab page's search field (decision 43): focus the real one.
        if destination
            .as_deref()
            .is_some_and(internal_pages::is_focus_address)
        {
            self.focus_address();
            return WKNavigationActionPolicy::Cancel;
        }
        // The empty new tab page's Import Bookmarks… (decision 45); the page
        // shows the new favourites afterwards.
        if destination
            .as_deref()
            .is_some_and(internal_pages::is_import_bookmarks)
        {
            crate::ui::dialogs::library_dialogs::run_import_bookmarks(self.mtm());
            unsafe { web_view.reload() };
            return WKNavigationActionPolicy::Cancel;
        }

        // wong's own https-only rule (decision 57), before anything is
        // sent and before any of the ways a link can open below: a
        // background tab and a preview load in web views that ask here
        // again, and a download over plain http is refused like a page.
        // Asked once: the expectation is used up by asking. Also decides,
        // below, that the page gets no YouTube script (review L2).
        let generated_page_load = is_main_frame_navigation(action)
            && destination
                .as_deref()
                .is_some_and(|destination| self.is_generated_page_load(web_view, destination));
        if let Some(destination) = destination.as_deref()
            && is_main_frame_navigation(action)
            && !generated_page_load
            && self.http_verdict(web_view, destination) == HttpVerdict::Refuse
        {
            self.show_http_refusal(web_view, destination);
            return WKNavigationActionPolicy::Cancel;
        }

        let is_web_page = destination
            .as_ref()
            .and_then(|url| url.scheme())
            .is_some_and(|scheme| {
                matches!(
                    scheme.to_string().to_ascii_lowercase().as_str(),
                    "http" | "https"
                )
            });
        if is_web_page
            && is_main_frame_navigation(action)
            && content_blocking::state() == content_blocking::ProtectionState::Starting
        {
            // Hold the page until blocking is ready instead of loading it
            // unprotected.
            HELD_LOADS.with_borrow_mut(|held| {
                held.retain(|(tab, _)| !ptr::eq(&**tab, web_view));
                held.push((web_view.retain(), request.clone()));
            });
            self.schedule_refresh();
            return WKNavigationActionPolicy::Cancel;
        }

        if unsafe { action.shouldPerformDownload() } {
            return WKNavigationActionPolicy::Download;
        }

        if opens_glance(action) {
            self.open_glance(&request);
            return WKNavigationActionPolicy::Cancel;
        }

        // Asked before the ⌘-click test so that a link's own ⌘-click
        // uses the remembered click up as well.
        let script_follows_click =
            is_web_page && self.script_follows_modified_click(web_view, action);
        if opens_in_background_tab(action) || script_follows_click {
            let tab = self.make_tab(None);
            load_request(&tab, &request);
            self.ivars()
                .tabs
                .borrow_mut()
                .insert_after_selected(tab.clone(), false);
            self.report_tab_opened(&tab);
            self.schedule_refresh();
            return WKNavigationActionPolicy::Cancel;
        }

        if is_main_frame_navigation(action) {
            // Before the page starts loading, and only now that the
            // page really loads in this tab. Done before the three
            // returns above, a ⌘-click, a previewed link or a download
            // switched the rules of the page that stays to the other
            // site's setting (ADR 0035, F05).
            let controller = unsafe { web_view.configuration().userContentController() };
            let source = if generated_page_load {
                content_blocking::PageSource::Generated
            } else {
                content_blocking::PageSource::Site
            };
            // The page that loads now gets the new state; nothing to reload.
            let _ =
                content_blocking::configure_for_page(&controller, destination.as_deref(), source);
            // Whether the site's scripts may open windows by themselves
            // (decision 57), likewise before its page loads.
            self.apply_window_rule(web_view, destination.as_deref());
            // A page that answers a submitted form is not loaded again
            // by wong itself (`match_sound_rule`).
            let mut posted_pages = self.ivars().posted_pages.borrow_mut();
            if is_plain_get(&request) {
                posted_pages.remove(&page_key(web_view));
            } else {
                posted_pages.insert(page_key(web_view));
            }
        }
        WKNavigationActionPolicy::Allow
    }

    /// Whether `action` is the page's script answering a ⌘-click or
    /// middle-click on it just now (`location.href = …` in a click
    /// handler), which WebKit reports without the modifier
    /// (`model::modified_click`). Only top-level loads ask, so a frame
    /// the page loads meanwhile does not use the click up; a form the
    /// script submits stays in the tab.
    fn script_follows_modified_click(
        &self,
        web_view: &WKWebView,
        action: &WKNavigationAction,
    ) -> bool {
        let top_level =
            unsafe { action.targetFrame() }.is_none_or(|frame| unsafe { frame.isMainFrame() });
        if !top_level {
            return false;
        }
        let clicked = modified_clicks::take_recent(web_view);
        let is_script = unsafe { action.navigationType() } == WKNavigationType::Other;
        let request = unsafe { action.request() };
        clicked && is_script && is_plain_get(&request)
    }

    /// Internal pages open when wong asked for them, when moving through
    /// history, or from another internal page; never from a website.
    pub(super) fn may_open_internal_page(
        &self,
        web_view: &WKWebView,
        action: &WKNavigationAction,
    ) -> bool {
        // The trust wong set is for this tab and this address only.
        let destination = unsafe { action.request() }.URL();
        let started_by_wong = destination.as_deref().is_some_and(|destination| {
            self.ivars()
                .trusted_internal_loads
                .borrow_mut()
                .allow_once(page_key(web_view), &absolute_address(destination))
        });
        if started_by_wong {
            return true;
        }
        let navigation_type = unsafe { action.navigationType() };
        if navigation_type == WKNavigationType::BackForward
            || navigation_type == WKNavigationType::Reload
        {
            return true;
        }
        unsafe { action.sourceFrame() }
            .and_then(|frame| unsafe { frame.request() }.URL())
            .is_some_and(|source| internal_pages::is_internal_url(&source))
    }

    // MARK: History
    /// Whether `web_view` shows a page wong generated with the site's
    /// address as its base (`page_overrides`): the reader view or an
    /// error page.
    pub(super) fn shows_generated_page(&self, web_view: &WKWebView) -> bool {
        self.shows_reader(web_view)
            || self
                .ivars()
                .error_pages
                .borrow()
                .is_active(page_key(web_view))
    }

    /// Adds a finished page load to the history. Private windows and wong's
    /// own pages are never recorded.
    pub(super) fn record_visit(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Private || self.shows_generated_page(web_view) {
            return;
        }
        let Some(url) = web_page_url(web_view) else {
            return;
        };
        let title = unsafe { web_view.title() }
            .map(|title| title.to_string())
            .unwrap_or_default();
        library::with_library(|library| library.record_visit(&url, &title, library::now()));
    }

    /// Keeps the latest visit's title current when a page changes it.
    /// The title is written once it has stayed the same for a moment
    /// (`model::pending_titles`), not at every change.
    ///
    /// A page wong generated in the tab (the reader view, an error page)
    /// has the site's address but a title of its own ("Can't find this
    /// site"); it is not the site's title and is never written, just as
    /// such a page is never recorded as a visit.
    pub(super) fn record_title(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Private || self.shows_generated_page(web_view) {
            return;
        }
        let (Some(url), Some(title)) = (web_page_url(web_view), unsafe { web_view.title() }) else {
            return;
        };
        let title = title.to_string();
        if title.trim().is_empty() {
            return;
        }
        PENDING_TITLES.with_borrow_mut(|titles| titles.note(&url, &title, Instant::now()));
        start_title_writes();
    }

    /// Shows the "getting protection ready" note while the selected tab's
    /// page is held back.
    pub(super) fn refresh_waiting_view(&self) {
        let Some(waiting) = self.ivars().waiting_view.get() else {
            return;
        };
        let waiting_for_protection = self
            .selected_web_view()
            .is_some_and(|web_view| Self::held_address(&web_view).is_some());
        waiting.update_texts();
        waiting.set_visible(waiting_for_protection);
    }
}

/// Whether `request` is a plain GET (or names no method), as opposed to
/// a submitted form, which must not be sent again behind the user's back.
fn is_plain_get(request: &NSURLRequest) -> bool {
    request
        .HTTPMethod()
        .is_none_or(|method| method.to_string().eq_ignore_ascii_case("GET"))
}

/// The proxy of the data store `web_view` uses (decision 60a), if it has
/// one. Private windows' stores never do.
pub(super) fn store_proxy(web_view: &WKWebView) -> Option<crate::model::proxies::Proxy> {
    let store = unsafe { web_view.configuration().websiteDataStore() };
    crate::services::proxy_configuration::proxy_of(&store)
}
