//! What the user set for single sites (project decision 57, ADR 0036
//! "Per-site settings"): pop-up windows, autoplay with sound and
//! JavaScript.
//!
//! Each setting has a default that holds for every site and is the
//! safer choice; a site stands apart from it only where the user chose
//! so in the site information panel:
//!
//! | Setting | Default | A site can be set to |
//! |---------|---------|----------------------|
//! | Pop-up windows | blocked unless the page opens them on a click | ask, allow |
//! | Autoplay with sound | as Settings > Websites says | allow, block |
//! | JavaScript | on | off |
//!
//! A choice belongs to an origin (scheme, host and port,
//! `site_permissions::origin`), like the permission answers. Choosing
//! the default again removes the entry: "Forget" and "back to the
//! default" are the same thing.
//!
//! Choices are stored in `NSUserDefaults` as
//! `"popups:https://example.com" = "allow"`, readable with `defaults
//! read`. A private window neither reads nor writes them: it starts from
//! the defaults and keeps what is changed in it in a [`SiteChoicesBook`]
//! of its own, in memory, until it closes. The rules are pure and
//! tested; `settings` does the storing and the window the applying.

use std::collections::BTreeMap;

/// A thing that can be set per site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Setting {
    PopUps,
    Autoplay,
    JavaScript,
}

impl Setting {
    /// Every setting; stored codes are looked up among them.
    pub const ALL: [Setting; 3] = [Setting::PopUps, Setting::Autoplay, Setting::JavaScript];

    /// The setting's stable name (stored and used as an identifier).
    pub fn code(self) -> &'static str {
        match self {
            Setting::PopUps => "popups",
            Setting::Autoplay => "autoplay",
            Setting::JavaScript => "javascript",
        }
    }

    /// The setting stored as `code`.
    pub fn from_code(code: &str) -> Option<Setting> {
        Setting::ALL
            .into_iter()
            .find(|setting| setting.code() == code)
    }

    /// The choices the setting offers, the default first.
    pub fn choices(self) -> &'static [Choice] {
        match self {
            Setting::PopUps => &[Choice::Block, Choice::Ask, Choice::Allow],
            Setting::Autoplay => &[Choice::Default, Choice::Allow, Choice::Block],
            Setting::JavaScript => &[Choice::Allow, Choice::Block],
        }
    }

    /// What holds for a site the user set nothing for.
    pub fn default_choice(self) -> Choice {
        self.choices()[0]
    }
}

/// Where a setting stands for a site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// What Settings says for every site (autoplay only).
    Default,
    /// Ask each time (pop-ups only).
    Ask,
    Allow,
    Block,
}

impl Choice {
    /// The choice's stable name (stored and used as an identifier).
    pub fn code(self) -> &'static str {
        match self {
            Choice::Default => "default",
            Choice::Ask => "ask",
            Choice::Allow => "allow",
            Choice::Block => "block",
        }
    }

    /// The choice stored as `code`; `None` for anything else.
    pub fn from_code(code: &str) -> Option<Choice> {
        [Choice::Default, Choice::Ask, Choice::Allow, Choice::Block]
            .into_iter()
            .find(|choice| choice.code() == code)
    }
}

/// One stored choice, as Settings lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The origin the choice is for.
    pub origin: String,
    /// What was set.
    pub setting: Setting,
    /// Never the setting's default: that is not stored.
    pub choice: Choice,
}

/// The storage key for an origin and setting.
pub fn key(origin: &str, setting: Setting) -> String {
    format!("{}:{origin}", setting.code())
}

/// Reads one stored key/value pair. Unknown settings, choices a setting
/// does not offer and a stored default are ignored, so a damaged entry
/// falls back to the default, never to something wider.
pub fn parse_entry(key: &str, value: &str) -> Option<Entry> {
    let (setting, origin) = key.split_once(':')?;
    let setting = Setting::from_code(setting)?;
    let choice = Choice::from_code(value)?;
    let is_offered = setting.choices().contains(&choice);
    (is_offered && choice != setting.default_choice() && !origin.is_empty()).then(|| Entry {
        origin: origin.to_string(),
        setting,
        choice,
    })
}

/// The choices that differ from the defaults, by origin and setting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiteChoicesBook {
    choices: BTreeMap<(String, Setting), Choice>,
}

impl SiteChoicesBook {
    /// The book the stored key/value pairs describe.
    pub fn from_stored(stored: &[(String, String)]) -> SiteChoicesBook {
        let mut book = SiteChoicesBook::default();
        for entry in stored
            .iter()
            .filter_map(|(key, value)| parse_entry(key, value))
        {
            book.choices
                .insert((entry.origin, entry.setting), entry.choice);
        }
        book
    }

    /// The key/value pairs to store, sorted.
    pub fn to_stored(&self) -> Vec<(String, String)> {
        self.entries()
            .iter()
            .map(|entry| {
                (
                    key(&entry.origin, entry.setting),
                    entry.choice.code().to_string(),
                )
            })
            .collect()
    }

    /// Where `setting` stands for `origin`: the user's choice, else the
    /// default. A page without a web origin (`None`) always has the
    /// defaults.
    pub fn choice(&self, origin: Option<&str>, setting: Setting) -> Choice {
        origin
            .and_then(|origin| self.choices.get(&(origin.to_string(), setting)))
            .copied()
            .unwrap_or_else(|| setting.default_choice())
    }

    /// Sets `setting` for `origin`. The default, and a choice the setting
    /// does not offer, remove the entry.
    pub fn set(&mut self, origin: &str, setting: Setting, choice: Choice) {
        let entry = (origin.to_string(), setting);
        if choice == setting.default_choice() || !setting.choices().contains(&choice) {
            self.choices.remove(&entry);
        } else {
            self.choices.insert(entry, choice);
        }
    }

    /// Every choice that differs from its default, sorted by origin.
    pub fn entries(&self) -> Vec<Entry> {
        self.choices
            .iter()
            .map(|((origin, setting), choice)| Entry {
                origin: origin.clone(),
                setting: *setting,
                choice: *choice,
            })
            .collect()
    }
}

/// What to do when a page wants a new window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopUpVerdict {
    /// Open it as a tab.
    Open,
    /// Do not open it; ask the user, and open the address when they
    /// agree.
    AskFirst,
}

/// Whether WebKit may let the scripts of a site with `choice` open
/// windows by themselves, without a click. While this is `false`, WebKit
/// stops such windows before wong hears of them, which is the default.
pub fn scripts_may_open_windows(choice: Choice) -> bool {
    matches!(choice, Choice::Ask | Choice::Allow)
}

/// Decides a new window WebKit asks about. `is_link_click` is true for a
/// link the user clicked (a link made to open in a new window); a window
/// a script opens is not one, and WebKit does not say whether a click
/// came before it. With "ask", every window a script opens is therefore
/// asked about. With "block", only windows opened on a click get this
/// far, and they open as tabs, as they always have.
pub fn pop_up_verdict(choice: Choice, is_link_click: bool) -> PopUpVerdict {
    if choice == Choice::Ask && !is_link_click {
        PopUpVerdict::AskFirst
    } else {
        PopUpVerdict::Open
    }
}

/// Whether media with sound must wait for a click on a site with
/// `choice`, given what Settings says for every site.
pub fn sound_needs_a_click(choice: Choice, blocked_in_settings: bool) -> bool {
    match choice {
        Choice::Allow => false,
        Choice::Block => true,
        _ => blocked_in_settings,
    }
}

/// Whether the page's own scripts run on a site with `choice`.
pub fn scripts_run(choice: Choice) -> bool {
    choice != Choice::Block
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOP: &str = "https://shop.example";

    #[test]
    fn the_defaults_are_the_safer_side() {
        let book = SiteChoicesBook::default();
        assert_eq!(book.choice(Some(SHOP), Setting::PopUps), Choice::Block);
        assert_eq!(book.choice(Some(SHOP), Setting::Autoplay), Choice::Default);
        assert_eq!(book.choice(Some(SHOP), Setting::JavaScript), Choice::Allow);
        assert!(!scripts_may_open_windows(Choice::Block));
        // Autoplay follows Settings, where sound is blocked by default.
        assert!(sound_needs_a_click(Choice::Default, true));
        assert!(!sound_needs_a_click(Choice::Default, false));
    }

    #[test]
    fn a_choice_is_kept_for_its_origin_only() {
        let mut book = SiteChoicesBook::default();
        book.set(SHOP, Setting::PopUps, Choice::Allow);
        assert_eq!(book.choice(Some(SHOP), Setting::PopUps), Choice::Allow);
        for other in [
            "https://www.shop.example",
            "http://shop.example",
            "https://shop.example:8443",
        ] {
            assert_eq!(
                book.choice(Some(other), Setting::PopUps),
                Choice::Block,
                "{other}"
            );
        }
        assert_eq!(book.choice(Some(SHOP), Setting::JavaScript), Choice::Allow);
        assert_eq!(book.choice(None, Setting::PopUps), Choice::Block);
    }

    #[test]
    fn choosing_the_default_again_forgets_the_entry() {
        let mut book = SiteChoicesBook::default();
        book.set(SHOP, Setting::JavaScript, Choice::Block);
        book.set(SHOP, Setting::Autoplay, Choice::Allow);
        assert_eq!(book.entries().len(), 2);
        book.set(SHOP, Setting::JavaScript, Choice::Allow);
        book.set(SHOP, Setting::Autoplay, Choice::Default);
        assert!(book.entries().is_empty());
        assert_eq!(book, SiteChoicesBook::default());
    }

    #[test]
    fn a_choice_the_setting_does_not_offer_is_not_kept() {
        let mut book = SiteChoicesBook::default();
        book.set(SHOP, Setting::JavaScript, Choice::Ask);
        book.set(SHOP, Setting::Autoplay, Choice::Ask);
        book.set(SHOP, Setting::PopUps, Choice::Default);
        assert!(book.entries().is_empty());
    }

    #[test]
    fn the_book_round_trips_through_storage() {
        let mut book = SiteChoicesBook::default();
        book.set(SHOP, Setting::PopUps, Choice::Ask);
        book.set("https://video.example", Setting::Autoplay, Choice::Block);
        book.set("http://192.168.1.1", Setting::JavaScript, Choice::Block);
        let stored = book.to_stored();
        assert!(stored.contains(&("popups:https://shop.example".to_string(), "ask".to_string())));
        assert!(stored.contains(&(
            "javascript:http://192.168.1.1".to_string(),
            "block".to_string()
        )));
        assert_eq!(SiteChoicesBook::from_stored(&stored), book);
    }

    #[test]
    fn damaged_entries_fall_back_to_the_default() {
        let stored: Vec<(String, String)> = [
            ("popups:https://a.example", "always"),
            ("cookies:https://a.example", "allow"),
            ("javascript:https://a.example", "ask"),
            ("popups:https://a.example", "block"),
            ("popups:", "allow"),
            ("popups", "allow"),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
        assert_eq!(
            SiteChoicesBook::from_stored(&stored),
            SiteChoicesBook::default()
        );
    }

    #[test]
    fn entries_are_listed_by_origin() {
        let mut book = SiteChoicesBook::default();
        book.set("https://b.example", Setting::PopUps, Choice::Allow);
        book.set("https://a.example", Setting::JavaScript, Choice::Block);
        book.set("https://a.example", Setting::PopUps, Choice::Ask);
        let listed: Vec<(String, Setting)> = book
            .entries()
            .into_iter()
            .map(|entry| (entry.origin, entry.setting))
            .collect();
        assert_eq!(
            listed,
            [
                ("https://a.example".to_string(), Setting::PopUps),
                ("https://a.example".to_string(), Setting::JavaScript),
                ("https://b.example".to_string(), Setting::PopUps),
            ]
        );
    }

    #[test]
    fn only_ask_sites_are_asked_and_never_about_a_clicked_link() {
        assert_eq!(pop_up_verdict(Choice::Ask, false), PopUpVerdict::AskFirst);
        assert_eq!(pop_up_verdict(Choice::Ask, true), PopUpVerdict::Open);
        for choice in [Choice::Allow, Choice::Block] {
            for is_link_click in [true, false] {
                assert_eq!(pop_up_verdict(choice, is_link_click), PopUpVerdict::Open);
            }
        }
        assert!(scripts_may_open_windows(Choice::Ask));
        assert!(scripts_may_open_windows(Choice::Allow));
    }

    #[test]
    fn a_site_choice_overrides_settings_for_sound_both_ways() {
        for blocked_in_settings in [true, false] {
            assert!(!sound_needs_a_click(Choice::Allow, blocked_in_settings));
            assert!(sound_needs_a_click(Choice::Block, blocked_in_settings));
        }
    }

    #[test]
    fn scripts_run_unless_switched_off() {
        assert!(scripts_run(Choice::Allow));
        assert!(!scripts_run(Choice::Block));
    }

    #[test]
    fn codes_round_trip() {
        for setting in Setting::ALL {
            assert_eq!(Setting::from_code(setting.code()), Some(setting));
            for choice in setting.choices() {
                assert_eq!(Choice::from_code(choice.code()), Some(*choice));
            }
        }
    }
}
