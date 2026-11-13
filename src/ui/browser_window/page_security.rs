//! Insecure pages: the security badge, password field warnings and the
//! protection status.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    // MARK: Insecure pages
    /// Whether the selected tab shows a page over plain http.
    pub(super) fn selected_page_is_insecure(&self) -> Option<Retained<WKWebView>> {
        let web_view = self.selected_web_view()?;
        let url = unsafe { web_view.URL() }?;
        let insecure = url
            .scheme()
            .is_some_and(|scheme| scheme.to_string().eq_ignore_ascii_case("http"));
        insecure.then_some(web_view)
    }

    /// Shows the badge on http pages; red when the page has a password field.
    pub(super) fn refresh_security_badge(&self) {
        let Some(badge) = self.ivars().security_badge.get() else {
            return;
        };
        match self.selected_page_is_insecure() {
            Some(web_view) => {
                let has_password = self
                    .ivars()
                    .password_pages
                    .borrow()
                    .contains(&page_key(&web_view));
                let color = if has_password {
                    objc2_app_kit::NSColor::systemRedColor()
                } else {
                    objc2_app_kit::NSColor::secondaryLabelColor()
                };
                badge.setContentTintColor(Some(&color));
                badge.setTitle(&NSString::from_str(text(Text::SecurityNotSecure)));
                badge.setHidden(false);
            }
            None => badge.setHidden(true),
        }
    }

    /// After an http page loads, checks (in WebKit's client content world,
    /// out of the page's reach) whether it has a password field.
    pub(super) fn check_insecure_password_field(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        self.ivars().password_pages.borrow_mut().remove(&key);
        let is_http = unsafe { web_view.URL() }
            .and_then(|url| url.scheme())
            .is_some_and(|scheme| scheme.to_string().eq_ignore_ascii_case("http"));
        if !is_http {
            return;
        }
        let controller = self.retain();
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let found = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<objc2_foundation::NSNumber>())
                    .is_some_and(|number| number.boolValue());
                if found {
                    controller.ivars().password_pages.borrow_mut().insert(key);
                    controller.refresh_security_badge();
                }
            });
        let world = unsafe { objc2_web_kit::WKContentWorld::defaultClientWorld(self.mtm()) };
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(
                    "return document.querySelector('input[type=password]') !== null;",
                ),
                None,
                None,
                &world,
                Some(&completion),
            );
        }
    }

    /// The sheet behind the badge.
    pub(super) fn explain_insecure_page(&self) {
        let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_page_is_insecure())
        else {
            return;
        };
        let site = unsafe { web_view.URL() }
            .and_then(|url| url.host())
            .map(|host| host.to_string())
            .unwrap_or_default();
        let alert = objc2_app_kit::NSAlert::new(self.mtm());
        alert.setAlertStyle(objc2_app_kit::NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(
            &text(Text::SecurityTitle).replace("{site}", &site),
        ));
        let mut detail = text(Text::SecurityDetail).to_string();
        if self
            .ivars()
            .password_pages
            .borrow()
            .contains(&page_key(&web_view))
        {
            detail = format!("{detail}\n\n{}", text(Text::SecurityPasswordDetail));
        }
        alert.setInformativeText(&NSString::from_str(&detail));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogOK)));
        alert.beginSheetModalForWindow_completionHandler(window, None);
    }

    /// The protection state for the selected tab's site.
    pub(super) fn protection_status(&self) -> toolbar::ProtectionStatus {
        let site = self
            .selected_web_view()
            .and_then(|web_view| site_of(&web_view));
        toolbar::ProtectionStatus {
            state: content_blocking::state(),
            disabled_for_site: site
                .as_deref()
                .is_some_and(settings::is_protection_disabled_for),
            site,
        }
    }
}
