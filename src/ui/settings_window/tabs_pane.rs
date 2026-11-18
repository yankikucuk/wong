//! The Tabs pane: the tab layout and density as thumbnail tiles, how the
//! sidebar hides, ⌃Tab, sleeping tabs and tab previews, the row that
//! opens the New Tab Page sub-page, and site routes (ADR 0040).

use super::form::{empty_row, note_row};
use super::*;
use crate::model::option_preview::Preview;
use crate::ui::design::choice_tiles::{self, TileOption};
use crate::ui::design::icon_tiles;

/// The tab layout's tiles in the order shown: the default first.
pub(super) const TAB_LAYOUT_CARDS: [(TabLayout, Preview, Text); 2] = [
    (
        TabLayout::Sidebar,
        Preview::TabsInSidebar,
        Text::SettingsTabsSidebar,
    ),
    (TabLayout::Top, Preview::TabsOnTop, Text::SettingsTabsTop),
];

/// The tiles' width inside their card.
const TILES_WIDTH: f64 = CONTENT_WIDTH - 2.0 * space::CARD_INSET;

impl SettingsWindowController {
    /// The pane's sections.
    pub(super) fn tabs_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        content.section(text(Text::SettingsTabLayout));
        content.card(vec![self.tab_layout_tiles(mtm)]);
        content.section(text(Text::SettingsDensity));
        content.card(vec![
            self.density_tiles(mtm),
            note_row(Text::SettingsDensityNote, mtm),
        ]);
        content.section(text(Text::SettingsSectionBehaviour));
        content.card(vec![
            self.popup_row(
                Text::SettingsHideSidebar,
                None,
                self.sidebar_hiding_popup(mtm),
                mtm,
            ),
            self.popup_row(
                Text::SettingsControlTab,
                None,
                self.control_tab_popup(mtm),
                mtm,
            ),
            self.popup_row(
                Text::SettingsSleepTabs,
                Some(Text::SettingsSleepTabsNote),
                self.sleep_tabs_popup(mtm),
                mtm,
            ),
            self.switch_row(
                text(Text::SettingsTabPreviewsSwitch),
                Some(Text::SettingsTabPreviewsNote),
                settings::tab_previews(),
                sel!(tabPreviewsToggled:),
                mtm,
            ),
        ]);
        content.card(vec![self.new_tab_page_row(mtm)]);
        content.section(text(Text::SettingsSiteRoutes));
        content.card(self.site_routes_rows(mtm));
    }

    /// The tab layout as two thumbnail tiles, each a miniature of the
    /// window on a wallpaper (decision 65/1A). A tile's position is the
    /// index into [`TAB_LAYOUT_CARDS`].
    fn tab_layout_tiles(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let options = TAB_LAYOUT_CARDS.map(|(_, preview, name)| TileOption {
            preview,
            name: text(name),
        });
        let chosen = TAB_LAYOUT_CARDS
            .iter()
            .position(|(layout, _, _)| *layout == settings::tab_layout())
            .unwrap_or(0);
        let tiles = choice_tiles::tile_row(
            &options,
            chosen,
            text(Text::SettingsTabLayout).trim_end_matches(':'),
            sel!(tabLayoutChanged:),
            self,
            TILES_WIDTH,
            mtm,
        );
        grouped::content_row(&tiles, CONTENT_WIDTH, space::MEDIUM, mtm)
    }

    /// Airy (default) or Compact density (decision 50) as two thumbnail
    /// tiles showing how tall the rows are. The second tile is Compact.
    fn density_tiles(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let tiles = choice_tiles::tile_row(
            &[
                TileOption {
                    preview: Preview::DensityAiry,
                    name: text(Text::SettingsDensityAiry),
                },
                TileOption {
                    preview: Preview::DensityCompact,
                    name: text(Text::SettingsDensityCompact),
                },
            ],
            usize::from(settings::compact_density()),
            text(Text::SettingsDensity).trim_end_matches(':'),
            sel!(densityChanged:),
            self,
            TILES_WIDTH,
            mtm,
        );
        grouped::content_row(&tiles, CONTENT_WIDTH, space::MEDIUM, mtm)
    }

    /// What hiding the sidebar does: hide it completely, or narrow it to
    /// the icon rail (decision 50).
    fn sidebar_hiding_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        self.popup(
            &[
                text(Text::SettingsHideSidebarFully),
                text(Text::SettingsHideSidebarToRail),
            ],
            usize::from(settings::sidebar_hides_to_rail()),
            sel!(sidebarHidingChanged:),
            mtm,
        )
    }

    /// What ⌃Tab steps through: recently used tabs (the list) or tabs in
    /// order (decision 50).
    fn control_tab_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        self.popup(
            &[
                text(Text::SettingsControlTabRecent),
                text(Text::SettingsControlTabOrder),
            ],
            usize::from(settings::control_tab_in_tab_order()),
            sel!(controlTabOrderChanged:),
            mtm,
        )
    }

    /// The navigation row that opens the New Tab Page sub-page, with what
    /// the page shows as its value.
    fn new_tab_page_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let tile = icon_tiles::gradient_tile(
            Pane::NewTabPage.symbol(),
            palette::ramp_step(
                Pane::NewTabPage.sidebar_position(),
                Pane::in_sidebar().len(),
            ),
            mtm,
        );
        let (row, _) = grouped::navigation_row(
            tile,
            text(Text::SettingsNewTabPage),
            &new_tab_pane::summary(settings::new_tab_sections()),
            sel!(openNewTabPageOptions:),
            self,
            CONTENT_WIDTH,
            mtm,
        );
        row
    }

    /// Site routing (decision 39): one row per "site → workspace" with
    /// Remove, or a line saying there is none; then the note on how to
    /// add one.
    fn site_routes_rows(&self, mtm: MainThreadMarker) -> Vec<Retained<NSView>> {
        let workspaces = settings::workspaces();
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for route in settings::site_routes().list {
            let workspace = workspaces
                .get(&route.workspace)
                .map(|workspace| workspace.name.clone())
                .unwrap_or_default();
            let (remove_button, remove) =
                self.row_button(text(Text::SettingsRemove), sel!(removeSiteRoute:), mtm);
            remove.setIdentifier(Some(&NSString::from_str(&route.domain)));
            name_row_button(&remove, Text::SettingsRemove, &route.domain);
            rows.push(self.item_row(
                &format!("{} → {workspace}", route.domain),
                None,
                vec![remove_button],
                mtm,
            ));
        }
        if rows.is_empty() {
            rows.push(empty_row(Text::SettingsNoSites, mtm));
        }
        rows.push(note_row(Text::SettingsSiteRoutesNote, mtm));
        rows
    }

    /// The pop-up of how soon unused tabs sleep (decision 39).
    fn sleep_tabs_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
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
        self.popup(&labels, current, sel!(sleepTabsChanged:), mtm)
    }
}
