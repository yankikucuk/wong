//! Keyboard shortcuts the user changed (project decision 39), like Zen's
//! shortcut editor.
//!
//! Every menu command keeps its built-in shortcut unless the user set
//! another one or removed it; only those changes are stored. A command is
//! known by its menu action (and tag, for commands that share an action,
//! such as Tab 1…8). This module is the model: shortcuts, how they are
//! shown and stored, and the rules for a usable one. `menu_shortcuts`
//! applies it to the menu bar. Pure and tested.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One key with its modifiers, as a menu item's key equivalent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    /// The key's character without Shift (lowercase letters; AppKit's
    /// private-use characters for arrows and function keys).
    pub key: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub command: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shift: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub option: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub control: bool,
}

/// AppKit's private-use characters for special keys (`NSUpArrowFunctionKey`
/// and so on) and plain control characters, with the symbols menus show.
const SPECIAL_KEYS: [(char, &str); 15] = [
    ('\u{F700}', "↑"),
    ('\u{F701}', "↓"),
    ('\u{F702}', "←"),
    ('\u{F703}', "→"),
    ('\u{F729}', "↖"),
    ('\u{F72B}', "↘"),
    ('\u{F72C}', "⇞"),
    ('\u{F72D}', "⇟"),
    ('\u{F728}', "⌦"),
    ('\u{7F}', "⌫"),
    ('\u{8}', "⌫"),
    ('\r', "↩"),
    ('\u{3}', "⌤"),
    ('\t', "⇥"),
    (' ', "Space"),
];
const FUNCTION_KEY_F1: u32 = 0xF704;
const FUNCTION_KEY_F20: u32 = 0xF717;

impl Shortcut {
    /// "⌃⌥⇧⌘K", in the order macOS menus use.
    pub fn display(&self) -> String {
        let mut shown = String::new();
        for (on, symbol) in [
            (self.control, "⌃"),
            (self.option, "⌥"),
            (self.shift, "⇧"),
            (self.command, "⌘"),
        ] {
            if on {
                shown.push_str(symbol);
            }
        }
        shown.push_str(&key_symbol(&self.key));
        shown
    }

    /// A shortcut needs ⌘ or ⌃, or must be a function key: a bare letter
    /// or ⇧-letter would take typing away from pages and fields.
    pub fn is_usable(&self) -> bool {
        let mut characters = self.key.chars();
        let (Some(key), None) = (characters.next(), characters.next()) else {
            return false;
        };
        if key == '\u{1B}' {
            // Esc closes things everywhere; it stays free.
            return false;
        }
        self.command || self.control || is_function_key(key)
    }
}

fn is_function_key(key: char) -> bool {
    (FUNCTION_KEY_F1..=FUNCTION_KEY_F20).contains(&(key as u32))
}

/// How `key` reads in a menu: special keys as symbols, F-keys as "F5",
/// letters in upper case.
pub fn key_symbol(key: &str) -> String {
    let mut characters = key.chars();
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return key.to_uppercase();
    };
    if let Some((_, symbol)) = SPECIAL_KEYS
        .iter()
        .find(|(special, _)| *special == character)
    {
        return (*symbol).to_string();
    }
    if is_function_key(character) {
        return format!("F{}", character as u32 - FUNCTION_KEY_F1 + 1);
    }
    character.to_uppercase().collect()
}

/// The stored identity of a menu command: its action, plus the tag for
/// commands that share an action.
pub fn command_key(action: &str, tag: isize) -> String {
    if tag == 0 {
        action.to_string()
    } else {
        format!("{action}#{tag}")
    }
}

/// The user's changes: a new shortcut, or `None` for "no shortcut".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overrides {
    pub commands: BTreeMap<String, Option<Shortcut>>,
}

impl Overrides {
    pub fn from_json(json: Option<&str>) -> Overrides {
        json.and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The change for `command`, if the user made one.
    pub fn get(&self, command: &str) -> Option<&Option<Shortcut>> {
        self.commands.get(command)
    }

    /// Sets `command` to `shortcut`; the built-in one (`default`) removes
    /// the change instead of storing it.
    pub fn set(&mut self, command: &str, shortcut: Option<Shortcut>, default: Option<&Shortcut>) {
        if shortcut.as_ref() == default {
            self.commands.remove(command);
        } else {
            self.commands.insert(command.to_string(), shortcut);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(key: &str, command: bool, shift: bool) -> Shortcut {
        Shortcut {
            key: key.into(),
            command,
            shift,
            ..Shortcut::default()
        }
    }

    #[test]
    fn shortcuts_read_like_menus() {
        let all = Shortcut {
            key: "k".into(),
            command: true,
            shift: true,
            option: true,
            control: true,
        };
        assert_eq!(all.display(), "⌃⌥⇧⌘K");
        assert_eq!(shortcut("\u{F702}", true, false).display(), "⌘←");
        assert_eq!(shortcut("\u{F708}", false, false).display(), "F5");
        assert_eq!(shortcut(" ", true, false).display(), "⌘Space");
    }

    #[test]
    fn plain_keys_and_esc_are_not_usable() {
        assert!(shortcut("k", true, false).is_usable());
        assert!(!shortcut("k", false, true).is_usable());
        assert!(shortcut("\u{F704}", false, false).is_usable());
        assert!(!shortcut("\u{1B}", true, false).is_usable());
        assert!(!shortcut("", true, false).is_usable());
        let control = Shortcut {
            key: "\t".into(),
            control: true,
            ..Shortcut::default()
        };
        assert!(control.is_usable());
    }

    #[test]
    fn commands_with_shared_actions_get_their_tag() {
        assert_eq!(command_key("zoomIn:", 0), "zoomIn:");
        assert_eq!(command_key("selectTabByNumber:", 3), "selectTabByNumber:#3");
    }

    #[test]
    fn setting_the_built_in_shortcut_removes_the_change() {
        let built_in = shortcut("r", true, false);
        let mut overrides = Overrides::default();
        overrides.set(
            "reloadPage:",
            Some(shortcut("l", true, true)),
            Some(&built_in),
        );
        overrides.set("stopLoading:", None, Some(&shortcut(".", true, false)));
        let json = overrides.to_json();
        assert_eq!(Overrides::from_json(Some(&json)), overrides);
        assert_eq!(overrides.get("stopLoading:"), Some(&None));
        overrides.set("reloadPage:", Some(built_in.clone()), Some(&built_in));
        assert!(overrides.get("reloadPage:").is_none());
        assert_eq!(Overrides::from_json(Some("[")), Overrides::default());
    }
}
