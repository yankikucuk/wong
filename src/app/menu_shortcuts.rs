//! The user's keyboard shortcuts on the menu bar (project decision 39; the
//! model is `shortcuts`).
//!
//! `main_menu::install` builds the menu bar with the built-in shortcuts and
//! then calls [`apply`], which remembers each command's built-in shortcut
//! and puts the user's choice on the item. Items the user did not change
//! are never rewritten: macOS adapts built-in shortcuts to the keyboard
//! layout (⌘, reads ⌘Ö on a Turkish keyboard), and writing the adapted key
//! back would adapt it twice. Shortcuts the user recorded are exact keys
//! of their keyboard, so adaptation is turned off for them. Because every
//! keyboard command in wong is a menu item, changing the item's key
//! equivalent is all it takes; AppKit handles the key.
//!
//! Commands that cannot be edited: separators, submenus, hidden alternates,
//! the generated History and Bookmarks entries and AppKit's window list.
//!
//! Extra shortcuts (decision 50) become hidden alias items next to the
//! command's item, with the same action and tag; they are rebuilt each
//! time the set is applied.

use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::{MainThreadOnly, Message, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::app::library_menus::GENERATED_ITEM_TAG;
use crate::model::shortcuts::{Overrides, Preset, Shortcut, command_key};
use crate::services::settings;

thread_local! {
    /// Built-in shortcut per command, as `main_menu` set it.
    static BUILT_IN: RefCell<HashMap<String, Option<Shortcut>>> = RefCell::new(HashMap::new());
    /// The hidden alias items made for extra shortcuts, to remove them
    /// before the set is applied again.
    static ALIASES: RefCell<Vec<(Retained<NSMenu>, Retained<NSMenuItem>)>> = const { RefCell::new(Vec::new()) };
}

/// One editable command, for the Settings list.
pub struct Entry {
    /// The stable key the user's choice is stored under
    /// (`shortcuts::command_key`: the action, and the tag when it matters).
    pub command: String,
    /// The top menu it is in ("File").
    pub menu: String,
    /// Its title inside that menu ("Language › English").
    pub title: String,
    /// The shortcut the item has now, the user's or the built-in one.
    pub current: Option<Shortcut>,
    /// Extra shortcuts that run it too.
    pub extras: Vec<Shortcut>,
    /// The user changed it.
    pub changed: bool,
    /// The menu would run it now (validated like an open menu).
    pub enabled: bool,
}

/// Commands whose built-in key AppKit must not move to another key on
/// other keyboard layouts: on Turkish Q (PC) it would turn Fill Password's
/// ⌘\ into ⌘,, the key of Settings (decision 80, ADR 0048).
fn keeps_its_keys(item: &NSMenuItem) -> bool {
    item.action() == Some(sel!(fillPassword:))
}

/// Remembers the built-in shortcuts of `menu_bar` and applies the user's.
pub fn apply(menu_bar: &NSMenu) {
    let overrides = settings::shortcut_overrides();
    visit_bar(menu_bar, &mut |item, _| {
        let command = command_of(item);
        // Recorded right after `main_menu` built the item, before AppKit
        // adapts it to the keyboard layout.
        let built_in = BUILT_IN.with_borrow_mut(|built_in| {
            built_in
                .entry(command.clone())
                .or_insert_with(|| shortcut_of(item))
                .clone()
        });
        match overrides.get(&command) {
            Some(changed) => {
                // The user pressed these keys on their own keyboard: AppKit
                // must not adapt them again.
                item.setAllowsAutomaticKeyEquivalentLocalization(false);
                set_item_shortcut(item, changed.as_ref());
            }
            // Items the user never changed are left exactly as built, so
            // AppKit's keyboard adaptation is not applied twice. An item
            // changed earlier (adaptation turned off) goes back.
            // Built-in keys AppKit must never adapt (`keeps_its_keys`) stay
            // as `main_menu` set them.
            None if keeps_its_keys(item) => {
                item.setAllowsAutomaticKeyEquivalentLocalization(false);
                set_item_shortcut(item, built_in.as_ref());
            }
            None if !item.allowsAutomaticKeyEquivalentLocalization() => {
                item.setAllowsAutomaticKeyEquivalentLocalization(true);
                set_item_shortcut(item, built_in.as_ref());
            }
            None => {}
        }
    });
    replace_aliases(menu_bar, &overrides);
}

/// Removes the alias items of the last apply and makes one per extra
/// shortcut, right after its command's item.
fn replace_aliases(menu_bar: &NSMenu, overrides: &Overrides) {
    ALIASES.with_borrow_mut(|aliases| {
        for (menu, item) in aliases.drain(..) {
            menu.removeItem(&item);
        }
    });
    let mut places: Vec<(Retained<NSMenu>, isize, Retained<NSMenuItem>)> = Vec::new();
    visit_menus(menu_bar, &mut |menu, index, item| {
        if is_editable(item) && !overrides.extras(&command_of(item)).is_empty() {
            places.push((menu.retain(), index, item.retain()));
        }
    });
    // From the last place backwards, so earlier indices stay right.
    for (menu, index, item) in places.into_iter().rev() {
        for shortcut in overrides.extras(&command_of(&item)).iter().rev() {
            let alias = NSMenuItem::new(menu.mtm());
            alias.setTitle(&item.title());
            unsafe { alias.setAction(item.action()) };
            alias.setTag(item.tag());
            alias.setAllowsAutomaticKeyEquivalentLocalization(false);
            set_item_shortcut(&alias, Some(shortcut));
            alias.setHidden(true);
            alias.setAllowsKeyEquivalentWhenHidden(true);
            menu.insertItem_atIndex(&alias, index + 1);
            ALIASES.with_borrow_mut(|aliases| aliases.push((menu.clone(), alias)));
        }
    }
}

/// Every editable command of the menu bar, in menu order.
pub fn entries(mtm: MainThreadMarker) -> Vec<Entry> {
    let overrides = settings::shortcut_overrides();
    let mut entries = Vec::new();
    let Some(menu_bar) = NSApplication::sharedApplication(mtm).mainMenu() else {
        return entries;
    };
    for holder in menu_bar.itemArray().iter() {
        let Some(menu) = holder.submenu() else {
            continue;
        };
        let menu_name = menu.title().to_string();
        // Asks the responders which items apply now, as opening it would.
        menu.update();
        visit(&menu, "", &mut |item, path| {
            let command = command_of(item);
            entries.push(Entry {
                changed: overrides.get(&command).is_some()
                    || !overrides.extras(&command).is_empty(),
                extras: overrides.extras(&command).to_vec(),
                menu: menu_name.clone(),
                title: path.to_string(),
                current: shortcut_of(item),
                enabled: item.isEnabled(),
                command,
            });
        });
    }
    entries
}

/// Sets `command` to `shortcut` (`None`: no shortcut), saves and applies.
pub fn set(command: &str, shortcut: Option<Shortcut>, mtm: MainThreadMarker) {
    let built_in = BUILT_IN.with_borrow(|built_in| built_in.get(command).cloned().flatten());
    let mut overrides = settings::shortcut_overrides();
    overrides.set(command, shortcut, built_in.as_ref());
    settings::set_shortcut_overrides(&overrides);
    reapply(mtm);
}

/// Runs `command` as if its menu item was chosen (the command palette).
/// Returns whether it ran.
pub fn perform(command: &str, mtm: MainThreadMarker) -> bool {
    let Some(menu_bar) = NSApplication::sharedApplication(mtm).mainMenu() else {
        return false;
    };
    let mut found: Option<(Retained<NSMenu>, isize)> = None;
    visit_menus(&menu_bar, &mut |menu, index, item| {
        if found.is_none() && is_editable(item) && command_of(item) == command {
            found = Some((menu.retain(), index));
        }
    });
    let Some((menu, index)) = found else {
        return false;
    };
    menu.update();
    let enabled = menu.itemAtIndex(index).is_some_and(|item| item.isEnabled());
    if enabled {
        menu.performActionForItemAtIndex(index);
    }
    enabled
}

/// Calls `action` with every item below `menu`, its menu and index.
fn visit_menus(menu: &NSMenu, action: &mut dyn FnMut(&NSMenu, isize, &NSMenuItem)) {
    for (index, item) in menu.itemArray().iter().enumerate() {
        if let Some(submenu) = item.submenu() {
            visit_menus(&submenu, action);
        } else {
            action(menu, index as isize, &item);
        }
    }
}

/// Adds `shortcut` as an extra one for `command`, saves and applies.
pub fn add_extra(command: &str, shortcut: Shortcut, mtm: MainThreadMarker) {
    let mut overrides = settings::shortcut_overrides();
    overrides.remove_extra(&shortcut);
    overrides.add_extra(command, shortcut);
    settings::set_shortcut_overrides(&overrides);
    reapply(mtm);
}

/// Removes the extra shortcut `shortcut` wherever it is, saves and applies.
pub fn remove_extra(shortcut: &Shortcut, mtm: MainThreadMarker) {
    let mut overrides = settings::shortcut_overrides();
    overrides.remove_extra(shortcut);
    settings::set_shortcut_overrides(&overrides);
    reapply(mtm);
}

/// Replaces the user's set with `preset`'s.
pub fn apply_preset(preset: Preset, mtm: MainThreadMarker) {
    settings::set_shortcut_overrides(&preset.overrides());
    reapply(mtm);
}

/// The user's set as file text (Export…).
pub fn export_text() -> String {
    crate::model::shortcuts::export(&settings::shortcut_overrides())
}

/// Replaces the user's set with one read from a file; `false` when the
/// text is not a wong shortcuts file.
pub fn import_text(text: &str, mtm: MainThreadMarker) -> bool {
    let Some(overrides) = crate::model::shortcuts::import(text) else {
        return false;
    };
    settings::set_shortcut_overrides(&overrides);
    reapply(mtm);
    true
}

/// One command back to its built-in shortcut.
pub fn set_built_in(command: &str, mtm: MainThreadMarker) {
    let mut overrides = settings::shortcut_overrides();
    overrides.commands.remove(command);
    overrides.extra.remove(command);
    settings::set_shortcut_overrides(&overrides);
    reapply(mtm);
}

/// Every command back to its built-in shortcut.
pub fn reset_all(mtm: MainThreadMarker) {
    settings::set_shortcut_overrides(&Overrides::default());
    reapply(mtm);
}

/// The command (other than `except`) that has `shortcut` now, if any.
pub fn owner(shortcut: &Shortcut, except: &str, mtm: MainThreadMarker) -> Option<Entry> {
    entries(mtm).into_iter().find(|entry| {
        entry.command != except
            && (entry.current.as_ref() == Some(shortcut) || entry.extras.contains(shortcut))
    })
}

/// Applies the saved set to the installed menu bar after a change.
fn reapply(mtm: MainThreadMarker) {
    if let Some(menu_bar) = NSApplication::sharedApplication(mtm).mainMenu() {
        apply(&menu_bar);
    }
}

/// Calls `action` with every editable item below `menu` and its path
/// inside its top menu ("Language › English").
fn visit(menu: &NSMenu, path: &str, action: &mut dyn FnMut(&NSMenuItem, &str)) {
    for item in menu.itemArray().iter() {
        let title = item.title().to_string();
        // Nested menus add their name to the path.
        let full = if path.is_empty() {
            title
        } else {
            format!("{path} › {title}")
        };
        if let Some(submenu) = item.submenu() {
            visit(&submenu, &full, action);
        } else if is_editable(&item) {
            action(&item, &full);
        }
    }
}

/// Calls `action` with every editable item of every top menu of
/// `menu_bar`; paths start inside the top menu.
fn visit_bar(menu_bar: &NSMenu, action: &mut dyn FnMut(&NSMenuItem, &str)) {
    for holder in menu_bar.itemArray().iter() {
        if let Some(menu) = holder.submenu() {
            visit(&menu, "", action);
        }
    }
}

/// Whether the user may give `item` a shortcut of its own; see the module
/// documentation for what is left out and why.
fn is_editable(item: &NSMenuItem) -> bool {
    let Some(action) = item.action() else {
        return false;
    };
    !item.isSeparatorItem()
        && !item.isHidden()
        && !item.isAlternate()
        && item.tag() != GENERATED_ITEM_TAG
        && action != sel!(makeKeyAndOrderFront:)
        && action != sel!(openURLFromMenu:)
}

/// The key the user's choice for `item` is stored under.
fn command_of(item: &NSMenuItem) -> String {
    let action = item
        .action()
        .map(|action| action.name().to_str().unwrap_or_default().to_string());
    command_key(&action.unwrap_or_default(), item.tag())
}

/// The item's shortcut. An upper-case key means Shift, as in AppKit.
fn shortcut_of(item: &NSMenuItem) -> Option<Shortcut> {
    let key = item.keyEquivalent().to_string();
    if key.is_empty() {
        return None;
    }
    let lower = key.to_lowercase();
    let implied_shift = lower != key;
    let mut shortcut = shortcut_with_modifiers(lower, item.keyEquivalentModifierMask());
    shortcut.shift |= implied_shift;
    Some(shortcut)
}

/// Gives `item` `shortcut`, or no shortcut at all for `None`.
fn set_item_shortcut(item: &NSMenuItem, shortcut: Option<&Shortcut>) {
    let Some(shortcut) = shortcut else {
        item.setKeyEquivalent(&NSString::new());
        item.setKeyEquivalentModifierMask(NSEventModifierFlags::empty());
        return;
    };
    let mut mask = NSEventModifierFlags::empty();
    for (on, flag) in [
        (shortcut.command, NSEventModifierFlags::Command),
        (shortcut.shift, NSEventModifierFlags::Shift),
        (shortcut.option, NSEventModifierFlags::Option),
        (shortcut.control, NSEventModifierFlags::Control),
    ] {
        if on {
            mask |= flag;
        }
    }
    item.setKeyEquivalent(&NSString::from_str(&shortcut.key));
    item.setKeyEquivalentModifierMask(mask);
}

/// The shortcut a key press asks for, from a key-down event.
pub fn shortcut_from_event(event: &objc2_app_kit::NSEvent) -> Option<Shortcut> {
    let flags = event.modifierFlags();
    // The key without modifiers, so ⇧[ is "[" with Shift, not "{".
    let key = event
        .charactersByApplyingModifiers(NSEventModifierFlags::empty())
        .or_else(|| event.charactersIgnoringModifiers())?
        .to_string()
        .to_lowercase();
    Some(shortcut_with_modifiers(key, flags))
}

/// `key` with the modifier keys held in `flags`; other flags (Caps Lock,
/// Fn) are not part of a shortcut.
fn shortcut_with_modifiers(key: String, flags: NSEventModifierFlags) -> Shortcut {
    Shortcut {
        key,
        command: flags.contains(NSEventModifierFlags::Command),
        shift: flags.contains(NSEventModifierFlags::Shift),
        option: flags.contains(NSEventModifierFlags::Option),
        control: flags.contains(NSEventModifierFlags::Control),
    }
}
