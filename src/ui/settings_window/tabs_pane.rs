//! The Tabs pane: tab layout, density, sleeping tabs and site routes.

use super::*;

impl SettingsWindowController {
    pub(super) fn tab_layout_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let tabs = self.popup(
            &[text(Text::SettingsTabsTop), text(Text::SettingsTabsSidebar)],
            match settings::tab_layout() {
                TabLayout::Top => 0,
                TabLayout::Sidebar => 1,
            },
            sel!(tabLayoutChanged:),
            mtm,
        );
        into_view(tabs)
    }

    /// Airy (default) or Compact density (decision 50), with a note that
    /// open windows only fully change once reopened.
    pub(super) fn density_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let popup = self.popup(
            &[
                text(Text::SettingsDensityAiry),
                text(Text::SettingsDensityCompact),
            ],
            usize::from(settings::compact_density()),
            sel!(densityChanged:),
            mtm,
        );
        stacked(
            vec![into_view(popup), note(Text::SettingsDensityNote, mtm)],
            mtm,
        )
    }

    /// What hiding the sidebar does: hide it completely, or narrow it to
    /// the icon rail (decision 50).
    pub(super) fn sidebar_hiding_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let popup = self.popup(
            &[
                text(Text::SettingsHideSidebarFully),
                text(Text::SettingsHideSidebarToRail),
            ],
            usize::from(settings::sidebar_hides_to_rail()),
            sel!(sidebarHidingChanged:),
            mtm,
        );
        into_view(popup)
    }

    /// What ⌃Tab steps through: recently used tabs (the list) or tabs in
    /// order (decision 50).
    pub(super) fn control_tab_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let popup = self.popup(
            &[
                text(Text::SettingsControlTabRecent),
                text(Text::SettingsControlTabOrder),
            ],
            usize::from(settings::control_tab_in_tab_order()),
            sel!(controlTabOrderChanged:),
            mtm,
        );
        into_view(popup)
    }

    /// Site routing (decision 39): "site → workspace" with Remove, or a
    /// note on how to add one.
    pub(super) fn site_routes_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let workspaces = settings::workspaces();
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for route in settings::site_routes().list {
            let workspace = workspaces
                .get(&route.workspace)
                .map(|workspace| workspace.name.clone())
                .unwrap_or_default();
            let label = NSTextField::labelWithString(
                &NSString::from_str(&format!("{} → {workspace}", route.domain)),
                mtm,
            );
            let remove = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(Text::SettingsRemove)),
                    Some(self),
                    Some(sel!(removeSiteRoute:)),
                    mtm,
                )
            };
            remove.setIdentifier(Some(&NSString::from_str(&route.domain)));
            remove.setControlSize(objc2_app_kit::NSControlSize::Small);
            name_row_button(&remove, Text::SettingsRemove, &route.domain);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&remove);
            rows.push(Retained::into_super(row));
        }
        if rows.is_empty() {
            let empty =
                controls::secondary_label(text(Text::SettingsNoSites), type_size::BODY, mtm);
            rows.push(into_view(empty));
        }
        rows.push(note(Text::SettingsSiteRoutesNote, mtm));
        stacked(rows, mtm)
    }

    /// "Sleep tabs:" pop-up with a note (decision 39).
    pub(super) fn sleep_tabs_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        use crate::model::tab_sleep::SleepAfter;
        let labels: Vec<&str> = SleepAfter::CHOICES
            .iter()
            .map(|choice| {
                text(match choice {
                    SleepAfter::Never => Text::SleepNever,
                    SleepAfter::Minutes(15) => Text::SleepAfter15,
                    SleepAfter::Minutes(60) => Text::SleepAfter60,
                    SleepAfter::Minutes(120) => Text::SleepAfter120,
                    SleepAfter::Minutes(_) => Text::SleepAfter30,
                })
            })
            .collect();
        let current = SleepAfter::CHOICES
            .iter()
            .position(|choice| *choice == settings::sleep_tabs_after())
            .unwrap_or(2);
        let popup = self.popup(&labels, current, sel!(sleepTabsChanged:), mtm);
        stacked(
            vec![into_view(popup), note(Text::SettingsSleepTabsNote, mtm)],
            mtm,
        )
    }
}
