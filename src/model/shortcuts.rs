//! Keyboard shortcuts the user changed (project decision 39), like Zen's
//! shortcut editor.
//!
//! Every menu command keeps its built-in shortcut unless the user set
//! another one or removed it; only those changes are stored. A command is
//! known by its menu action (and tag, for commands that share an action,
//! such as Tab 1…8). This module is the model: shortcuts, how they are
//! shown and stored, and the rules for a usable one. `menu_shortcuts`
//! applies it to the menu bar. Pure and tested.
//!
//! Since decision 50 a command may also have extra shortcuts (Chrome's
//! ⌥⌘→ beside Safari's ⇧⌘], say), whole sets can be applied from presets
//! (wong, Chrome, Arc), and the user's set can be exported to a file and
//! imported on another Mac.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One key with its modifiers, as a menu item's key equivalent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    /// The key's character without Shift (lowercase letters; AppKit's
    /// private-use characters for arrows and function keys).
    pub key: String,
    /// ⌘ is held. Each modifier is left out of the stored JSON when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub command: bool,
    /// ⇧ is held.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shift: bool,
    /// ⌥ is held.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub option: bool,
    /// ⌃ is held.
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
/// `NSF1FunctionKey` and `NSF20FunctionKey`: the range of F-keys.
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

/// Whether `key` is one of AppKit's F1…F20 characters.
fn is_function_key(key: char) -> bool {
    (FUNCTION_KEY_F1..=FUNCTION_KEY_F20).contains(&(key as u32))
}

/// How `key` reads in a menu: special keys as symbols, F-keys as "F5",
/// letters in upper case.
fn key_symbol(key: &str) -> String {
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
    // The dotless ı of Turkish keyboards would otherwise read "I", the
    // same as the i key's shortcut; it keeps its own letter.
    if character == 'ı' {
        return "ı".to_string();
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

/// The user's changes: a new shortcut, or `None` for "no shortcut", and
/// extra shortcuts per command.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overrides {
    /// By [`command_key`]: the shortcut that replaces the built-in one,
    /// or `None` when the user removed it.
    pub commands: BTreeMap<String, Option<Shortcut>>,
    /// By [`command_key`]: shortcuts that work beside the main one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, Vec<Shortcut>>,
}

impl Overrides {
    /// The stored set; nothing stored, or anything unreadable, is no change
    /// at all, so a damaged setting can never take away the built-in keys.
    pub fn from_json(json: Option<&str>) -> Overrides {
        json.and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default()
    }

    /// The set as stored in the settings.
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

    /// The extra shortcuts of `command`.
    pub fn extras(&self, command: &str) -> &[Shortcut] {
        self.extra.get(command).map_or(&[], Vec::as_slice)
    }

    /// Adds `shortcut` as an extra one for `command` (once).
    pub fn add_extra(&mut self, command: &str, shortcut: Shortcut) {
        let list = self.extra.entry(command.to_string()).or_default();
        if !list.contains(&shortcut) {
            list.push(shortcut);
        }
    }

    /// Removes `shortcut` from every command's extras (it moves elsewhere,
    /// or the user removed it).
    pub fn remove_extra(&mut self, shortcut: &Shortcut) {
        for list in self.extra.values_mut() {
            list.retain(|existing| existing != shortcut);
        }
        self.extra.retain(|_, list| !list.is_empty());
    }

    /// Keeps only shortcuts that are usable (`Shortcut::is_usable`), for
    /// sets read from a file.
    pub fn sanitized(mut self) -> Overrides {
        for shortcut in self.commands.values_mut() {
            if shortcut
                .as_ref()
                .is_some_and(|shortcut| !shortcut.is_usable())
            {
                *shortcut = None;
            }
        }
        for list in self.extra.values_mut() {
            list.retain(Shortcut::is_usable);
        }
        self.extra.retain(|_, list| !list.is_empty());
        self
    }
}

/// Ready-made sets (decision 50): wong's own (Safari's habits) and sets
/// for people coming from Chrome or Arc. A preset is a set of changes on
/// top of wong's built-in shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Wong,
    Chrome,
    Arc,
}

impl Preset {
    /// Every preset, in the order Settings offers them.
    pub const ALL: [Preset; 3] = [Preset::Wong, Preset::Chrome, Preset::Arc];

    /// The changes this preset makes to the built-in shortcuts.
    pub fn overrides(self) -> Overrides {
        let key = |key: &str, command: bool, shift: bool, option: bool| Shortcut {
            key: key.into(),
            command,
            shift,
            option,
            control: false,
        };
        let mut overrides = Overrides::default();
        match self {
            Preset::Wong => {}
            Preset::Chrome => {
                // ⇧⌘R reloads without the cache in Chrome; the reader
                // loses it.
                overrides.commands.insert(
                    "reloadFromOrigin:".into(),
                    Some(key("r", true, true, false)),
                );
                overrides.commands.insert("toggleReader:".into(), None);
                // Chrome's downloads key opens the library.
                overrides.add_extra("toggleLibrary:", key("j", true, true, false));
            }
            Preset::Arc => {
                // Arc: ⌘S shows or hides the sidebar, ⌘D pins a tab.
                overrides.commands.insert(
                    "toggleCompactSidebar:".into(),
                    Some(key("s", true, false, false)),
                );
                overrides.commands.insert(
                    "togglePinSelectedTab:".into(),
                    Some(key("d", true, false, false)),
                );
                overrides.commands.insert("addBookmark:".into(), None);
            }
        }
        overrides
    }
}

/// The file format for sharing a set of shortcuts between Macs.
#[derive(Debug, Serialize, Deserialize)]
struct ShortcutsFile {
    kind: String,
    version: u32,
    overrides: Overrides,
}

/// The `kind` every shortcuts file carries, so another JSON file is refused.
const FILE_KIND: &str = "wong-shortcuts";
/// The format this build writes and the newest it reads.
const FILE_VERSION: u32 = 1;

/// The user's set as file text (Settings > Shortcuts > Export…).
pub fn export(overrides: &Overrides) -> String {
    serde_json::to_string_pretty(&ShortcutsFile {
        kind: FILE_KIND.into(),
        version: FILE_VERSION,
        overrides: overrides.clone(),
    })
    .unwrap_or_default()
}

/// Reads a set from file text; `None` for anything that is not a wong
/// shortcuts file of a known version. Unusable shortcuts are dropped.
pub fn import(text: &str) -> Option<Overrides> {
    let file: ShortcutsFile = serde_json::from_str(text).ok()?;
    (file.kind == FILE_KIND && file.version <= FILE_VERSION).then(|| file.overrides.sanitized())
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

    #[test]
    fn the_dotless_i_reads_differently_from_i() {
        assert_eq!(shortcut("i", true, false).display(), "⌘I");
        assert_eq!(shortcut("ı", true, false).display(), "⌘ı");
    }

    #[test]
    fn extras_are_kept_once_and_can_move() {
        let mut overrides = Overrides::default();
        let arrow = shortcut("\u{F703}", true, false);
        overrides.add_extra("selectNextTab:", arrow.clone());
        overrides.add_extra("selectNextTab:", arrow.clone());
        assert_eq!(
            overrides.extras("selectNextTab:"),
            std::slice::from_ref(&arrow)
        );
        overrides.remove_extra(&arrow);
        assert!(overrides.extras("selectNextTab:").is_empty());
        assert!(overrides.extra.is_empty());
    }

    #[test]
    fn presets_change_only_what_they_mean_to() {
        assert_eq!(Preset::Wong.overrides(), Overrides::default());
        let chrome = Preset::Chrome.overrides();
        assert_eq!(chrome.get("toggleReader:"), Some(&None));
        assert_eq!(chrome.extras("toggleLibrary:").len(), 1);
        let arc = Preset::Arc.overrides();
        assert_eq!(
            arc.get("toggleCompactSidebar:"),
            Some(&Some(shortcut("s", true, false)))
        );
    }

    #[test]
    fn files_round_trip_and_unusable_keys_are_dropped() {
        let mut overrides = Preset::Chrome.overrides();
        overrides
            .commands
            .insert("stopLoading:".into(), Some(shortcut("k", false, false)));
        let text = export(&overrides);
        let read = import(&text).expect("a wong shortcuts file");
        assert_eq!(read.get("stopLoading:"), Some(&None));
        assert_eq!(read.get("toggleReader:"), Some(&None));
        assert!(import("{}").is_none());
        assert!(import(r#"{"kind":"other","version":1,"overrides":{"commands":{}}}"#).is_none());
    }
}
