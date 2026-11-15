//! The Websites pane: autoplay, the JSON viewer, location, remembered
//! permissions and site looks (Boosts and Zaps).

use super::*;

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
