//! Page zoom: changing it and restoring a site's saved zoom.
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
        unsafe { web_view.setPageZoom(level) };
        if self.ivars().mode == BrowsingMode::Standard
            && let Some(site) = site_of(&web_view)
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
}
