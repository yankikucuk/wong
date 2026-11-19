//! The site information panel (project decision 42; rebuilt in decision
//! 55, ADR 0034 step S6): everything wong does and keeps for the shown
//! site in one panel of the shared kind (`design::panel`). View > Site
//! Information… and the shield's menu open it.
//!
//! - **Header:** the site's icon, its name, whether the connection is
//!   secure, and one switch: tracker and ad blocking for this site.
//! - **Status:** trackers and ads, cookies from other sites, camera and
//!   microphone, location, downloads (`model::site_status` decides the
//!   lines). A remembered answer has "Forget" beside it. Then what can
//!   be set for the site (`site_settings_views`): pop-up windows,
//!   autoplay with sound, JavaScript; the zoom level is listed while it
//!   is not 100%. There are no counts (decision 44).
//! - **Actions:** the site's Boost and hidden elements (not in a private
//!   window), the connection's certificates for an https page
//!   (`certificate_panel`), and removing the site's cookies and data from
//!   the tab's own data store (so a container's jar is the one cleared).
//! - **Hint:** what to do when the site looks broken.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message, sel};
use objc2_app_kit::{NSAccessibility, NSImage, NSUserInterfaceItemIdentification, NSView};
use objc2_foundation::{MainThreadMarker, NSArray, NSString};
use objc2_web_kit::{WKWebView, WKWebsiteDataRecord, WKWebsiteDataStore};

use super::floating_panel::PanelKind;
use super::site_settings_views::{choice_name, setting_name};
use super::{BrowserWindowController, BrowsingMode, origin_of, site_of};
use crate::localization::{Text, text};
use crate::model::site_permissions::{self, Capability};
use crate::model::site_settings::{self, Setting};
use crate::model::site_status::{self, SiteFacts, Standing, StatusLine, Subject};
use crate::services::settings;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::panel::{self, Panel, RowContent};
use crate::ui::design::{palette, symbol_size};

/// After the value on a button that opens a menu of choices.
const MENU_MARK: &str = "▾";

/// Between the capability codes in a "Forget" button's identifier.
const CODE_SEPARATOR: char = ',';

impl BrowserWindowController {
    /// View > Site Information…: opens the panel for the shown page's
    /// site, or closes it when it is open.
    pub(super) fn show_site_panel(&self) {
        if self.open_panel_kind() == Some(PanelKind::Site) {
            self.dismiss_panel();
            return;
        }
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let Some(site) = site_of(&web_view) else {
            return;
        };
        let panel = Panel::new(self.mtm());
        self.fill_site_panel(&panel, &site, &web_view);
        self.present_panel(PanelKind::Site, panel);
    }

    /// Fills the open site panel again after something it shows changed
    /// (the switch, a forgotten answer, the zoom).
    pub(super) fn refresh_site_panel(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let Some(site) = site_of(&web_view) else {
            return;
        };
        self.refill_panel(PanelKind::Site, |panel| {
            self.fill_site_panel(panel, &site, &web_view);
        });
    }

    /// Puts the site panel's blocks for `site`, shown in `web_view`, into
    /// `panel`.
    fn fill_site_panel(&self, panel: &Panel, site: &str, web_view: &WKWebView) {
        let mtm = self.mtm();
        let facts = site_facts(site, web_view, self.ivars().mode);
        let target: &AnyObject = self;

        let protection = panel::switch(
            facts.is_protected(),
            &palette::ACCENT.color(),
            text(Text::SiteBlockTrackers),
            sel!(toggleProtectionForSite:),
            target,
            mtm,
        );
        // With protection off in Settings there is nothing to switch here.
        protection.setEnabled(facts.protection_enabled);
        let host = unsafe { web_view.URL() }
            .and_then(|url| url.host())
            .map(|host| host.to_string());
        let icon = host
            .as_deref()
            .and_then(|host| self.site_icon(host))
            .unwrap_or_else(placeholder_icon);
        panel.add(&panel::header(
            Some(&icon),
            site,
            Some(text(if is_secure(web_view) {
                Text::SiteSecure
            } else {
                Text::SiteNotSecure
            })),
            Some(&protection),
            mtm,
        ));

        let mut status: Vec<Retained<NSView>> = site_status::status_lines(&facts)
            .iter()
            .map(|line| status_row(line, target, mtm))
            .collect();
        // Which blocking categories work here (decision 87), under the
        // trackers line: only those whose lists are loaded (security
        // review L3).
        let categories: Vec<&str> = crate::services::content_blocking::working_categories()
            .into_iter()
            .map(|category| text(category.name()))
            .collect();
        if facts.is_protected() && !categories.is_empty() {
            let row = panel::row(
                &RowContent {
                    title: text(Text::SiteBlockingCategories),
                    detail: Some(&categories.join(", ")),
                    ..RowContent::default()
                },
                mtm,
            );
            status.insert(status.len().min(1), row);
        }
        status.extend(self.site_setting_rows(web_view, target, mtm));
        let zoom = unsafe { web_view.pageZoom() };
        if (zoom - crate::model::zoom::ACTUAL_SIZE).abs() > f64::EPSILON {
            let (reset, _) =
                panel::chip_button(text(Text::SiteResetZoom), sel!(resetSiteZoom:), target, mtm);
            status.push(panel::row(
                &RowContent {
                    title: text(Text::SiteZoom),
                    detail: Some(
                        &text(Text::SiteZoomValue)
                            .replace("{percent}", &format!("{:.0}", zoom * 100.0)),
                    ),
                    trailing: Some(&reset),
                    ..RowContent::default()
                },
                mtm,
            ));
        }
        panel.add(&panel::group(&status, mtm));

        let mut actions = Vec::new();
        if self.ivars().mode != BrowsingMode::Private {
            actions.push(action(Text::SiteBoost, sel!(boostSite:), target, mtm));
            if !settings::site_styles().get(site).zaps.is_empty() {
                actions.push(action(
                    Text::MenuShowZappedElements,
                    sel!(showZappedElements:),
                    target,
                    mtm,
                ));
            }
        }
        if self.connection_to_show(web_view).is_some() {
            actions.push(action(
                Text::CertificateShow,
                sel!(showCertificate:),
                target,
                mtm,
            ));
        }
        actions.push(action(
            Text::SiteRemoveData,
            sel!(removeSiteData:),
            target,
            mtm,
        ));
        panel.add(&panel::group(&actions, mtm));
        panel.add(&panel::hint(text(Text::SiteBrokenHint), mtm));
    }

    /// The rows for what can be set per site (decision 57): pop-up
    /// windows and autoplay with their value as a button that opens the
    /// choices, JavaScript with a switch.
    fn site_setting_rows(
        &self,
        web_view: &WKWebView,
        target: &AnyObject,
        mtm: MainThreadMarker,
    ) -> Vec<Retained<NSView>> {
        let origin = origin_of(web_view);
        // Nothing is kept for pages without a web origin.
        if origin.is_none() {
            return Vec::new();
        }
        let mut rows = Vec::new();
        for setting in [Setting::PopUps, Setting::Autoplay] {
            let choice = self.site_choice(origin.as_deref(), setting);
            let (chip, button) = panel::chip_button(
                &format!("{} {MENU_MARK}", text(choice_name(setting, choice))),
                sel!(showSiteSettingMenu:),
                target,
                mtm,
            );
            button.setIdentifier(Some(&NSString::from_str(setting.code())));
            button.setAccessibilityLabel(Some(&NSString::from_str(&format!(
                "{}: {}",
                text(setting_name(setting)),
                text(choice_name(setting, choice))
            ))));
            rows.push(panel::row(
                &RowContent {
                    title: text(setting_name(setting)),
                    trailing: Some(&chip),
                    ..RowContent::default()
                },
                mtm,
            ));
        }
        let scripts_on =
            site_settings::scripts_run(self.site_choice(origin.as_deref(), Setting::JavaScript));
        let switch = panel::switch(
            scripts_on,
            &palette::ACCENT.color(),
            text(Text::SiteJavaScript),
            sel!(toggleSiteJavaScript:),
            target,
            mtm,
        );
        rows.push(panel::row(
            &RowContent {
                title: text(Text::SiteJavaScript),
                trailing: Some(&switch),
                ..RowContent::default()
            },
            mtm,
        ));
        rows
    }

    /// The panel's "Forget" next to a remembered answer; `codes` names
    /// the capabilities whose answers go (see [`forget_identifier`]).
    pub(super) fn forget_site_answer(&self, codes: &str) {
        let Some(origin) = self
            .selected_web_view()
            .and_then(|web_view| origin_of(&web_view))
        else {
            return;
        };
        for code in codes.split(CODE_SEPARATOR) {
            if let Some(capability) = Capability::ALL
                .into_iter()
                .find(|capability| capability.code() == code)
            {
                settings::set_media_permission(&origin, capability, None);
            }
        }
        self.refresh_site_panel();
    }

    /// The panel's Reset Zoom.
    pub(super) fn reset_site_zoom(&self) {
        if let Some(web_view) = self.selected_web_view() {
            if let Some(site) = site_of(&web_view) {
                settings::set_page_zoom(&site, crate::model::zoom::ACTUAL_SIZE);
            }
            unsafe { web_view.setPageZoom(crate::model::zoom::ACTUAL_SIZE) };
        }
        self.refresh_site_panel();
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
        self.dismiss_panel();
        let mtm = self.mtm();
        let answer = crate::ui::design::dialog_window::Dialog::new(
            &text(Text::SiteRemoveDataTitle).replace("{site}", &site),
        )
        .icon(crate::ui::design::dialog_window::DialogIcon::Danger(
            "trash.fill",
        ))
        .message(text(Text::SiteRemoveDataNote))
        .destructive(text(Text::DialogRemove))
        .cancel()
        .run_modal(mtm);
        if !answer.is_confirmed() {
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

/// What the settings say about `site`, shown in `web_view`. Remembered
/// answers belong to the page's origin (decision 53c), not the site. A
/// private window shows none: it does not use them, so every request
/// there is "ask each time".
fn site_facts(site: &str, web_view: &WKWebView, mode: BrowsingMode) -> SiteFacts {
    let origin = origin_of(web_view);
    let answer = |capability| {
        let origin = origin.as_deref()?;
        site_permissions::answer_for_window(mode == BrowsingMode::Private, || {
            settings::media_permission(origin, capability)
        })
    };
    SiteFacts {
        protection_enabled: settings::protection_enabled(),
        protection_off_for_site: settings::is_protection_disabled_for(site),
        location_may_be_asked: settings::location_requests_allowed(),
        camera: answer(Capability::Camera),
        microphone: answer(Capability::Microphone),
        location: answer(Capability::Location),
        downloads: answer(Capability::Downloads),
    }
}

/// Whether the page came over https with nothing insecure in it.
fn is_secure(web_view: &WKWebView) -> bool {
    unsafe { web_view.URL() }
        .and_then(|url| url.scheme())
        .is_some_and(|scheme| scheme.to_string() == "https")
        && unsafe { web_view.hasOnlySecureContent() }
}

/// The neutral globe for a site whose icon is not known.
fn placeholder_icon() -> Retained<NSImage> {
    controls::tinted_symbol_image(
        "globe",
        symbol_size::EXTRA_LARGE,
        Weight::Regular,
        &palette::TEXT_SECONDARY.color(),
    )
}

/// One line of the status list: the subject, where it stands, and a
/// check mark or "Forget" at its far end.
fn status_row(line: &StatusLine, target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSView> {
    let trailing: Option<Retained<NSView>> = if line.remembered.is_empty() {
        line.assured.then(|| panel::check_mark(mtm))
    } else {
        let (chip, forget) = panel::chip_button(
            text(Text::SettingsForget),
            sel!(forgetSiteAnswer:),
            target,
            mtm,
        );
        forget.setIdentifier(Some(&NSString::from_str(&forget_identifier(
            &line.remembered,
        ))));
        Some(chip)
    };
    panel::row(
        &RowContent {
            title: text(subject_name(line.subject)),
            detail: Some(text(standing_name(line.standing))),
            trailing: trailing.as_deref(),
            ..RowContent::default()
        },
        mtm,
    )
}

/// The identifier of a "Forget" button: the codes of the capabilities
/// whose answers it removes.
fn forget_identifier(capabilities: &[Capability]) -> String {
    capabilities
        .iter()
        .map(|capability| capability.code())
        .collect::<Vec<_>>()
        .join(&CODE_SEPARATOR.to_string())
}

/// What a status line is about, in words.
fn subject_name(subject: Subject) -> Text {
    match subject {
        Subject::Trackers => Text::SiteTrackers,
        Subject::OtherSiteCookies => Text::SiteOtherCookies,
        Subject::CameraAndMicrophone => Text::SiteCameraAndMicrophone,
        Subject::Camera => Text::SiteCamera,
        Subject::Microphone => Text::SiteMicrophone,
        Subject::Location => Text::SiteLocation,
        Subject::Downloads => Text::SiteDownloads,
    }
}

/// Where a status line's subject stands, in words.
fn standing_name(standing: Standing) -> Text {
    match standing {
        Standing::Blocked => Text::SiteBlocked,
        Standing::NotBlocked => Text::SiteNotBlocked,
        Standing::Allowed => Text::SiteAllowed,
        Standing::Asks => Text::SiteAsks,
    }
}

/// A row of the actions group.
fn action(
    title: Text,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    panel::action_row(
        &RowContent {
            title: text(title),
            ..RowContent::default()
        },
        action,
        target,
        mtm,
    )
    .0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forget_button_names_every_answer_it_removes() {
        assert_eq!(
            forget_identifier(&[Capability::Camera, Capability::Microphone]),
            "camera,microphone"
        );
        assert_eq!(forget_identifier(&[Capability::Downloads]), "downloads");
    }

    #[test]
    fn records_match_their_site_and_subdomains() {
        assert!(record_matches("example.com", "example.com"));
        assert!(record_matches("example.com", "mail.example.com"));
        assert!(record_matches("Example.com.", "example.com"));
        assert!(!record_matches("example.com", "notexample.com"));
        assert!(!record_matches("mail.example.com", "example.com"));
    }
}
