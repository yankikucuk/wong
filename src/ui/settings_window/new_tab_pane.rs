//! The New Tab Page sub-page of Tabs (decision 65/5): switches for the
//! page's clock, favourites and recently visited sites. The search field
//! is always on the page, so with every switch off it is all the page
//! holds; the note under the switches says so.
//!
//! The rules live in `model::new_tab_page`; this file shows and stores.

use super::form::note_row;
use super::*;
use crate::model::new_tab_page::{NewTabSections, Part};

/// The identifiers of the sub-page's switches, read by
/// `newTabSectionToggled:`.
const CLOCK: &str = "clock";
const FAVOURITES: &str = "favourites";
const RECENT: &str = "recent";

/// What the page shows, as the New Tab Page row's value
/// ("Clock, Search, Favourites").
pub(super) fn summary(sections: NewTabSections) -> String {
    sections
        .parts()
        .into_iter()
        .map(|part| {
            text(match part {
                Part::Clock => Text::SettingsNewTabClock,
                Part::Search => Text::SettingsNewTabSearch,
                Part::Favourites => Text::SettingsNewTabFavourites,
                Part::Recent => Text::SettingsNewTabRecent,
            })
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl SettingsWindowController {
    /// The sub-page's one section: a switch per part and the note.
    pub(super) fn new_tab_pane(&self, content: &mut PaneContent, mtm: MainThreadMarker) {
        let sections = settings::new_tab_sections();
        let switch_row = |title: Text, subtitle: Text, on: bool, identifier: &str| {
            Row::new(text(title))
                .with_subtitle(text(subtitle))
                .with_trailing(self.switch(
                    text(title),
                    on,
                    sel!(newTabSectionToggled:),
                    Some(identifier),
                    mtm,
                ))
                .build(CONTENT_WIDTH, mtm)
        };
        content.card(vec![
            switch_row(
                Text::SettingsNewTabClock,
                Text::SettingsNewTabClockNote,
                sections.clock,
                CLOCK,
            ),
            switch_row(
                Text::SettingsNewTabFavourites,
                Text::SettingsNewTabFavouritesNote,
                sections.favourites,
                FAVOURITES,
            ),
            switch_row(
                Text::SettingsNewTabRecent,
                Text::SettingsNewTabRecentNote,
                sections.recent,
                RECENT,
            ),
            note_row(Text::SettingsNewTabSearchNote, mtm),
        ]);
    }

    /// A switch of the sub-page changed: `part` is its identifier.
    /// New tab pages show the change the next time they are shown.
    pub(super) fn toggle_new_tab_section(&self, part: &str, on: bool) {
        let mut sections = settings::new_tab_sections();
        match part {
            CLOCK => sections.clock = on,
            FAVOURITES => sections.favourites = on,
            RECENT => sections.recent = on,
            _ => return,
        }
        settings::set_new_tab_sections(sections);
        self.rebuild();
    }
}
