//! What the window does when its web views report: the navigation
//! delegate's decisions and milestones, and the observed properties
//! (`OBSERVED_KEY_PATHS`). The Objective-C methods in `mod.rs` call these.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    /// Decides how a navigation goes (`decide_navigation`), applies the
    /// page's script rule to `preferences` and, for a download, asks the site's
    /// permission before answering `decision_handler`.
    pub(super) fn answer_navigation_action(
        &self,
        web_view: &WKWebView,
        action: &WKNavigationAction,
        preferences: &objc2_web_kit::WKWebpagePreferences,
        decision_handler: &DynBlock<
            dyn Fn(WKNavigationActionPolicy, ptr::NonNull<objc2_web_kit::WKWebpagePreferences>),
        >,
    ) {
        let policy = self.decide_navigation(web_view, action);
        self.note_navigation_action(action, policy);
        // Which page asked, for auto-fill's rules (`password_fill`).
        self.note_password_navigation(web_view, action, policy);
        self.apply_script_rule(action, preferences);
        if policy != WKNavigationActionPolicy::Download {
            return decision_handler.call((policy, ptr::NonNull::from(preferences)));
        }
        // The site must be allowed to download first (decision 53b).
        let decision_handler = decision_handler.copy();
        let preferences = preferences.retain();
        let file = unsafe { action.request() }.URL();
        self.ask_before_download(web_view, file.as_deref(), move |allowed| {
            let policy = if allowed {
                WKNavigationActionPolicy::Download
            } else {
                WKNavigationActionPolicy::Cancel
            };
            decision_handler.call((policy, ptr::NonNull::from(&*preferences)));
        });
    }

    /// The main frame committed a new page: forgets what the window kept
    /// about the old one and gives the new one its zoom, font size, Boosts
    /// and sound rule.
    pub(super) fn main_frame_committed(
        &self,
        web_view: &WKWebView,
        navigation: Option<&WKNavigation>,
    ) {
        self.update_page_overrides_on_commit(web_view, navigation);
        self.password_navigation_committed(web_view);
        // Whatever committed, no generated page is on its way any more.
        self.ivars()
            .generated_page_loads
            .borrow_mut()
            .remove(&page_key(web_view));
        // The page with the password field is gone. Cleared only when
        // the next page finished, the red badge stayed on that page
        // while it loaded.
        self.ivars()
            .password_pages
            .borrow_mut()
            .remove(&page_key(web_view));
        self.ivars()
            .tab_audio
            .borrow_mut()
            .page_changed(page_key(web_view));
        self.report_tab_changed(web_view);
        self.apply_saved_zoom(web_view);
        self.apply_minimum_font_size(web_view);
        self.forget_readable(web_view);
        // A new page starts at its top.
        self.ivars()
            .scrolled_pages
            .borrow_mut()
            .remove(&page_key(web_view));
        self.refresh_scroll_edge();
        // Boosts and Zaps as they are now (`site_style_views`).
        self.restyle_page(web_view);
        // A site with its own autoplay rule gets a web view made for it.
        self.match_sound_rule(web_view);
        self.schedule_refresh();
    }

    /// Shows a response, explains a local file the tab cannot show, or turns
    /// the response into a download once the site may download.
    pub(super) fn answer_navigation_response(
        &self,
        web_view: &WKWebView,
        response: &WKNavigationResponse,
        decision_handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
    ) {
        crate::services::crash_journal::note(format!(
            "navigation response: {} ({})",
            crate::services::crash_journal::site_of_url(
                url_response_of(response)
                    .and_then(|answer| answer.URL())
                    .as_deref(),
                self.is_private()
            ),
            if unsafe { response.isForMainFrame() } {
                "main frame"
            } else {
                "subframe"
            }
        ));
        // A local file WebKit cannot show is not copied into Downloads
        // as a web download would be; the tab explains it instead.
        // Without a response there is nothing to decide on; WebKit's
        // own handling goes on (see `url_response_of`).
        let Some(url_response) = url_response_of(response) else {
            return decision_handler.call((WKNavigationResponsePolicy::Allow,));
        };
        let local_file = url_response.URL().filter(|url| url.isFileURL());
        let shown = unsafe { response.canShowMIMEType() }
            && !url_response
                .MIMEType()
                .is_some_and(|mime| local_files::is_unplayable_media(&mime.to_string()));
        if let (Some(file), false) = (local_file, shown) {
            decision_handler.call((WKNavigationResponsePolicy::Cancel,));
            self.show_unsupported_file(web_view, &file);
            return;
        }
        if !should_download(response, &url_response) {
            return decision_handler.call((WKNavigationResponsePolicy::Allow,));
        }
        // The site must be allowed to download first (decision 53b).
        let decision_handler = decision_handler.copy();
        let file = url_response.URL();
        self.ask_before_download(web_view, file.as_deref(), move |allowed| {
            decision_handler.call((if allowed {
                WKNavigationResponsePolicy::Download
            } else {
                WKNavigationResponsePolicy::Cancel
            },));
        });
    }

    /// A page could not be reached: notes it in the crash journal, gives the
    /// shown page its blocking rules back and shows the error page.
    pub(super) fn navigation_failed(&self, web_view: &WKWebView, error: &NSError) {
        crate::services::crash_journal::note(format!(
            "navigation failed: {} (main frame, {} {})",
            crate::services::crash_journal::site_of_url(
                unsafe { web_view.URL() }.as_deref(),
                self.is_private()
            ),
            error.domain(),
            error.code()
        ));
        // The rules were set for the page that did not come; the one
        // still shown gets its own back (ADR 0035, F05).
        // An error page follows at once and is configured itself.
        let _ = self.apply_blocking_for_shown_page(web_view);
        self.show_failure(web_view, error);
        self.schedule_refresh();
    }

    /// The main frame finished loading: records the visit and looks at the
    /// page (password field, site icon, reader, Boosts).
    pub(super) fn navigation_finished(&self, web_view: &WKWebView) {
        crate::services::crash_journal::note(format!(
            "navigation finished: {} (main frame)",
            crate::services::crash_journal::site_of_url(
                unsafe { web_view.URL() }.as_deref(),
                self.is_private()
            )
        ));
        self.record_visit(web_view);
        self.check_insecure_password_field(web_view);
        self.load_site_icon(web_view);
        self.check_readable(web_view);
        self.restyle_page(web_view);
        self.report_tab_changed(web_view);
        self.schedule_refresh();
    }

    /// One of `OBSERVED_KEY_PATHS` changed on `object`, a web view: progress
    /// goes to the loading bar, a title to the history, and the window is
    /// refreshed, later for a background tab's title.
    pub(super) fn observed_value_changed(
        &self,
        key_path: Option<&NSString>,
        object: Option<&AnyObject>,
    ) {
        let key_path = key_path
            .map(|key_path| key_path.to_string())
            .unwrap_or_default();
        if key_path == "estimatedProgress" || key_path == "loading" {
            // Many times a second while pages load; only the selected
            // tab's bar and buttons show it (see `progress_changed`).
            if let Some(web_view) = object.and_then(|object| object.downcast_ref::<WKWebView>()) {
                self.progress_changed(web_view);
            }
            return;
        }
        let web_view = object.and_then(|object| object.downcast_ref::<WKWebView>());
        let is_title = key_path == "title";
        if let (true, Some(web_view)) = (is_title, web_view) {
            self.record_title(web_view);
        }
        // Tabs waiting in another workspace are not on screen; their
        // changes show when that workspace is shown again.
        let is_listed = web_view.is_none_or(|web_view| self.index_of_web_view(web_view).is_some());
        if !is_listed {
            return;
        }
        // A background tab's new title can wait a moment: a page
        // that keeps changing its title then costs a few refreshes
        // a second, not one per change (ADR 0035, F17). The shown
        // tab's title is also the window's and shows at once.
        let in_background = web_view.is_some_and(|web_view| !self.is_selected_web_view(web_view));
        if is_title && in_background {
            self.schedule_refresh_soon();
        } else {
            self.schedule_refresh();
        }
    }
}
