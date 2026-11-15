//! The Websites pane: autoplay, the JSON viewer, location, remembered
//! permissions and site looks (Boosts and Zaps).

use super::*;

impl SettingsWindowController {
    /// "Don't start videos with sound by themselves" with its note.
    pub(super) fn autoplay_checkbox(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let checkbox = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsBlockAutoplay)),
                Some(self),
                Some(sel!(autoplayToggled:)),
                mtm,
            )
        };
        checkbox.setState(if settings::block_autoplay_with_sound() {
            objc2_app_kit::NSControlStateValueOn
        } else {
            objc2_app_kit::NSControlStateValueOff
        });
        stacked(
            vec![into_view(checkbox), note(Text::SettingsAutoplayNote, mtm)],
            mtm,
        )
    }

    /// Whether JSON pages and files are shown formatted (decision 48).
    pub(super) fn format_json_checkbox(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let checkbox = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsFormatJson)),
                Some(self),
                Some(sel!(formatJsonToggled:)),
                mtm,
            )
        };
        checkbox.setState(if settings::format_json() {
            objc2_app_kit::NSControlStateValueOn
        } else {
            objc2_app_kit::NSControlStateValueOff
        });
        stacked(
            vec![into_view(checkbox), note(Text::SettingsFormatJsonNote, mtm)],
            mtm,
        )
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
            let label = NSTextField::labelWithString(
                &NSString::from_str(&format!("{site} — {}", parts.join(", "))),
                mtm,
            );
            let remove = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(Text::SettingsRemove)),
                    Some(self),
                    Some(sel!(removeSiteLook:)),
                    mtm,
                )
            };
            remove.setIdentifier(Some(&NSString::from_str(&site)));
            remove.setControlSize(objc2_app_kit::NSControlSize::Small);
            name_row_button(&remove, Text::SettingsRemove, &site);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&remove);
            rows.push(Retained::into_super(row));
        }
        if rows.is_empty() {
            rows.push(into_view(NSTextField::labelWithString(
                &NSString::from_str(text(Text::SettingsNoSites)),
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
                let label = NSTextField::labelWithString(&NSString::from_str(&description), mtm);
                let forget = unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &NSString::from_str(text(Text::SettingsForget)),
                        Some(self),
                        Some(sel!(forgetSitePermission:)),
                        mtm,
                    )
                };
                forget.setTag(index as isize);
                name_row_button(&forget, Text::SettingsForget, &description);
                forget.setControlSize(objc2_app_kit::NSControlSize::Small);
                let row = NSStackView::new(mtm);
                row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                row.setSpacing(space::SMALL);
                row.addArrangedSubview(&label);
                row.addArrangedSubview(&forget);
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
