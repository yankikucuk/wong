//! The Tabs pane: tab layout, density, sleeping tabs, tab previews and
//! site routes.

use super::*;
use crate::model::option_preview::Preview;
use crate::ui::design::option_cards::{CardOption, OptionCards};

/// The tab layout's cards in the order shown: the default first.
pub(super) const TAB_LAYOUT_CARDS: [(TabLayout, Preview, Text); 2] = [
    (
        TabLayout::Sidebar,
        Preview::TabsInSidebar,
        Text::SettingsTabsSidebar,
    ),
    (TabLayout::Top, Preview::TabsOnTop, Text::SettingsTabsTop),
];

impl SettingsWindowController {
    /// Whether resting the pointer on a tab shows its preview card
    /// (decision 57; on by default), with a note on what the card holds
    /// and that its picture is not kept.
    pub(super) fn tab_previews_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let switch = self.switch_row(
            text(Text::SettingsTabPreviewsSwitch),
            settings::tab_previews(),
            sel!(tabPreviewsToggled:),
            None,
            mtm,
        );
        stacked(vec![switch, note(Text::SettingsTabPreviewsNote, mtm)], mtm)
    }

    /// The tab layout as two option cards, each with a drawn miniature
    /// of the window (decision 55, step S7). The card's position is the
    /// index into [`TAB_LAYOUT_CARDS`].
    pub(super) fn tab_layout_cards(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let options = TAB_LAYOUT_CARDS.map(|(_, preview, name)| CardOption {
            preview,
            name: text(name),
        });
        let chosen = TAB_LAYOUT_CARDS
            .iter()
            .position(|(layout, _, _)| *layout == settings::tab_layout())
            .unwrap_or(0);
        OptionCards::row(
            &options,
            chosen,
            text(Text::SettingsTabLayout).trim_end_matches(':'),
            sel!(tabLayoutChanged:),
            self,
            mtm,
        )
    }

    /// Airy (default) or Compact density (decision 50) as two option
    /// cards showing how tall the rows are, with a note that open windows
    /// only fully change once reopened. The second card is Compact.
    pub(super) fn density_cards(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let cards = OptionCards::row(
            &[
                CardOption {
                    preview: Preview::DensityAiry,
                    name: text(Text::SettingsDensityAiry),
                },
                CardOption {
                    preview: Preview::DensityCompact,
                    name: text(Text::SettingsDensityCompact),
                },
            ],
            usize::from(settings::compact_density()),
            text(Text::SettingsDensity).trim_end_matches(':'),
            sel!(densityChanged:),
            self,
            mtm,
        );
        stacked(vec![cards, note(Text::SettingsDensityNote, mtm)], mtm)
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
            let label = controls::label(
                &format!("{} → {workspace}", route.domain),
                type_size::BODY,
                Weight::Regular,
                mtm,
            );
            let (remove_chip, remove) =
                self.row_button(text(Text::SettingsRemove), sel!(removeSiteRoute:), mtm);
            remove.setIdentifier(Some(&NSString::from_str(&route.domain)));
            name_row_button(&remove, Text::SettingsRemove, &route.domain);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(space::SMALL);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&remove_chip);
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
