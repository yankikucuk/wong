//! What the new tab page shows (project decision 65/5): a clock, the
//! search field and favourites, each of the clock and favourites
//! switchable off in Settings, plus the recently visited sites that stay
//! off until switched on (decision 55). The search field is always
//! shown, so with the others off it is all the page holds.
//!
//! Also the clock's format: the 24-hour or 12-hour clock the Mac uses,
//! read from the system's hour pattern; and the search field's hints:
//! the address field's shortcut and the first search shortcuts.
//!
//! Pure and tested; `services::settings` stores the choices and
//! `services::internal_pages` hands them to the page.

use crate::model::search_shortcuts::{SearchShortcuts, WindowScope};
use crate::model::shortcuts::{Overrides, Shortcut};

/// The parts of the new tab page that can be switched off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewTabSections {
    /// The time, large, above the search field.
    pub clock: bool,
    /// The top-level bookmarks as one row of tiles.
    pub favourites: bool,
    /// One chip per recently visited site.
    pub recent: bool,
}

impl Default for NewTabSections {
    /// A clock, the search field and favourites; recent sites off
    /// (decisions 55 and 65/5).
    fn default() -> NewTabSections {
        NewTabSections {
            clock: true,
            favourites: true,
            recent: false,
        }
    }
}

/// How a section's choice is stored: a word, so `defaults read` shows it.
pub const STORED_ON: &str = "on";
/// See [`STORED_ON`].
pub const STORED_OFF: &str = "off";

/// One part of the page, in the order the page shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Clock,
    Search,
    Favourites,
    Recent,
}

impl NewTabSections {
    /// The choices as stored: each `None` (never chosen) takes the
    /// default, anything but [`STORED_ON`] or [`STORED_OFF`] too.
    pub fn from_stored(
        clock: Option<&str>,
        favourites: Option<&str>,
        recent: Option<&str>,
    ) -> NewTabSections {
        let defaults = NewTabSections::default();
        NewTabSections {
            clock: read(clock, defaults.clock),
            favourites: read(favourites, defaults.favourites),
            recent: read(recent, defaults.recent),
        }
    }

    /// How `shown` is stored.
    pub fn stored(shown: bool) -> &'static str {
        if shown { STORED_ON } else { STORED_OFF }
    }

    /// The parts the page shows, in its order. The search field is
    /// always among them.
    pub fn parts(&self) -> Vec<Part> {
        let mut parts = Vec::new();
        if self.clock {
            parts.push(Part::Clock);
        }
        parts.push(Part::Search);
        if self.favourites {
            parts.push(Part::Favourites);
        }
        if self.recent {
            parts.push(Part::Recent);
        }
        parts
    }

    /// The choices after the page's own Customise card sent `favourites`
    /// and `recent`, and `clock` when it knows about the clock. A page
    /// that does not send the clock leaves it as it was.
    pub fn with_page_choices(self, clock: Option<bool>, favourites: bool, recent: bool) -> Self {
        NewTabSections {
            clock: clock.unwrap_or(self.clock),
            favourites,
            recent,
        }
    }
}

/// A stored word as a choice, `default` when it is missing or unknown.
fn read(stored: Option<&str>, default: bool) -> bool {
    match stored {
        Some(STORED_ON) => true,
        Some(STORED_OFF) => false,
        _ => default,
    }
}

/// The clock the Mac shows the time with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockFormat {
    /// 00:00 to 23:59.
    TwentyFourHour,
    /// 12:00 AM to 11:59 PM (or the language's own marks).
    TwelveHour,
}

impl ClockFormat {
    /// The format of a system hour pattern, as `NSDateFormatter` gives
    /// it for the template "j" in the current locale ("HH", "h a",
    /// "a h", "H 'h'"): `h` or `K` mean a 12-hour clock, `H` or `k` a
    /// 24-hour one. Quoted text is literal and is skipped. A pattern with
    /// no hour at all counts as 24-hour, the more common clock.
    pub fn from_hour_pattern(pattern: &str) -> ClockFormat {
        let mut quoted = false;
        for character in pattern.chars() {
            match character {
                '\'' => quoted = !quoted,
                'h' | 'K' if !quoted => return ClockFormat::TwelveHour,
                'H' | 'k' if !quoted => return ClockFormat::TwentyFourHour,
                _ => {}
            }
        }
        ClockFormat::TwentyFourHour
    }

    /// Whether the page should format the time with a 12-hour clock.
    pub fn is_twelve_hour(self) -> bool {
        self == ClockFormat::TwelveHour
    }
}

/// The menu command that focuses the address field (File > Open
/// Location, `app::main_menu`), as the shortcut overrides name it.
pub const ADDRESS_FIELD_COMMAND: &str = "focusAddressField:";

/// The address field's built-in shortcut, ⌘L (`app::main_menu`).
pub fn default_address_field_shortcut() -> Shortcut {
    Shortcut {
        key: "l".to_string(),
        command: true,
        ..Shortcut::default()
    }
}

/// The keycap the search field shows: the address field's shortcut as
/// the user has it. The built-in ⌘L unless they changed it, nothing when
/// they removed it, so the page never names keys that do nothing.
pub fn address_field_keys(overrides: &Overrides) -> Option<String> {
    match overrides.get(ADDRESS_FIELD_COMMAND) {
        Some(changed) => changed.as_ref().map(Shortcut::display),
        None => Some(default_address_field_shortcut().display()),
    }
}

/// How many search shortcuts the search field shows as hints.
pub const SEARCH_SHORTCUT_HINTS: usize = 3;

/// The search shortcuts the search field shows as hints (`!w !yt !ddg`):
/// the first switched-on ones that apply in every window. The page does
/// not know its window's workspace, so it names only shortcuts that work
/// wherever it is shown, private windows included.
pub fn search_shortcut_hints(shortcuts: &SearchShortcuts) -> Vec<String> {
    shortcuts
        .active_for(&WindowScope::Private)
        .iter()
        .take(SEARCH_SHORTCUT_HINTS)
        .map(|shortcut| shortcut.typed_trigger())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_field_shows_the_address_fields_shortcut_as_the_user_has_it() {
        let mut overrides = Overrides::default();
        assert_eq!(address_field_keys(&overrides).as_deref(), Some("⌘L"));
        let changed = Shortcut {
            key: "k".to_string(),
            command: true,
            shift: true,
            ..Shortcut::default()
        };
        overrides.set(
            ADDRESS_FIELD_COMMAND,
            Some(changed),
            Some(&default_address_field_shortcut()),
        );
        assert_eq!(address_field_keys(&overrides).as_deref(), Some("⇧⌘K"));
        overrides.set(
            ADDRESS_FIELD_COMMAND,
            None,
            Some(&default_address_field_shortcut()),
        );
        assert_eq!(address_field_keys(&overrides), None);
    }

    #[test]
    fn the_search_field_hints_at_the_first_shortcuts_that_work_everywhere() {
        let mut shortcuts = SearchShortcuts::stock(crate::localization::Language::English);
        let everywhere = shortcuts.active_for(&WindowScope::Private);
        let expected: Vec<String> = everywhere
            .iter()
            .take(SEARCH_SHORTCUT_HINTS)
            .map(|shortcut| shortcut.typed_trigger())
            .collect();
        assert_eq!(search_shortcut_hints(&shortcuts), expected);
        assert_eq!(expected[0], "!w");
        // A shortcut tied to a container is not named, nor one switched off.
        shortcuts.list[0].containers = Some(vec!["work".to_string()]);
        let first_id = shortcuts.list[1].id.clone();
        shortcuts
            .set_enabled(&first_id, false)
            .expect("a built-in can be switched off");
        let hints = search_shortcut_hints(&shortcuts);
        assert!(!hints.contains(&"!w".to_string()));
        assert!(!hints.contains(&shortcuts.list[1].typed_trigger()));
        assert_eq!(hints.len(), SEARCH_SHORTCUT_HINTS);
    }

    #[test]
    fn by_default_the_page_shows_a_clock_search_and_favourites() {
        let sections = NewTabSections::default();
        assert_eq!(
            sections.parts(),
            [Part::Clock, Part::Search, Part::Favourites]
        );
        assert_eq!(NewTabSections::from_stored(None, None, None), sections);
    }

    #[test]
    fn stored_words_round_trip() {
        for clock in [true, false] {
            for favourites in [true, false] {
                for recent in [true, false] {
                    let stored = NewTabSections::from_stored(
                        Some(NewTabSections::stored(clock)),
                        Some(NewTabSections::stored(favourites)),
                        Some(NewTabSections::stored(recent)),
                    );
                    assert_eq!(
                        stored,
                        NewTabSections {
                            clock,
                            favourites,
                            recent
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn unknown_words_fall_back_to_the_defaults() {
        assert_eq!(
            NewTabSections::from_stored(Some("yes"), Some(""), Some("ON")),
            NewTabSections::default()
        );
    }

    #[test]
    fn with_the_clock_and_favourites_off_only_the_search_field_remains() {
        let sections = NewTabSections {
            clock: false,
            favourites: false,
            recent: false,
        };
        assert_eq!(sections.parts(), [Part::Search]);
        assert_ne!(NewTabSections::default().parts(), [Part::Search]);
        // Recent sites switched on keep the page from being search only.
        assert_eq!(
            NewTabSections {
                recent: true,
                ..sections
            }
            .parts(),
            [Part::Search, Part::Recent]
        );
    }

    #[test]
    fn the_search_field_is_always_a_part() {
        for clock in [true, false] {
            for favourites in [true, false] {
                for recent in [true, false] {
                    let sections = NewTabSections {
                        clock,
                        favourites,
                        recent,
                    };
                    assert!(sections.parts().contains(&Part::Search));
                }
            }
        }
    }

    #[test]
    fn the_pages_customise_card_keeps_the_clock_unless_it_sends_it() {
        let sections = NewTabSections::default();
        let changed = sections.with_page_choices(None, false, true);
        assert!(changed.clock);
        assert!(!changed.favourites);
        assert!(changed.recent);
        assert!(!sections.with_page_choices(Some(false), true, false).clock);
    }

    #[test]
    fn hour_patterns_tell_the_clock() {
        assert_eq!(
            ClockFormat::from_hour_pattern("HH"),
            ClockFormat::TwentyFourHour
        );
        assert_eq!(
            ClockFormat::from_hour_pattern("H"),
            ClockFormat::TwentyFourHour
        );
        assert_eq!(
            ClockFormat::from_hour_pattern("h a"),
            ClockFormat::TwelveHour
        );
        assert_eq!(
            ClockFormat::from_hour_pattern("a h"),
            ClockFormat::TwelveHour
        );
        assert_eq!(
            ClockFormat::from_hour_pattern("K a"),
            ClockFormat::TwelveHour
        );
        assert_eq!(
            ClockFormat::from_hour_pattern("kk"),
            ClockFormat::TwentyFourHour
        );
        // Quoted words are literal: "'h'" is the letter, not an hour.
        assert_eq!(
            ClockFormat::from_hour_pattern("H 'h'"),
            ClockFormat::TwentyFourHour
        );
        assert_eq!(
            ClockFormat::from_hour_pattern("'heure' h a"),
            ClockFormat::TwelveHour
        );
        assert_eq!(
            ClockFormat::from_hour_pattern(""),
            ClockFormat::TwentyFourHour
        );
        assert!(ClockFormat::TwelveHour.is_twelve_hour());
        assert!(!ClockFormat::TwentyFourHour.is_twelve_hour());
    }
}
