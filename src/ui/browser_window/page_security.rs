//! Insecure pages: the warning symbol in the address field, password
//! field warnings and the protection status.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;
use crate::model::connection_warning::{ConnectionWarning, PageOrigin, connection_warning};

/// Answers `true` once the page has a password field: at once when one is
/// already there, otherwise when one is added or an existing field is
/// turned into one (decision 53e; sign-in forms are often built after the
/// page loads). The promise stays open while the page lives; WebKit ends
/// the call with an error when the page goes away. Fields inside shadow
/// roots are not seen.
const PASSWORD_FIELD_WATCH_SCRIPT: &str = r#"const selector = "input[type=password]";
if (document.querySelector(selector)) { return true; }
return new Promise((resolve) => {
  const observer = new MutationObserver(() => {
    if (document.querySelector(selector)) {
      observer.disconnect();
      resolve(true);
    }
  });
  observer.observe(document, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ["type"],
  });
});"#;

impl BrowserWindowController {
    // MARK: Insecure pages
    /// Where the page `web_view` shows came from: the site, or wong
    /// itself when the tab explains a load that failed or was refused
    /// (also while that explanation is on its way into the tab).
    fn page_origin(&self, web_view: &WKWebView) -> PageOrigin {
        let explains_a_failure = self
            .ivars()
            .error_pages
            .borrow()
            .is_marked(page_key(web_view));
        if explains_a_failure {
            PageOrigin::Explanation
        } else {
            PageOrigin::Site
        }
    }

    /// The warning for the page `web_view` shows, if it gets one. A page
    /// of an overlay network that came through the tab's proxy gets none
    /// (decision 60c, `https_only::is_proxied_overlay_host`).
    fn warning_for(&self, web_view: &WKWebView) -> Option<ConnectionWarning> {
        let has_password_field = self
            .ivars()
            .password_pages
            .borrow()
            .contains(&page_key(web_view));
        let url = unsafe { web_view.URL() };
        let scheme = url
            .as_ref()
            .and_then(|url| url.scheme())
            .map(|scheme| scheme.to_string());
        let host = url
            .as_ref()
            .and_then(|url| url.host())
            .map(|host| host.to_string());
        if scheme
            .as_deref()
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("http"))
            && host.as_deref().is_some_and(|host| {
                crate::model::https_only::is_proxied_overlay_host(
                    host,
                    super::navigation::store_proxy(web_view).as_ref(),
                )
            })
        {
            return None;
        }
        connection_warning(
            scheme.as_deref(),
            self.page_origin(web_view),
            has_password_field,
        )
    }

    /// The selected tab's web view when it shows a page that came over
    /// plain http.
    pub(super) fn selected_page_is_insecure(&self) -> Option<Retained<WKWebView>> {
        let web_view = self.selected_web_view()?;
        self.warning_for(&web_view).is_some().then_some(web_view)
    }

    /// Shows the warning symbol inside the address field on pages that
    /// came over http (decision 56d); the stronger form when the page has
    /// a password field. Nothing is shown outside the field and no words
    /// beside it. A page wong shows in place of an http site that was
    /// not loaded gets no symbol.
    pub(super) fn refresh_insecure_warning(&self) {
        let Some(field) = self.ivars().address_field.get() else {
            return;
        };
        let Some(field) = field.downcast_ref::<address_field::AddressField>() else {
            return;
        };
        let warning = self
            .selected_web_view()
            .and_then(|web_view| self.warning_for(&web_view));
        field.show_warning(warning);
    }

    /// After an http page loads, watches (in WebKit's client content world,
    /// out of the page's reach) for a password field, now or later.
    pub(super) fn check_insecure_password_field(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        self.ivars().password_pages.borrow_mut().remove(&key);
        if self.warning_for(web_view).is_none() {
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
                    controller.refresh_insecure_warning();
                }
            });
        let world = unsafe { objc2_web_kit::WKContentWorld::defaultClientWorld(self.mtm()) };
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(PASSWORD_FIELD_WATCH_SCRIPT),
                None,
                None,
                &world,
                Some(&completion),
            );
        }
    }

    /// The sheet behind the warning symbol.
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
        let mut detail = text(Text::SecurityDetail).to_string();
        if self
            .ivars()
            .password_pages
            .borrow()
            .contains(&page_key(&web_view))
        {
            detail = format!("{detail}\n\n{}", text(Text::SecurityPasswordDetail));
        }
        crate::ui::design::dialog_window::Dialog::new(
            &text(Text::SecurityTitle).replace("{site}", &site),
        )
        .icon(crate::ui::design::dialog_window::DialogIcon::Warning(
            "exclamationmark.triangle",
        ))
        .message(&detail)
        .confirm(text(Text::DialogOK))
        .begin_sheet(window, |_answer| {}, self.mtm());
    }

    /// The protection state for the selected tab's site.
    pub(super) fn protection_status(&self) -> toolbar::ProtectionStatus {
        let site = self
            .selected_web_view()
            .and_then(|web_view| site_of(&web_view));
        toolbar::ProtectionStatus {
            state: content_blocking::state(),
            partly_unavailable: content_blocking::some_categories_unavailable(),
            disabled_for_site: site
                .as_deref()
                .is_some_and(settings::is_protection_disabled_for),
            site,
        }
    }
}

impl BrowserWindowController {
    /// Attaches or removes the blocking rules (and the YouTube script) for
    /// the page `web_view` shows now: after protection was switched, and
    /// after a navigation that set the rules for another site did not
    /// happen after all. A page wong generated on the site's address (an
    /// error page, the reader view) gets no script (review L2).
    pub(super) fn apply_blocking_for_shown_page(
        &self,
        web_view: &WKWebView,
    ) -> content_blocking::ScriptChange {
        let url = unsafe { web_view.URL() };
        let content_controller = unsafe { web_view.configuration().userContentController() };
        let source = if self.shows_generated_page(web_view) {
            content_blocking::PageSource::Generated
        } else {
            content_blocking::PageSource::Site
        };
        content_blocking::configure_for_page(&content_controller, url.as_deref(), source)
    }
}

impl BrowserWindowController {
    /// Turns protection off or on for the selected tab's site and reloads
    /// the page, so the change takes effect at once.
    pub(super) fn toggle_protection_for_selected_site(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let Some(site) = site_of(&web_view) else {
            return;
        };
        let disable = !settings::is_protection_disabled_for(&site);
        settings::set_protection_disabled_for(&site, disable);
        unsafe { web_view.reload() };
        Self::apply_settings_to_all_windows();
        // The site panel's switch sends this too; its list follows.
        self.refresh_site_panel();
    }
}
