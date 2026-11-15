//! The panes of the Settings window (project decision 40): one per
//! category, chosen from the window's toolbar like macOS's own settings
//! windows. Pure and tested; `settings_window` builds each pane's rows.

use crate::localization::Text;

/// One Settings pane, in toolbar order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    /// Language, search engine, default browser.
    #[default]
    General,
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
    pub const ALL: [Pane; 7] = [
        Pane::General,
        Pane::Tabs,
        Pane::Websites,
        Pane::Privacy,
        Pane::Containers,
        Pane::Extensions,
        Pane::Shortcuts,
    ];

    /// The toolbar item identifier.
    pub fn identifier(self) -> &'static str {
        match self {
            Pane::General => "wong.settings.general",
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

    /// The SF Symbol on the toolbar item.
    pub fn symbol(self) -> &'static str {
        match self {
            Pane::General => "gearshape",
            Pane::Tabs => "square.on.square",
            Pane::Websites => "globe",
            Pane::Privacy => "hand.raised",
            Pane::Containers => "shippingbox",
            Pane::Extensions => "puzzlepiece.extension",
            Pane::Shortcuts => "keyboard",
        }
    }

    /// How wide the Settings window is while the pane shows, in points.
    /// The form panes share one width; Shortcuts is wider, because its
    /// rows hold a command's name and several shortcuts side by side.
    pub fn window_width(self) -> f64 {
        match self {
            Pane::Shortcuts => 720.0,
            _ => 560.0,
        }
    }

    /// The toolbar label, also the window title while shown.
    pub fn title(self) -> Text {
        match self {
            Pane::General => Text::SettingsGeneral,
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
    fn only_the_shortcuts_pane_is_wider() {
        let form_width = Pane::General.window_width();
        for pane in Pane::ALL {
            if pane == Pane::Shortcuts {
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
