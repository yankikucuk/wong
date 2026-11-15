//! The site information panel (project decision 42), like Zen's site data
//! panel: everything wong keeps for the shown site in one place, in a
//! popover at the top right of the page. View > Site Information… and the
//! shield's menu open it.
//!
//! It shows the connection, the tracker and ad blocking switch for the
//! site, remembered camera, microphone and location answers (each can be
//! forgotten), the zoom level, the site's Boost and hidden elements, and a
//! button that removes the site's cookies and data from the tab's own data
//! store (so a container's jar is the one cleared).

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSButton, NSColor, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSPopover, NSPopoverBehavior, NSStackView, NSTextField,
    NSUserInterfaceItemIdentification, NSUserInterfaceLayoutOrientation, NSView, NSViewController,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSEdgeInsets, NSRect, NSString};
use objc2_web_kit::{WKWebView, WKWebsiteDataRecord, WKWebsiteDataStore};

use super::{BrowserWindowController, BrowsingMode, origin_of, site_of};
use crate::localization::{Text, text};
use crate::model::site_permissions::{Capability, Decision};
use crate::services::settings;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{space, type_size};

const PANEL_WIDTH: f64 = 300.0;

impl BrowserWindowController {
    /// View > Site Information…: opens the panel for the shown page's site.
    pub(super) fn show_site_panel(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let Some(site) = site_of(&web_view) else {
            return;
        };
        let Some(container) = self.ivars().page_container.get() else {
            return;
        };
        let mtm = self.mtm();
        let view_controller = NSViewController::new(mtm);
        let private = self.ivars().mode == BrowsingMode::Private;
        view_controller.setView(&site_panel(&site, &web_view, private, self, mtm));
        let popover = NSPopover::new(mtm);
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setContentViewController(Some(&view_controller));
        let bounds = container.bounds();
        let top = if container.isFlipped() {
            12.0
        } else {
            bounds.size.height - 12.0
        };
        let anchor = NSRect::new(
            objc2_foundation::NSPoint::new(bounds.size.width - PANEL_WIDTH / 2.0 - 16.0, top),
            objc2_foundation::NSSize::new(1.0, 1.0),
        );
        popover.showRelativeToRect_ofView_preferredEdge(
            anchor,
            container,
            objc2_foundation::NSRectEdge::MinY,
        );
        *self.ivars().site_panel.borrow_mut() = Some(popover);
    }

    fn close_site_panel(&self) {
        if let Some(popover) = self.ivars().site_panel.borrow_mut().take() {
            popover.close();
        }
    }

    /// The panel's "Forget" next to a remembered answer; the identifier is
    /// the capability's code.
    pub(super) fn forget_site_answer(&self, code: &str) {
        let Some(origin) = self
            .selected_web_view()
            .and_then(|web_view| origin_of(&web_view))
        else {
            return;
        };
        if let Some(capability) = Capability::ALL
            .into_iter()
            .find(|capability| capability.code() == code)
        {
            settings::set_media_permission(&origin, capability, None);
        }
        self.close_site_panel();
        self.show_site_panel();
    }

    /// The panel's Reset Zoom.
    pub(super) fn reset_site_zoom(&self) {
        if let Some(site) = self
            .selected_web_view()
            .and_then(|web_view| site_of(&web_view))
        {
            settings::set_page_zoom(&site, crate::model::zoom::ACTUAL_SIZE);
        }
        if let Some(web_view) = self.selected_web_view() {
            unsafe { web_view.setPageZoom(crate::model::zoom::ACTUAL_SIZE) };
        }
        self.close_site_panel();
        self.show_site_panel();
    }

    /// The panel's Remove Cookies and Data…: asks, then removes every kind
    /// of website data for the site from the tab's data store and reloads.
    pub(super) fn remove_site_data(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let Some(site) = site_of(&web_view) else {
            return;
        };
        self.close_site_panel();
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(
            &text(Text::SiteRemoveDataTitle).replace("{site}", &site),
        ));
        alert.setInformativeText(&NSString::from_str(text(Text::SiteRemoveDataNote)));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogRemove)));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        // The site's icons on disk go with its data (decision 55).
        let cacheable = Self::icon_cacheable_hosts();
        crate::services::site_icon_store::forget_hosts(
            cacheable
                .iter()
                .map(String::as_str)
                .filter(|host| crate::services::site_icons::is_same_site(host, &site)),
        );
        remove_data_for_site(&web_view, &site, mtm);
    }
}

/// Removes `site`'s records (its registrable domain) from the tab's store,
/// then reloads the tab.
fn remove_data_for_site(web_view: &WKWebView, site: &str, mtm: MainThreadMarker) {
    let store: Retained<WKWebsiteDataStore> =
        unsafe { web_view.configuration().websiteDataStore() };
    let types = unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) };
    let site = site.to_string();
    let target = web_view.retain();
    let store_for_removal = store.clone();
    let types_for_removal = types.clone();
    let fetched = block2::RcBlock::new(
        move |records: std::ptr::NonNull<NSArray<WKWebsiteDataRecord>>| {
            // SAFETY: WebKit passes a valid array for the duration of the call.
            let records = unsafe { records.as_ref() };
            let matching: Vec<Retained<WKWebsiteDataRecord>> = records
                .iter()
                .filter(|record| {
                    record_matches(&unsafe { record.displayName() }.to_string(), &site)
                })
                .collect();
            let reload_target = target.clone();
            let done = block2::RcBlock::new(move || unsafe {
                reload_target.reload();
            });
            unsafe {
                store_for_removal.removeDataOfTypes_forDataRecords_completionHandler(
                    &types_for_removal,
                    &NSArray::from_retained_slice(&matching),
                    &done,
                );
            }
        },
    );
    unsafe { store.fetchDataRecordsOfTypes_completionHandler(&types, &fetched) };
}

/// Whether a data record (named by its registrable domain, such as
/// "example.co.uk") belongs to `site` (a host without "www.").
pub fn record_matches(record_name: &str, site: &str) -> bool {
    let record = record_name.trim_end_matches('.').to_ascii_lowercase();
    site == record || site.ends_with(&format!(".{record}"))
}

fn site_panel(
    site: &str,
    web_view: &WKWebView,
    private: bool,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    stack.setSpacing(space::MEDIUM);
    stack.setEdgeInsets(NSEdgeInsets {
        top: space::LARGE,
        left: space::LARGE,
        bottom: space::LARGE,
        right: space::LARGE,
    });
    let title = NSTextField::labelWithString(&NSString::from_str(site), mtm);
    title.setFont(Some(&NSFont::boldSystemFontOfSize(14.0)));
    stack.addArrangedSubview(&title);
    let secure = unsafe { web_view.URL() }
        .and_then(|url| url.scheme())
        .is_some_and(|scheme| scheme.to_string() == "https")
        && unsafe { web_view.hasOnlySecureContent() };
    stack.addArrangedSubview(&grey(
        text(if secure {
            Text::SiteSecure
        } else {
            Text::SiteNotSecure
        }),
        mtm,
    ));

    let protection = unsafe {
        NSButton::checkboxWithTitle_target_action(
            &NSString::from_str(text(Text::SiteBlockTrackers)),
            Some(target),
            Some(sel!(toggleProtectionForSite:)),
            mtm,
        )
    };
    protection.setState(if settings::is_protection_disabled_for(site) {
        NSControlStateValueOff
    } else {
        NSControlStateValueOn
    });
    protection.setEnabled(settings::protection_enabled());
    stack.addArrangedSubview(&protection);

    stack.addArrangedSubview(&heading(Text::SitePermissions, mtm));
    let mut any_answer = false;
    // Answers belong to the page's origin (decision 53c), not the site.
    let origin = origin_of(web_view);
    for capability in Capability::ALL {
        let Some(decision) = origin
            .as_deref()
            .and_then(|origin| settings::media_permission(origin, capability))
        else {
            continue;
        };
        any_answer = true;
        let label = format!(
            "{}: {}",
            text(match capability {
                Capability::Camera => Text::SiteCamera,
                Capability::Microphone => Text::SiteMicrophone,
                Capability::Location => Text::SiteLocation,
                Capability::Downloads => Text::SiteDownloads,
            }),
            text(match decision {
                Decision::Allow => Text::SiteAllowed,
                Decision::Deny => Text::SiteDenied,
            })
        );
        let forget = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsForget)),
                Some(target),
                Some(sel!(forgetSiteAnswer:)),
                mtm,
            )
        };
        forget.setIdentifier(Some(&NSString::from_str(capability.code())));
        forget.setControlSize(objc2_app_kit::NSControlSize::Small);
        stack.addArrangedSubview(&row(&label, &forget, mtm));
    }
    if !any_answer {
        stack.addArrangedSubview(&grey(text(Text::SiteNoAnswers), mtm));
    }

    let zoom = unsafe { web_view.pageZoom() };
    if (zoom - crate::model::zoom::ACTUAL_SIZE).abs() > f64::EPSILON {
        let reset = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SiteResetZoom)),
                Some(target),
                Some(sel!(resetSiteZoom:)),
                mtm,
            )
        };
        reset.setControlSize(objc2_app_kit::NSControlSize::Small);
        let label = text(Text::SiteZoom).replace("{percent}", &format!("{:.0}", zoom * 100.0));
        stack.addArrangedSubview(&row(&label, &reset, mtm));
    }

    if !private {
        stack.addArrangedSubview(&heading(Text::SiteLook, mtm));
        let style = settings::site_styles().get(site);
        let looks = NSStackView::new(mtm);
        looks.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        looks.addArrangedSubview(&small_button(
            Text::MenuBoostSite,
            sel!(boostSite:),
            target,
            mtm,
        ));
        if !style.zaps.is_empty() {
            looks.addArrangedSubview(&small_button(
                Text::MenuShowZappedElements,
                sel!(showZappedElements:),
                target,
                mtm,
            ));
        }
        stack.addArrangedSubview(&looks);
    }

    stack.addArrangedSubview(&small_button(
        Text::SiteRemoveData,
        sel!(removeSiteData:),
        target,
        mtm,
    ));
    stack
        .widthAnchor()
        .constraintEqualToConstant(PANEL_WIDTH)
        .setActive(true);
    Retained::into_super(stack)
}

fn heading(title: Text, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = NSTextField::labelWithString(&NSString::from_str(text(title)), mtm);
    label.setFont(Some(&NSFont::boldSystemFontOfSize(11.0)));
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    Retained::into_super(Retained::into_super(label))
}

fn grey(content: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(content), mtm);
    label.setFont(Some(&controls::font(type_size::CAPTION, Weight::Regular)));
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label.setPreferredMaxLayoutWidth(PANEL_WIDTH - 32.0);
    Retained::into_super(Retained::into_super(label))
}

fn row(label: &str, control: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::SMALL);
    row.addArrangedSubview(&NSTextField::labelWithString(
        &NSString::from_str(label),
        mtm,
    ));
    row.addArrangedSubview(control);
    Retained::into_super(row)
}

fn small_button(
    title: Text,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(text(title)),
            Some(target),
            Some(action),
            mtm,
        )
    };
    button.setControlSize(objc2_app_kit::NSControlSize::Small);
    Retained::into_super(Retained::into_super(button))
}

#[cfg(test)]
mod tests {
    use super::record_matches;

    #[test]
    fn records_match_their_site_and_subdomains() {
        assert!(record_matches("example.com", "example.com"));
        assert!(record_matches("example.com", "mail.example.com"));
        assert!(record_matches("Example.com.", "example.com"));
        assert!(!record_matches("example.com", "notexample.com"));
        assert!(!record_matches("mail.example.com", "example.com"));
    }
}
