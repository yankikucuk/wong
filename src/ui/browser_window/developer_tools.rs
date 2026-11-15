//! The Developer switch and View Page Source (project decision 57, ADR
//! 0036 "Developer tools and View Source").
//!
//! **Inspectable pages.** With Settings > General > Developer on, the
//! web views of standard windows are inspectable
//! (`WKWebView.isInspectable`): Safari's Web Inspector can attach to
//! them from Safari's Develop menu. WebKit's public interface has no way
//! for an app to open an inspector itself, so wong has no inspector
//! window and no menu item that would pretend to open one. Private
//! windows are never inspectable (`model::developer_tools`).
//!
//! **View Page Source** needs no switch. The document the tab shows is
//! turned into text by a script in a content world of wong's
//! (`model::page_source`), kept in memory for a new tab and shown there
//! by `wong://source/`. No request is made for it.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;
use crate::model::developer_tools::pages_are_inspectable;
use crate::model::page_source::{self, PageSource};

impl BrowserWindowController {
    // MARK: Inspectable pages
    /// Makes `web_view` inspectable or not, as the Developer switch and
    /// this window's mode say. Called for every new web view.
    pub(super) fn apply_inspectability(&self, web_view: &WKWebView) {
        let inspectable = pages_are_inspectable(settings::developer_tools(), self.is_private());
        unsafe { web_view.setInspectable(inspectable) };
    }

    /// Settings > General > Developer changed: every tab of every window
    /// follows at once, also those of workspaces that are not shown and
    /// a link preview.
    pub fn developer_tools_changed() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in &windows {
            for web_view in controller.every_web_view() {
                controller.apply_inspectability(&web_view);
            }
            let preview = controller
                .ivars()
                .glance
                .borrow()
                .as_ref()
                .map(|glance| glance.web_view.clone());
            if let Some(preview) = preview {
                controller.apply_inspectability(&preview);
            }
        }
    }

    // MARK: View Page Source
    /// Whether the source of the page `web_view` shows can be shown
    /// (`page_source::can_view_source`).
    pub(super) fn can_view_source(&self, web_view: &WKWebView) -> bool {
        let scheme = unsafe { web_view.URL() }
            .and_then(|url| url.scheme())
            .map(|scheme| scheme.to_string());
        let tab = page_key(web_view);
        let is_generated_page = self.ivars().error_pages.borrow().is_marked(tab)
            || self.ivars().reader_pages.borrow().is_marked(tab);
        page_source::can_view_source(scheme.as_deref(), is_generated_page)
    }

    /// View > View Page Source and the context menu's item: reads the
    /// document `web_view` shows as text and opens it in a new tab next
    /// to that page. The text comes from the loaded document, through a
    /// script the page cannot see; nothing is fetched.
    pub(super) fn view_page_source(&self, web_view: &WKWebView) {
        if !self.can_view_source(web_view) {
            return;
        }
        let Some(address) = unsafe { web_view.URL() }.map(|url| absolute_address(&url)) else {
            return;
        };
        let controller = self.retain();
        let read = block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit passes the script's value, or null with an
            // error (the page went away, or it is not a document).
            let text = unsafe { result.as_ref() }
                .and_then(|value| value.downcast_ref::<NSString>())
                .map(|text| text.to_string());
            if let Some(text) = text {
                controller.open_source_tab(PageSource {
                    address: address.clone(),
                    text,
                });
            }
        });
        let world = unsafe { objc2_web_kit::WKContentWorld::defaultClientWorld(self.mtm()) };
        unsafe {
            web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(page_source::SERIALIZE_DOCUMENT_SCRIPT),
                None,
                &world,
                Some(&read),
            );
        }
    }

    /// Opens a tab right after the selected one that shows `source`.
    /// The source is kept in memory for that tab only; the tab's address
    /// is `wong://source/`, which is never recorded in the history or
    /// saved with the session.
    fn open_source_tab(&self, source: PageSource) {
        let address = if self.is_private() {
            internal_pages::PRIVATE_SOURCE_URL
        } else {
            internal_pages::SOURCE_URL
        };
        let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) else {
            return;
        };
        let tab = self.make_tab(None);
        internal_pages::keep_page_source(&tab, source);
        self.ivars()
            .tabs
            .borrow_mut()
            .insert_after_selected(tab.clone(), true);
        self.report_tab_opened(&tab);
        // wong itself opens its own page here.
        self.load_on_wongs_behalf(&tab, &url);
        self.show_selected_tab();
    }
}
