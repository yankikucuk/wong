//! The Websites pane: autoplay, the minimum font size, the JSON viewer
//! and location in one card; then remembered permissions, per-site
//! settings and site looks (Boosts and Zaps), each a section of its own
//! (ADR 0040).

use super::form::{empty_row, note_row};
use super::*;
use crate::model::minimum_font_size::MinimumFontSize;
use crate::model::site_settings::Setting;
use crate::ui::browser_window::{choice_name, setting_name};

/// What a "Forget" button of the site settings list removes: a choice
/// (then the setting's code and the origin follow) or a zoom level (then
/// the site follows).
const FORGET_CHOICE: &str = "choice";
const FORGET_ZOOM: &str = "zoom";
/// Between the parts of such a button's identifier; a tab cannot be part
/// of a setting's code, an origin or a host.
const IDENTIFIER_SEPARATOR: char = '\t';

/// The identifier of a "Forget" button made of `parts`.
fn site_setting_identifier(parts: &[&str]) -> String {
    parts.join(&IDENTIFIER_SEPARATOR.to_string())
}

/// The identifier of a remembered permission's "Forget" button: the
/// capability's code and the site. The button names its entry rather
/// than its place in the list, because a browser window can add an
/// answer while Settings is open and shift every place after it.
fn permission_identifier(capability: Capability, site: &str) -> String {
    site_setting_identifier(&[capability.code(), site])
}

/// Whether `entry` is the permission `identifier` names
/// ([`permission_identifier`]).
fn names_permission(identifier: &str, entry: &crate::model::site_permissions::Entry) -> bool {
    identifier == permission_identifier(entry.capability, &entry.site)
}

impl SettingsWindowController {
    /// The pane's sections.
    pub(super) fn websites_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        content.card(vec![
            self.switch_row(
                text(Text::SettingsBlockAutoplay),
                Some(Text::SettingsAutoplayNote),
                settings::block_autoplay_with_sound(),
                sel!(autoplayToggled:),
                mtm,
            ),
            self.popup_row(
                Text::SettingsMinimumFontSize,
                Some(Text::SettingsMinimumFontNote),
                self.minimum_font_size_popup(mtm),
                mtm,
            ),
            self.switch_row(
                text(Text::SettingsFormatJson),
                Some(Text::SettingsFormatJsonNote),
                settings::format_json(),
                sel!(formatJsonToggled:),
                mtm,
            ),
            self.popup_row(Text::SettingsLocation, None, self.location_popup(mtm), mtm),
        ]);
        content.section(text(Text::SettingsSitePermissions));
        content.card(self.site_permissions_rows(mtm));
        content.section(text(Text::SettingsSiteSettings));
        content.card(self.site_settings_rows(mtm));
        content.section(text(Text::SettingsSiteLooks));
        content.card(self.site_looks_rows(mtm));
    }

    /// The smallest size web pages may show text in (decision 57): off,
    /// or 9 to 24 points. The pop-up's items are in the order of
    /// `MinimumFontSize::choices`.
    fn minimum_font_size_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let choices = MinimumFontSize::choices();
        let titles: Vec<String> = choices
            .iter()
            .map(|choice| match choice {
                MinimumFontSize::Off => text(Text::SettingsMinimumFontOff).to_string(),
                MinimumFontSize::Points(points) => {
                    text(Text::SettingsMinimumFontPoints).replace("{points}", &points.to_string())
                }
            })
            .collect();
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let chosen = choices
            .iter()
            .position(|choice| *choice == settings::minimum_font_size())
            .unwrap_or(0);
        self.popup(&titles, chosen, sel!(minimumFontSizeChanged:), mtm)
    }

    /// "Always refuse" (default) or "Ask" for location requests.
    fn location_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        self.popup(
            &[
                text(Text::SettingsLocationDeny),
                text(Text::SettingsLocationAsk),
            ],
            usize::from(settings::location_requests_allowed()),
            sel!(locationModeChanged:),
            mtm,
        )
    }

    /// Boosted and zapped sites (decision 39): one row per site with
    /// what it has ("Boost, 3 hidden") under it and Remove, or a line
    /// saying there is none; then the note on how to add one.
    fn site_looks_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for (site, style) in settings::site_styles().sites {
            let mut parts = Vec::new();
            if !style.boost.is_empty() {
                parts.push(text(Text::SettingsBoosted).to_string());
            }
            if !style.zaps.is_empty() {
                parts.push(
                    text(Text::SettingsZappedCount)
                        .replace("{count}", &style.zaps.len().to_string()),
                );
            }
            let (remove_button, remove) =
                self.row_button(text(Text::SettingsRemove), sel!(removeSiteLook:), mtm);
            remove.setIdentifier(Some(&NSString::from_str(&site)));
            name_row_button(&remove, Text::SettingsRemove, &site);
            rows.push(self.item_row(&site, Some(&parts.join(", ")), vec![remove_button], mtm));
        }
        if rows.is_empty() {
            rows.push(empty_row(Text::SettingsNoSites, mtm));
        }
        rows.push(note_row(Text::SettingsSiteLooksNote, mtm));
        rows
    }

    /// What was set for single sites (decision 57): one row per choice
    /// for pop-up windows, autoplay and JavaScript and per saved zoom
    /// level, the site as its title and the choice under it, each with
    /// "Forget", which puts the site back on the default. Open tabs
    /// follow at their next page.
    fn site_settings_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let choices = settings::site_choices().entries().into_iter().map(|entry| {
            let site = crate::model::site_permissions::display_name(&entry.origin).to_string();
            let detail = format!(
                "{}: {}",
                text(setting_name(entry.setting)),
                text(choice_name(entry.setting, entry.choice))
            );
            let identifier =
                site_setting_identifier(&[FORGET_CHOICE, entry.setting.code(), &entry.origin]);
            (site, detail, identifier)
        });
        let zooms = settings::page_zooms().into_iter().map(|(site, level)| {
            let percent = format!("{:.0}", crate::model::zoom::sanitize(level) * 100.0);
            let detail = format!(
                "{}: {}",
                text(Text::SiteZoom),
                text(Text::SiteZoomValue).replace("{percent}", &percent)
            );
            let identifier = site_setting_identifier(&[FORGET_ZOOM, &site]);
            (site, detail, identifier)
        });
        let mut rows: Vec<Retained<NSView>> = choices
            .chain(zooms)
            .map(|(site, detail, identifier)| {
                let (forget_button, forget) =
                    self.row_button(text(Text::SettingsForget), sel!(forgetSiteSetting:), mtm);
                forget.setIdentifier(Some(&NSString::from_str(&identifier)));
                name_row_button(&forget, Text::SettingsForget, &format!("{site} — {detail}"));
                self.item_row(&site, Some(&detail), vec![forget_button], mtm)
            })
            .collect();
        if rows.is_empty() {
            rows.push(empty_row(Text::SettingsNoSites, mtm));
        }
        rows.push(note_row(Text::SettingsSiteSettingsNote, mtm));
        rows
    }

    /// "Forget" beside a site setting; `identifier` says which
    /// ([`site_setting_identifier`]).
    pub(super) fn forget_site_setting(&self, identifier: &str) {
        let parts: Vec<&str> = identifier.split(IDENTIFIER_SEPARATOR).collect();
        match parts.as_slice() {
            [FORGET_CHOICE, setting, origin] => {
                if let Some(setting) = Setting::from_code(setting) {
                    let mut book = settings::site_choices();
                    book.set(origin, setting, setting.default_choice());
                    settings::set_site_choices(&book);
                }
            }
            [FORGET_ZOOM, site] => settings::set_page_zoom(site, crate::model::zoom::ACTUAL_SIZE),
            _ => {}
        }
    }

    /// "Forget" beside a remembered permission; `identifier` says which
    /// ([`permission_identifier`]). An entry already gone is left alone.
    pub(super) fn forget_site_permission(&self, identifier: &str) {
        let entries = settings::media_permissions();
        if let Some(entry) = entries
            .iter()
            .find(|entry| names_permission(identifier, entry))
        {
            settings::set_media_permission(&entry.site, entry.capability, None);
        }
    }

    /// One row per remembered camera, microphone, location or download
    /// answer, each with "Forget", or a line saying there is none; then
    /// the note.
    fn site_permissions_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let entries = settings::media_permissions();
        let mut rows: Vec<Retained<NSView>> = entries
            .iter()
            .map(|entry| {
                let capability = text(match entry.capability {
                    Capability::Camera => Text::SettingsCamera,
                    Capability::Microphone => Text::SettingsMicrophone,
                    Capability::Location => Text::SettingsLocationName,
                    Capability::Downloads => Text::SettingsDownloadsName,
                });
                let decision = text(match entry.decision {
                    Decision::Allow => Text::SettingsAllowed,
                    Decision::Deny => Text::SettingsDenied,
                });
                let site = crate::model::site_permissions::display_name(&entry.site);
                let detail = format!("{capability}: {decision}");
                let (forget_button, forget) =
                    self.row_button(text(Text::SettingsForget), sel!(forgetSitePermission:), mtm);
                forget.setIdentifier(Some(&NSString::from_str(&permission_identifier(
                    entry.capability,
                    &entry.site,
                ))));
                name_row_button(&forget, Text::SettingsForget, &format!("{site} — {detail}"));
                self.item_row(site, Some(&detail), vec![forget_button], mtm)
            })
            .collect();
        if rows.is_empty() {
            rows.push(empty_row(Text::SettingsNoSites, mtm));
        }
        rows.push(note_row(Text::SettingsSitePermissionsNote, mtm));
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::site_permissions::Entry;

    fn entry(site: &str, capability: Capability) -> Entry {
        Entry {
            site: site.to_string(),
            capability,
            decision: Decision::Allow,
        }
    }

    #[test]
    fn a_forget_button_names_its_permission_not_its_place() {
        let camera = entry("https://example.com", Capability::Camera);
        let identifier = permission_identifier(camera.capability, &camera.site);
        assert!(names_permission(&identifier, &camera));
        // An answer added before it in the list is not the one forgotten.
        assert!(!names_permission(
            &identifier,
            &entry("https://example.com", Capability::Microphone)
        ));
        assert!(!names_permission(
            &identifier,
            &entry("https://example.org", Capability::Camera)
        ));
    }
}
