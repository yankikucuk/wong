//! The Websites pane: autoplay, the minimum font size, the JSON viewer,
//! location, remembered
//! permissions, per-site settings and site looks (Boosts and Zaps).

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

/// Widest a site setting's line gets, in points: what the control column
/// leaves beside the "Forget" button.
const SITE_SETTING_LABEL_WIDTH: f64 = 264.0;

/// The identifier of a "Forget" button made of `parts`.
fn site_setting_identifier(parts: &[&str]) -> String {
    parts.join(&IDENTIFIER_SEPARATOR.to_string())
}

impl SettingsWindowController {
    /// "Don't start videos with sound by themselves" with its note.
    pub(super) fn autoplay_switch(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let switch = self.switch_row(
            text(Text::SettingsBlockAutoplay),
            settings::block_autoplay_with_sound(),
            sel!(autoplayToggled:),
            None,
            mtm,
        );
        stacked(vec![switch, note(Text::SettingsAutoplayNote, mtm)], mtm)
    }

    /// The smallest size web pages may show text in (decision 57): off,
    /// or 9 to 24 points. The pop-up's items are in the order of
    /// `MinimumFontSize::choices`.
    pub(super) fn minimum_font_size_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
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
        let popup = self.popup(&titles, chosen, sel!(minimumFontSizeChanged:), mtm);
        stacked(
            vec![into_view(popup), note(Text::SettingsMinimumFontNote, mtm)],
            mtm,
        )
    }

    /// Whether JSON pages and files are shown formatted (decision 48).
    pub(super) fn format_json_switch(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let switch = self.switch_row(
            text(Text::SettingsFormatJson),
            settings::format_json(),
            sel!(formatJsonToggled:),
            None,
            mtm,
        );
        stacked(vec![switch, note(Text::SettingsFormatJsonNote, mtm)], mtm)
    }

    /// "Always refuse" (default) or "Ask" for location requests.
    pub(super) fn location_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let popup = self.popup(
            &[
                text(Text::SettingsLocationDeny),
                text(Text::SettingsLocationAsk),
            ],
            usize::from(settings::location_requests_allowed()),
            sel!(locationModeChanged:),
            mtm,
        );
        into_view(popup)
    }

    /// Boosted and zapped sites (decision 39): "site — Boost, 3 hidden"
    /// with Remove, or a note on how to add one.
    pub(super) fn site_looks_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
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
            let label = controls::label(
                &format!("{site} — {}", parts.join(", ")),
                type_size::BODY,
                Weight::Regular,
                mtm,
            );
            let (remove_chip, remove) =
                self.row_button(text(Text::SettingsRemove), sel!(removeSiteLook:), mtm);
            remove.setIdentifier(Some(&NSString::from_str(&site)));
            name_row_button(&remove, Text::SettingsRemove, &site);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&remove_chip);
            rows.push(Retained::into_super(row));
        }
        if rows.is_empty() {
            rows.push(into_view(controls::secondary_label(
                text(Text::SettingsNoSites),
                type_size::BODY,
                mtm,
            )));
        }
        rows.push(note(Text::SettingsSiteLooksNote, mtm));
        stacked(rows, mtm)
    }

    /// What was set for single sites (decision 57): one row per choice
    /// for pop-up windows, autoplay and JavaScript and per saved zoom
    /// level, each with "Forget", which puts the site back on the
    /// default. Open tabs follow at their next page.
    pub(super) fn site_settings_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let choices = settings::site_choices().entries().into_iter().map(|entry| {
            let site = crate::model::site_permissions::display_name(&entry.origin);
            let description = format!(
                "{site} — {}: {}",
                text(setting_name(entry.setting)),
                text(choice_name(entry.setting, entry.choice))
            );
            let identifier =
                site_setting_identifier(&[FORGET_CHOICE, entry.setting.code(), &entry.origin]);
            (description, identifier)
        });
        let zooms = settings::page_zooms().into_iter().map(|(site, level)| {
            let percent = format!("{:.0}", crate::model::zoom::sanitize(level) * 100.0);
            let description = format!(
                "{site} — {}: {}",
                text(Text::SiteZoom),
                text(Text::SiteZoomValue).replace("{percent}", &percent)
            );
            (description, site_setting_identifier(&[FORGET_ZOOM, &site]))
        });
        let mut rows: Vec<Retained<NSView>> = choices
            .chain(zooms)
            .map(|(description, identifier)| {
                let label = controls::label(&description, type_size::BODY, Weight::Regular, mtm);
                // A long origin is cut in its middle so "Forget" stays
                // inside the window; the tooltip has the whole line.
                label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
                label.setToolTip(Some(&NSString::from_str(&description)));
                label
                    .widthAnchor()
                    .constraintLessThanOrEqualToConstant(SITE_SETTING_LABEL_WIDTH)
                    .setActive(true);
                let (forget_chip, forget) =
                    self.row_button(text(Text::SettingsForget), sel!(forgetSiteSetting:), mtm);
                forget.setIdentifier(Some(&NSString::from_str(&identifier)));
                name_row_button(&forget, Text::SettingsForget, &description);
                let row = NSStackView::new(mtm);
                row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                row.setSpacing(space::SMALL);
                row.addArrangedSubview(&label);
                row.addArrangedSubview(&forget_chip);
                Retained::into_super(row)
            })
            .collect();
        if rows.is_empty() {
            rows.push(into_view(controls::secondary_label(
                text(Text::SettingsNoSites),
                type_size::BODY,
                mtm,
            )));
        }
        rows.push(note(Text::SettingsSiteSettingsNote, mtm));
        stacked(rows, mtm)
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

    /// One row per remembered camera/microphone answer, each with "Forget".
    pub(super) fn site_permissions_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let entries = settings::media_permissions();
        let mut rows: Vec<Retained<NSView>> = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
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
                let description = format!("{site} — {capability}: {decision}");
                let label = controls::label(&description, type_size::BODY, Weight::Regular, mtm);
                let (forget_chip, forget) =
                    self.row_button(text(Text::SettingsForget), sel!(forgetSitePermission:), mtm);
                forget.setTag(index as isize);
                name_row_button(&forget, Text::SettingsForget, &description);
                let row = NSStackView::new(mtm);
                row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                row.setSpacing(space::SMALL);
                row.addArrangedSubview(&label);
                row.addArrangedSubview(&forget_chip);
                Retained::into_super(row)
            })
            .collect();
        if rows.is_empty() {
            let empty =
                controls::secondary_label(text(Text::SettingsNoSites), type_size::BODY, mtm);
            rows.push(into_view(empty));
        }
        rows.push(note(Text::SettingsSitePermissionsNote, mtm));
        stacked(rows, mtm)
    }
}
