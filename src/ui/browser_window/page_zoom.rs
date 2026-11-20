//! Page zoom: changing it and restoring a site's saved zoom; and the
//! minimum font size for web pages (decision 57).
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    // MARK: Zoom
    /// Applies `step` to the selected tab's zoom and remembers the result
    /// for its site (standard windows only).
    pub(super) fn change_zoom(&self, step: impl Fn(f64) -> f64) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let level = step(unsafe { web_view.pageZoom() });
        self.set_and_remember_zoom(&web_view, level);
    }

    /// `tabs.setZoom`: the level is kept in wong's range and, in a
    /// standard window, remembered for the site, as Chrome's default
    /// ("automatic", per origin) zoom is.
    pub fn set_zoom_for_extension(&self, web_view: &WKWebView, level: f64) {
        self.set_and_remember_zoom(web_view, zoom::sanitize(level));
    }

    /// Zooms `web_view` to `level` and, in a standard window, saves it
    /// for the page's site; a private window leaves no trace of the
    /// sites it zoomed.
    fn set_and_remember_zoom(&self, web_view: &WKWebView, level: f64) {
        unsafe { web_view.setPageZoom(level) };
        if self.ivars().mode == BrowsingMode::Standard
            && let Some(site) = site_of(web_view)
        {
            settings::set_page_zoom(&site, level);
        }
    }

    /// Restores the saved zoom when a tab arrives on a site.
    pub(super) fn apply_saved_zoom(&self, web_view: &WKWebView) {
        let level = site_of(web_view)
            .and_then(|site| settings::page_zoom(&site))
            .map_or(zoom::ACTUAL_SIZE, zoom::sanitize);
        if (unsafe { web_view.pageZoom() } - level).abs() > f64::EPSILON {
            unsafe { web_view.setPageZoom(level) };
        }
    }

    // MARK: Minimum font size
    /// Gives `web_view` the minimum font size from Settings for the page
    /// it shows. wong's own pages (the new tab page, history, bookmarks)
    /// are laid out for their own sizes and get no minimum. Called when
    /// a page commits, because the setting belongs to the web view while
    /// the exception belongs to the page.
    pub(super) fn apply_minimum_font_size(&self, web_view: &WKWebView) {
        let shows_own_page =
            unsafe { web_view.URL() }.is_some_and(|page| internal_pages::is_internal_url(&page));
        let points = if shows_own_page {
            crate::model::minimum_font_size::MinimumFontSize::Off.points()
        } else {
            settings::minimum_font_size().points()
        };
        unsafe {
            web_view
                .configuration()
                .preferences()
                .setMinimumFontSize(points);
        }
    }

    /// Settings > Websites > Minimum font size changed: every tab of
    /// every window follows at once, also those of workspaces that are
    /// not shown.
    pub fn minimum_font_size_changed() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in &windows {
            for web_view in controller.every_web_view() {
                controller.apply_minimum_font_size(&web_view);
            }
        }
    }
}
