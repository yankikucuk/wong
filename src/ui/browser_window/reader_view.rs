//! Switching the reader view on and off and keeping its controls current.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    // MARK: Reader
    /// Whether the tab `web_view` shows the reader view now.
    pub(super) fn shows_reader(&self, web_view: &WKWebView) -> bool {
        self.ivars()
            .reader_pages
            .borrow()
            .is_active(page_key(web_view))
    }

    /// View > Show Reader and the reader button: shows the selected
    /// tab's page in the reader view, or goes back to the page. The tab is
    /// marked once the reader page is on its way (`page_overrides`); a
    /// page without an article beeps.
    pub(super) fn toggle_reader_for_selected_tab(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let original = self
            .ivars()
            .reader_pages
            .borrow_mut()
            .take_active(page_key(&web_view));
        if let Some(original) = original {
            reader::hide(&web_view, &original);
            return;
        }
        let Some(original) = (unsafe { web_view.URL() }) else {
            return;
        };
        let controller = self.retain();
        let target = web_view.clone();
        let expecting = self.retain();
        let expected_tab = web_view.clone();
        let expected_origin = super::navigation::web_origin_text(&original);
        reader::show(
            &web_view,
            self.mtm(),
            // The reader page is wong's own HTML on the site's address: its
            // navigation question is recognised as a generated load, so it
            // is not recorded or refused, and gets no YouTube script
            // (review L2).
            move || {
                expecting
                    .ivars()
                    .generated_page_loads
                    .borrow_mut()
                    .insert(page_key(&expected_tab), expected_origin.clone());
            },
            move |navigation| {
                controller.ivars().reader_pages.borrow_mut().mark_pending(
                    page_key(&target),
                    original.clone(),
                    navigation,
                );
            },
            || NSBeep(),
        );
    }

    /// "Show Reader" turns into "Hide Reader" while the tab shows it.
    pub(super) fn update_reader_menu_title(&self, item: &NSMenuItem) {
        if item.action() != Some(sel!(toggleReader:)) {
            return;
        }
        let showing = self
            .selected_web_view()
            .is_some_and(|web_view| self.shows_reader(&web_view));
        let title = if showing {
            Text::MenuHideReader
        } else {
            Text::MenuShowReader
        };
        item.setTitle(&NSString::from_str(text(title)));
    }

    /// Filled page symbol and "Hide Reader" while the selected tab shows
    /// the reader view; outline and "Show Reader" otherwise.
    pub(super) fn refresh_reader_item(&self) {
        let Some(item) = self.ivars().reader_item.borrow().clone() else {
            return;
        };
        let (symbol, tip) = reader_look(self.selected_shows_reader());
        item.setHidden(!self.offers_reader());
        let tip = NSString::from_str(text(tip));
        item.setToolTip(Some(&tip));
        item.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(symbol),
                Some(&tip),
            )
            .as_deref(),
        );
    }

    /// Whether the selected tab shows the reader view.
    pub(super) fn selected_shows_reader(&self) -> bool {
        self.selected_web_view()
            .is_some_and(|web_view| self.shows_reader(&web_view))
    }
}
