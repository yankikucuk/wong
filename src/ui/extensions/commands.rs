//! Extension keyboard shortcuts (`commands` in the manifest, including
//! `_execute_browser_action`, `_execute_page_action` and
//! `_execute_action`), and who gets a key first (ADR 0044).
//!
//! A local key-down monitor offers keys to WebKit
//! (`WKWebExtensionContext performCommandForEvent:`) before AppKit sends
//! them anywhere else, but only keys that nothing more important owns.
//! The precedence, highest first:
//!
//! 1. **System shortcuts** macOS keeps for itself (⌘Q, ⌘H, ⌘M, ⌘Tab,
//!    ⌘Space, ⌃ and an arrow, screenshots, …; [`is_reserved_by_system`]).
//!    Never offered.
//! 2. **wong's own shortcuts**: every key equivalent on the menu bar, the
//!    built-in ones and those the user set or added in Settings >
//!    Shortcuts (hidden alias items included). Never offered, so an
//!    extension cannot take a wong shortcut, whatever its manifest says.
//! 3. **Typing**: a key with no ⌘, ⌥ or ⌃ is never offered; extension
//!    commands need one of them (as in Chrome), and text fields and pages
//!    keep plain keys and ⇧.
//! 4. **Extension commands**: everything else is offered to each loaded
//!    extension in load order (usually install order; one turned off and
//!    on again comes last); the first whose command matches runs it and
//!    the key goes no further.
//! 5. **The page** gets the keys no extension took, as before.
//!
//! With no extension loaded, nothing is offered and the menus are not
//! walked. Keys are offered only while a standard browser window is the
//! key window: never in a private window (extensions never see those), never
//! in Settings or a dialog (the shortcut recorder must get every key).
//!
//! The rules are a pure function ([`owner`]) and unit tested.

use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSMenu};
use objc2_foundation::MainThreadMarker;

/// One key with its modifiers, normalised so a menu item's key
/// equivalent and a key event compare equal: the key in lower case, with
/// an upper-case letter read as ⇧ plus that letter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChord {
    /// The key's characters without modifiers, in lower case.
    pub key: String,
    /// ⌘ is held.
    pub command: bool,
    /// ⌥ is held.
    pub option: bool,
    /// ⌃ is held.
    pub control: bool,
    /// ⇧ is held (or the key was an upper-case letter).
    pub shift: bool,
}

impl KeyChord {
    /// A chord from a key string and modifier flags, normalised.
    pub fn new(key: &str, command: bool, option: bool, control: bool, shift: bool) -> KeyChord {
        let is_upper_letter = key.chars().count() == 1 && key.chars().all(char::is_uppercase);
        KeyChord {
            key: key.to_lowercase(),
            command,
            option,
            control,
            shift: shift || is_upper_letter,
        }
    }

    /// A chord from a key string and AppKit's modifier flags.
    fn from_flags(key: &str, flags: NSEventModifierFlags) -> KeyChord {
        KeyChord::new(
            key,
            flags.contains(NSEventModifierFlags::Command),
            flags.contains(NSEventModifierFlags::Option),
            flags.contains(NSEventModifierFlags::Control),
            flags.contains(NSEventModifierFlags::Shift),
        )
    }
}

/// Who a key belongs to; see the module documentation for the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyOwner {
    /// macOS keeps it.
    System,
    /// A wong menu command uses it.
    Wong,
    /// Plain typing (no ⌘, ⌥ or ⌃).
    Typing,
    /// Offered to the extensions' commands.
    Extensions,
}

/// The function keys AppKit reports for the arrows.
const UP_ARROW: char = '\u{F700}';
const DOWN_ARROW: char = '\u{F701}';
const LEFT_ARROW: char = '\u{F702}';
const RIGHT_ARROW: char = '\u{F703}';

/// Whether macOS itself keeps `chord`: the shortcuts every Mac app leaves
/// alone (app switching, hiding, quitting, Spotlight, Mission Control,
/// screenshots, Force Quit, the Dock and the lock screen).
pub fn is_reserved_by_system(chord: &KeyChord) -> bool {
    let key = chord.key.as_str();
    let only_command = chord.command && !chord.option && !chord.control;
    let arrow = [UP_ARROW, DOWN_ARROW, LEFT_ARROW, RIGHT_ARROW]
        .iter()
        .any(|arrow| key == arrow.to_string());
    (only_command && !chord.shift && matches!(key, "q" | "h" | "m" | "\t" | " " | "`"))
        || (only_command && chord.shift && matches!(key, "\t" | "`" | "3" | "4" | "5" | "q"))
        || (chord.command
            && chord.option
            && !chord.control
            && matches!(key, "h" | "d" | "\u{1b}" | " "))
        || (chord.command && chord.control && !chord.option && matches!(key, "q" | "f" | " "))
        || (chord.control && !chord.command && !chord.option && (arrow || key == " "))
}

/// Who gets `chord`, given the chords wong's menus use.
pub fn owner(chord: &KeyChord, wong_chords: &[KeyChord]) -> KeyOwner {
    if is_reserved_by_system(chord) {
        KeyOwner::System
    } else if wong_chords.contains(chord) {
        KeyOwner::Wong
    } else if !(chord.command || chord.option || chord.control) {
        KeyOwner::Typing
    } else {
        KeyOwner::Extensions
    }
}

/// Every key equivalent on the menu bar, submenus and hidden items
/// included.
fn menu_chords(menu: &NSMenu, chords: &mut Vec<KeyChord>) {
    for item in menu.itemArray().iter() {
        if let Some(submenu) = item.submenu() {
            menu_chords(&submenu, chords);
        }
        let key = item.keyEquivalent().to_string();
        if !key.is_empty() {
            chords.push(KeyChord::from_flags(&key, item.keyEquivalentModifierMask()));
        }
    }
}

/// The chords wong's menu bar uses right now (they change when the user
/// edits a shortcut, so they are read for each key).
fn wong_chords(mtm: MainThreadMarker) -> Vec<KeyChord> {
    let mut chords = Vec::new();
    if let Some(menu_bar) = NSApplication::sharedApplication(mtm).mainMenu() {
        menu_chords(&menu_bar, &mut chords);
    }
    chords
}

/// The chord of a key-down event.
fn event_chord(event: &NSEvent) -> Option<KeyChord> {
    let key = event.charactersIgnoringModifiers()?.to_string();
    if key.is_empty() {
        return None;
    }
    Some(KeyChord::from_flags(&key, event.modifierFlags()))
}

/// Offers `event` to the extensions when [`owner`] says it is theirs.
/// Returns whether an extension command took it.
fn offer(event: &NSEvent, mtm: MainThreadMarker) -> bool {
    if event.r#type() != NSEventType::KeyDown || event.isARepeat() {
        return false;
    }
    // With no extension loaded nobody could take the key: skip the menu
    // walk below, which would run for every shortcut typed.
    if !super::has_loaded_extensions() {
        return false;
    }
    if crate::ui::browser_window::BrowserWindowController::key_standard_window().is_none() {
        return false;
    }
    let Some(chord) = event_chord(event) else {
        return false;
    };
    // Cheap test first: most keys are typing and never walk the menus.
    if !(chord.command || chord.option || chord.control) {
        return false;
    }
    if owner(&chord, &wong_chords(mtm)) != KeyOwner::Extensions {
        return false;
    }
    super::perform_command_for_event(event)
}

/// Starts offering keys to extension commands; call once at launch.
pub fn install(mtm: MainThreadMarker) {
    let handler = block2::RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        if offer(event_ref, mtm) {
            std::ptr::null_mut()
        } else {
            event.as_ptr()
        }
    });
    // AppKit keeps the monitor for the life of the app.
    let _monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            objc2_app_kit::NSEventMask::KeyDown,
            &handler,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(key: &str, modifiers: &str) -> KeyChord {
        KeyChord::new(
            key,
            modifiers.contains('m'),
            modifiers.contains('o'),
            modifiers.contains('c'),
            modifiers.contains('s'),
        )
    }

    #[test]
    fn an_upper_case_key_reads_as_shift_and_the_letter() {
        assert_eq!(chord("Y", "o"), chord("y", "os"));
    }

    #[test]
    fn a_free_chord_with_option_goes_to_the_extensions() {
        assert_eq!(owner(&chord("Y", "os"), &[]), KeyOwner::Extensions);
        assert_eq!(owner(&chord("u", "os"), &[]), KeyOwner::Extensions);
        assert_eq!(owner(&chord("e", "mc"), &[]), KeyOwner::Extensions);
    }

    #[test]
    fn wong_keeps_every_chord_its_menus_use() {
        let menus = [chord("t", "m"), chord("l", "m"), chord("y", "os")];
        assert_eq!(owner(&chord("t", "m"), &menus), KeyOwner::Wong);
        // An extension asking for a chord wong uses never gets it.
        assert_eq!(owner(&chord("Y", "o"), &menus), KeyOwner::Wong);
        // The same letter with other modifiers is free.
        assert_eq!(owner(&chord("t", "mo"), &menus), KeyOwner::Extensions);
    }

    #[test]
    fn system_shortcuts_come_before_everything() {
        for (key, modifiers) in [
            ("q", "m"),
            ("h", "m"),
            ("m", "m"),
            ("\t", "m"),
            (" ", "m"),
            ("h", "mo"),
            ("\u{1b}", "mo"),
            ("4", "ms"),
            ("q", "mc"),
            ("\u{F702}", "c"),
        ] {
            let pressed = chord(key, modifiers);
            assert_eq!(
                owner(&pressed, std::slice::from_ref(&pressed)),
                KeyOwner::System,
                "{key:?} {modifiers}"
            );
        }
    }

    #[test]
    fn plain_keys_and_shift_stay_typing() {
        assert_eq!(owner(&chord("a", ""), &[]), KeyOwner::Typing);
        assert_eq!(owner(&chord("A", ""), &[]), KeyOwner::Typing);
        assert_eq!(owner(&chord("\u{F700}", "s"), &[]), KeyOwner::Typing);
    }
}
