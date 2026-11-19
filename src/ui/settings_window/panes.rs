//! The panes of the Settings window (decisions 40 and 65/1A): one per
//! category, listed in the floating sidebar in groups, plus sub-pages
//! that a row of a pane opens (the new tab page's options). Also the
//! history the back and forward capsule walks through. Pure and tested;
//! `settings_window` builds each pane's sections.

use crate::localization::Text;

/// One Settings pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    /// Language, search engine, downloads, default browser, developer.
    #[default]
    General,
    /// Search shortcuts (decision 60d).
    Search,
    /// Tab layout, density, sleeping tabs, site routing.
    Tabs,
    /// A sub-page of Tabs: what the new tab page shows (decision 65/5).
    NewTabPage,
    /// What sites may do: autoplay, location, camera and microphone.
    Websites,
    /// Protection, history, live folders, website data.
    Privacy,
    /// Saved logins, the lock, "Never" sites, import (decision 80).
    Passwords,
    /// Separate cookie jars for workspaces, and their proxies.
    Containers,
    /// Web extensions.
    Extensions,
    /// Keyboard shortcuts of menu commands.
    Shortcuts,
}

/// A group of the sidebar: an optional header and its panes.
pub struct SidebarGroup {
    /// The group's header; the first group has none, as in LookAway.
    pub header: Option<Text>,
    /// The group's panes, top to bottom.
    pub panes: &'static [Pane],
}

/// The sidebar, top to bottom.
pub const SIDEBAR: [SidebarGroup; 4] = [
    SidebarGroup {
        header: None,
        panes: &[Pane::General],
    },
    SidebarGroup {
        header: Some(Text::SettingsGroupBrowsing),
        panes: &[Pane::Search, Pane::Tabs, Pane::Websites],
    },
    SidebarGroup {
        header: Some(Text::SettingsGroupPrivacy),
        panes: &[Pane::Privacy, Pane::Passwords, Pane::Containers],
    },
    SidebarGroup {
        header: Some(Text::SettingsGroupCustomisation),
        panes: &[Pane::Extensions, Pane::Shortcuts],
    },
];

impl Pane {
    /// Every pane, sub-pages included.
    pub const ALL: [Pane; 10] = [
        Pane::General,
        Pane::Search,
        Pane::Tabs,
        Pane::NewTabPage,
        Pane::Websites,
        Pane::Privacy,
        Pane::Passwords,
        Pane::Containers,
        Pane::Extensions,
        Pane::Shortcuts,
    ];

    /// The panes the sidebar lists, in its order; a sidebar row's tag is
    /// its place here.
    pub fn in_sidebar() -> Vec<Pane> {
        SIDEBAR
            .iter()
            .flat_map(|group| group.panes.iter().copied())
            .collect()
    }

    /// The name the shown pane is remembered under.
    pub fn identifier(self) -> &'static str {
        match self {
            Pane::General => "wong.settings.general",
            Pane::Search => "wong.settings.search",
            Pane::Tabs => "wong.settings.tabs",
            Pane::NewTabPage => "wong.settings.tabs.newtab",
            Pane::Websites => "wong.settings.websites",
            Pane::Privacy => "wong.settings.privacy",
            Pane::Passwords => "wong.settings.passwords",
            Pane::Containers => "wong.settings.containers",
            Pane::Extensions => "wong.settings.extensions",
            Pane::Shortcuts => "wong.settings.shortcuts",
        }
    }

    /// The pane remembered as `identifier`; `None` for a name no pane has
    /// (one saved by another version).
    pub fn from_identifier(identifier: &str) -> Option<Pane> {
        Pane::ALL
            .into_iter()
            .find(|pane| pane.identifier() == identifier)
    }

    /// The pane's title at the top of the window, also its name in the
    /// sidebar and the window's title.
    pub fn title(self) -> Text {
        match self {
            Pane::General => Text::SettingsGeneral,
            Pane::Search => Text::SettingsPaneSearch,
            Pane::Tabs => Text::SettingsPaneTabs,
            Pane::NewTabPage => Text::SettingsNewTabPage,
            Pane::Websites => Text::SettingsPaneWebsites,
            Pane::Privacy => Text::SettingsPrivacy,
            Pane::Passwords => Text::SettingsPanePasswords,
            Pane::Containers => Text::SettingsPaneContainers,
            Pane::Extensions => Text::SettingsPaneExtensions,
            Pane::Shortcuts => Text::SettingsPaneShortcuts,
        }
    }

    /// The SF Symbol on the pane's ramp-coloured tile.
    pub fn symbol(self) -> &'static str {
        match self {
            Pane::General => "gearshape.fill",
            Pane::Search => "magnifyingglass",
            Pane::Tabs => "square.on.square.fill",
            Pane::NewTabPage => "macwindow",
            Pane::Websites => "globe",
            Pane::Privacy => "hand.raised.fill",
            Pane::Passwords => "key.fill",
            Pane::Containers => "shippingbox.fill",
            Pane::Extensions => "puzzlepiece.extension.fill",
            Pane::Shortcuts => "command",
        }
    }

    /// The sidebar pane a sub-page belongs to, which stays selected in the
    /// sidebar while the sub-page shows; a sidebar pane is its own.
    pub fn sidebar_pane(self) -> Pane {
        match self {
            Pane::NewTabPage => Pane::Tabs,
            pane => pane,
        }
    }

    /// The pane's place in the sidebar, for its tile's ramp colour.
    pub fn sidebar_position(self) -> usize {
        let pane = self.sidebar_pane();
        Pane::in_sidebar()
            .iter()
            .position(|candidate| *candidate == pane)
            .unwrap_or(0)
    }
}

/// The panes visited, for the back and forward capsule: like a browser
/// tab's history, going to a new pane after going back drops the panes
/// ahead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneHistory {
    visited: Vec<Pane>,
    position: usize,
}

impl PaneHistory {
    /// The most panes kept: Settings is not browsed for long.
    pub const LIMIT: usize = 50;

    /// A history that starts at `pane`.
    pub fn new(pane: Pane) -> PaneHistory {
        PaneHistory {
            visited: vec![pane],
            position: 0,
        }
    }

    /// The pane shown.
    pub fn current(&self) -> Pane {
        self.visited[self.position]
    }

    /// Goes to `pane`. Going to the pane shown changes nothing.
    pub fn visit(&mut self, pane: Pane) {
        if pane == self.current() {
            return;
        }
        self.visited.truncate(self.position + 1);
        self.visited.push(pane);
        if self.visited.len() > PaneHistory::LIMIT {
            self.visited.remove(0);
        }
        self.position = self.visited.len() - 1;
    }

    /// Whether a pane was shown before this one.
    pub fn can_go_back(&self) -> bool {
        self.position > 0
    }

    /// Whether going back left a pane ahead.
    pub fn can_go_forward(&self) -> bool {
        self.position + 1 < self.visited.len()
    }

    /// Steps back; returns the pane now shown.
    pub fn back(&mut self) -> Pane {
        if self.can_go_back() {
            self.position -= 1;
        }
        self.current()
    }

    /// Steps forward; returns the pane now shown.
    pub fn forward(&mut self) -> Pane {
        if self.can_go_forward() {
            self.position += 1;
        }
        self.current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_unique_and_round_trip() {
        for pane in Pane::ALL {
            assert_eq!(Pane::from_identifier(pane.identifier()), Some(pane));
        }
        let mut identifiers: Vec<&str> = Pane::ALL.iter().map(|pane| pane.identifier()).collect();
        identifiers.sort_unstable();
        identifiers.dedup();
        assert_eq!(identifiers.len(), Pane::ALL.len());
        assert_eq!(Pane::from_identifier("elsewhere"), None);
    }

    #[test]
    fn the_sidebar_lists_every_pane_but_sub_pages_once() {
        let listed = Pane::in_sidebar();
        for pane in Pane::ALL {
            let times = listed
                .iter()
                .filter(|candidate| **candidate == pane)
                .count();
            if pane.sidebar_pane() == pane {
                assert_eq!(times, 1, "{pane:?}");
            } else {
                assert_eq!(times, 0, "{pane:?} is a sub-page");
            }
        }
        // Only the first group goes without a header.
        assert!(SIDEBAR[0].header.is_none());
        assert!(SIDEBAR[1..].iter().all(|group| group.header.is_some()));
    }

    #[test]
    fn a_sub_page_keeps_its_parent_selected_and_coloured() {
        assert_eq!(Pane::NewTabPage.sidebar_pane(), Pane::Tabs);
        assert_eq!(
            Pane::NewTabPage.sidebar_position(),
            Pane::Tabs.sidebar_position()
        );
        assert_eq!(Pane::General.sidebar_position(), 0);
    }

    #[test]
    fn history_goes_back_and_forward() {
        let mut history = PaneHistory::new(Pane::General);
        assert!(!history.can_go_back());
        assert!(!history.can_go_forward());
        history.visit(Pane::Tabs);
        history.visit(Pane::NewTabPage);
        assert_eq!(history.back(), Pane::Tabs);
        assert_eq!(history.back(), Pane::General);
        assert_eq!(history.back(), Pane::General);
        assert!(history.can_go_forward());
        assert_eq!(history.forward(), Pane::Tabs);
        assert_eq!(history.forward(), Pane::NewTabPage);
        assert_eq!(history.forward(), Pane::NewTabPage);
    }

    #[test]
    fn visiting_after_going_back_drops_the_panes_ahead() {
        let mut history = PaneHistory::new(Pane::General);
        history.visit(Pane::Tabs);
        history.visit(Pane::Privacy);
        history.back();
        history.visit(Pane::Shortcuts);
        assert!(!history.can_go_forward());
        assert_eq!(history.back(), Pane::Tabs);
        // The pane shown is not visited twice.
        history.visit(Pane::Tabs);
        assert!(history.can_go_forward());
    }

    #[test]
    fn history_is_bounded() {
        let mut history = PaneHistory::new(Pane::General);
        for step in 0..(PaneHistory::LIMIT * 2) {
            history.visit(if step % 2 == 0 {
                Pane::Tabs
            } else {
                Pane::Search
            });
        }
        let mut steps_back = 0;
        while history.can_go_back() {
            history.back();
            steps_back += 1;
        }
        assert_eq!(steps_back, PaneHistory::LIMIT - 1);
    }
}
