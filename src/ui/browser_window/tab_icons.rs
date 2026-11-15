//! Site icons for tabs: choosing, loading and caching them.
//!
//! A window keeps the icons it loaded in memory. Icons of sites that have
//! a bookmark or a saved tab are also kept on disk
//! (`services::site_icon_store`, decision 55), so bookmark rows and tabs
//! restored asleep have their icon before the site is opened again.
//! Private windows read that cache but never add to it.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;
use crate::services::site_icon_store;

impl BrowserWindowController {
    // MARK: Site icons
    /// The icon of the site on `host` as it is shown: the one this
    /// window loaded, else the one kept on disk for a bookmark or a
    /// saved tab; on a light plate in dark appearance when it is too
    /// dark to be seen there (`design::icon_plate`).
    pub(super) fn site_icon(&self, host: &str) -> Option<Retained<NSImage>> {
        let loaded = self
            .ivars()
            .site_icons
            .borrow()
            .get(host)
            .cloned()
            .flatten();
        loaded
            .or_else(|| site_icon_store::icon(host))
            .map(|icon| design::icon_plate::presentable(&icon))
    }

    /// The hosts whose icons may be kept on disk: the sites of bookmarks
    /// and of the tabs of the open standard windows, as the session saves
    /// them.
    pub fn icon_cacheable_hosts() -> std::collections::BTreeSet<String> {
        site_icon_store::cacheable_hosts(&Self::current_session())
    }

    /// Keeps a freshly loaded icon on disk when its site has a bookmark
    /// or a saved tab. A private window keeps nothing.
    fn keep_site_icon(&self, host: &str, image: &NSImage) {
        if self.is_private() {
            return;
        }
        site_icon_store::keep(host, image, &Self::icon_cacheable_hosts());
    }

    /// No answer came about `host`'s icon: the next page load on that
    /// host asks again.
    fn forget_unanswered_icon(&self, host: &str) {
        let mut icons = self.ivars().site_icons.borrow_mut();
        if matches!(icons.get(host), Some(None)) {
            icons.remove(host);
        }
    }

    /// Icon files were removed from the disk cache (website data was
    /// cleared). The icons this window still shows are written again
    /// where the cache's rules allow it, so bookmarks and open tabs keep
    /// their icon across the next restart (ADR 0035, F23).
    pub fn site_icons_removed() {
        let cacheable = Self::icon_cacheable_hosts();
        for controller in Self::standard_windows() {
            let loaded: Vec<(String, Retained<NSImage>)> = controller
                .ivars()
                .site_icons
                .borrow()
                .iter()
                .filter_map(|(host, image)| Some((host.clone(), image.clone()?)))
                .collect();
            for (host, image) in loaded {
                site_icon_store::keep(&host, &image, &cacheable);
            }
        }
    }

    /// The icon of a bookmark's site, when this window has loaded it or
    /// it is kept on disk.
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
            // Marks the host as being asked, so loads that finish
            // meanwhile do not ask again. The mark stays when the site
            // turns out to have no icon and is taken back when no
            // answer came (`forget_unanswered_icon`).
            icons.insert(host.clone(), None);
        }
        let controller = self.retain();
        let page = web_view.retain();
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let declared: Option<site_icons::DeclaredIcons> = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .and_then(|json| serde_json::from_str(&json.to_string()).ok());
                let Some(declared) = declared else {
                    // The page was left before it answered.
                    controller.forget_unanswered_icon(&host);
                    return;
                };
                if let Some(icon_url) = site_icons::choose_icon(&host, &declared) {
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
                let answer = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .map(|base64| base64.to_string());
                let bytes = match site_icons::read_icon_answer(answer.as_deref()) {
                    site_icons::IconAnswer::File(bytes) => bytes,
                    site_icons::IconAnswer::NoIcon => return,
                    site_icons::IconAnswer::Unknown => {
                        controller.forget_unanswered_icon(&host);
                        return;
                    }
                };
                // Only a small copy is kept and drawn: the site's file is
                // decoded once, and only when it declares a size an icon
                // can have (`site_icon_store::small_copy`).
                let data = objc2_foundation::NSData::with_bytes(&bytes);
                let image =
                    NSImage::initWithData(<NSImage as objc2::AllocAnyThread>::alloc(), &data)
                        .and_then(|image| site_icon_store::small_copy(&image));
                if let Some(image) = image {
                    controller.keep_site_icon(&host, &image);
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
