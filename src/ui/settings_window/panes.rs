//! The panes of the Settings window (project decision 40): one per
//! category, chosen from the picker at the top of the window. Pure and
//! tested; `settings_window` builds each pane's rows.

use crate::localization::Text;

/// One Settings pane, in the picker's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    /// Language, search engine, default browser.
    #[default]
    General,
    /// Search shortcuts (decision 60d).
    Search,
    /// Tab layout, sleeping tabs, site routing.
    Tabs,
    /// What sites may do: autoplay, location, camera and microphone.
    Websites,
    /// Protection, history, live folders, website data.
    Privacy,
    /// Separate cookie jars for workspaces.
    Containers,
    /// Web extensions.
    Extensions,
    /// Keyboard shortcuts of menu commands.
    Shortcuts,
}

impl Pane {
    pub const ALL: [Pane; 8] = [
        Pane::General,
        Pane::Search,
        Pane::Tabs,
        Pane::Websites,
        Pane::Privacy,
        Pane::Containers,
        Pane::Extensions,
        Pane::Shortcuts,
    ];

    /// The name the shown pane is remembered under.
    pub fn identifier(self) -> &'static str {
        match self {
            Pane::General => "wong.settings.general",
            Pane::Search => "wong.settings.search",
            Pane::Tabs => "wong.settings.tabs",
            Pane::Websites => "wong.settings.websites",
            Pane::Privacy => "wong.settings.privacy",
            Pane::Containers => "wong.settings.containers",
            Pane::Extensions => "wong.settings.extensions",
            Pane::Shortcuts => "wong.settings.shortcuts",
        }
    }

    pub fn from_identifier(identifier: &str) -> Option<Pane> {
        Pane::ALL
            .into_iter()
            .find(|pane| pane.identifier() == identifier)
    }

    /// How wide the Settings window is while the pane shows, in points.
    /// The form panes share one width; Shortcuts and Search are wider,
    /// because their rows hold a name and several things beside it.
    pub fn window_width(self) -> f64 {
        match self {
            Pane::Shortcuts | Pane::Search => 720.0,
            _ => 560.0,
        }
    }

    /// The pane's word in the picker, also the window title while shown.
    pub fn title(self) -> Text {
        match self {
            Pane::General => Text::SettingsGeneral,
            Pane::Search => Text::SettingsPaneSearch,
            Pane::Tabs => Text::SettingsPaneTabs,
            Pane::Websites => Text::SettingsPaneWebsites,
            Pane::Privacy => Text::SettingsPrivacy,
            Pane::Containers => Text::SettingsPaneContainers,
            Pane::Extensions => Text::SettingsPaneExtensions,
            Pane::Shortcuts => Text::SettingsPaneShortcuts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_list_panes_are_wider() {
        let form_width = Pane::General.window_width();
        for pane in Pane::ALL {
            if matches!(pane, Pane::Shortcuts | Pane::Search) {
                assert!(pane.window_width() > form_width);
            } else {
                assert_eq!(pane.window_width(), form_width, "{pane:?}");
            }
        }
    }

    #[test]
    fn identifiers_are_unique_and_round_trip() {
        for pane in Pane::ALL {
            assert_eq!(Pane::from_identifier(pane.identifier()), Some(pane));
        }
        let mut identifiers: Vec<&str> = Pane::ALL.iter().map(|pane| pane.identifier()).collect();
        identifiers.dedup();
        assert_eq!(identifiers.len(), Pane::ALL.len());
        assert_eq!(Pane::from_identifier("elsewhere"), None);
    }
}
