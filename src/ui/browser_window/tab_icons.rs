//! Site icons for tabs: choosing, loading and caching them.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    // MARK: Site icons
    pub(super) fn site_icon(&self, host: &str) -> Option<Retained<NSImage>> {
        self.ivars()
            .site_icons
            .borrow()
            .get(host)
            .cloned()
            .flatten()
    }

    /// The icon of a bookmark's site, when this window has loaded it
    /// (icons are kept in memory only; the cache on disk is a later step).
    pub(super) fn bookmark_icon(&self, node: &library::BookmarkNode) -> Option<Retained<NSImage>> {
        self.icon_for_address(node.url.as_deref()?)
    }

    /// The icon of the site `address` is on, when this window has it.
    pub(super) fn icon_for_address(&self, address: &str) -> Option<Retained<NSImage>> {
        let host = NSURL::URLWithString(&NSString::from_str(address))?.host()?;
        self.site_icon(&host.to_string())
    }

    /// Loads the icon of the page in `web_view` once per host: asks the page
    /// which icons it declares, picks one on the same site and loads that
    /// file through the page's own web view (see `site_icons`).
    pub(super) fn load_site_icon(&self, web_view: &WKWebView) {
        let Some(url) = web_page_url(web_view) else {
            return;
        };
        let Some(host) = NSURL::URLWithString(&NSString::from_str(&url))
            .and_then(|url| url.host())
            .map(|host| host.to_string())
        else {
            return;
        };
        {
            let mut icons = self.ivars().site_icons.borrow_mut();
            if icons.contains_key(&host) {
                return;
            }
            // Marks the host as tried, so later loads do not ask again.
            icons.insert(host.clone(), None);
        }
        let controller = self.retain();
        let page = web_view.retain();
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let declared = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .and_then(|json| serde_json::from_str(&json.to_string()).ok());
                let chosen = declared
                    .as_ref()
                    .and_then(|declared| site_icons::choose_icon(&host, declared));
                if let Some(icon_url) = chosen {
                    controller.load_icon_file(&page, &host, &icon_url);
                }
            });
        let world = unsafe { objc2_web_kit::WKContentWorld::defaultClientWorld(self.mtm()) };
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(site_icons::DECLARED_ICONS_SCRIPT),
                None,
                None,
                &world,
                Some(&completion),
            );
        }
    }

    /// Second step of `load_site_icon`: fetches `icon_url` inside the page
    /// and keeps the image for `host`.
    pub(super) fn load_icon_file(&self, web_view: &WKWebView, host: &str, icon_url: &str) {
        let controller = self.retain();
        let host = host.to_string();
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let bytes = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .and_then(|base64| site_icons::decode_base64(&base64.to_string()))
                    .filter(|bytes| bytes.len() <= site_icons::MAXIMUM_ICON_BYTES)
                    .filter(|bytes| site_icons::is_bitmap_icon(bytes));
                let image = bytes.and_then(|bytes| {
                    let data = objc2_foundation::NSData::with_bytes(&bytes);
                    NSImage::initWithData(<NSImage as objc2::AllocAnyThread>::alloc(), &data)
                });
                if let Some(image) = image {
                    controller
                        .ivars()
                        .site_icons
                        .borrow_mut()
                        .insert(host.clone(), Some(image));
                    controller.schedule_refresh();
                }
            });
        let key = NSString::from_str("url");
        let value = NSString::from_str(icon_url);
        let arguments: Retained<objc2_foundation::NSDictionary<NSString, AnyObject>> =
            objc2_foundation::NSDictionary::from_slices(&[&*key], &[value.as_ref()]);
        let world = unsafe { objc2_web_kit::WKContentWorld::defaultClientWorld(self.mtm()) };
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(site_icons::LOAD_ICON_SCRIPT),
                Some(&arguments),
                None,
                &world,
                Some(&completion),
            );
        }
    }
}
