//! The live parts of the History and Bookmarks menus: recently visited pages
//! and the bookmark tree.
//!
//! Both menus have fixed items at the top (built in `main_menu`) and items
//! generated from the library below them. AppKit asks the application
//! delegate (`menuNeedsUpdate:`) right before a menu opens; the delegate
//! calls [`update`], which replaces the generated items. Generated items
//! carry [`GENERATED_ITEM_TAG`] so they can be found again.
//!
//! Every generated page and bookmark item sends `openURLFromMenu:` with the
//! URL as its represented object, handled by the focused window (or by the application
//! delegate when no window is open).

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::localization::{Text, text};
use crate::services::library::{BookmarkNode, Library, NodeKind, with_library};

/// Tag of items generated from the library.
pub const GENERATED_ITEM_TAG: isize = 0x0057_4F4E; // "WON"

/// How many recent pages the History menu lists.
const RECENT_PAGES_IN_MENU: usize = 15;

/// Menu titles longer than this are shortened with an ellipsis.
const MAXIMUM_TITLE_CHARACTERS: usize = 60;

thread_local! {
    /// The menus whose generated items are in place, each with the
    /// library's change count they were built at (`is_current`).
    static BUILT_MENUS: std::cell::RefCell<Vec<(usize, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Refreshes the generated part of `menu` if it is the History or the
/// Bookmarks menu; other menus are left alone.
///
/// AppKit asks for an update not only when a menu opens: it also does
/// while it looks for the menu item of a key press, and the command
/// list asks every menu. A menu built from the library as it is now is
/// therefore left as it is; before, each such request read the library
/// and made every item again (ADR 0035, F10).
pub fn update(menu: &NSMenu, mtm: MainThreadMarker) {
    let contains_action = |action| {
        menu.itemArray()
            .iter()
            .any(|item| item.action() == Some(action))
    };
    let is_history = contains_action(sel!(showHistory:));
    if !is_history && !contains_action(sel!(showBookmarks:)) {
        return;
    }
    let change_count = with_library(|library| Ok(library.change_count())).unwrap_or_default();
    if is_current(menu, change_count) {
        return;
    }
    remember_as_built(menu, change_count);
    remove_generated_items(menu);
    if is_history {
        append_recent_pages(menu, mtm);
    } else {
        let tree = with_library(Library::bookmark_tree).unwrap_or_default();
        append_bookmarks(menu, &tree, mtm);
    }
}

/// A pop-up menu listing `nodes` (a folder's contents) with folders as
/// submenus; used by the sidebar's folder rows.
pub fn menu_for_nodes(
    title: &str,
    nodes: &[BookmarkNode],
    mtm: MainThreadMarker,
) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
    append_bookmarks(&menu, nodes, mtm);
    menu
}

/// Whether `menu` still shows the library as it is at `change_count`.
/// The generated items must be there as well: after a language change
/// the menu bar is made anew, and a new menu can get the address of an
/// old one.
fn is_current(menu: &NSMenu, change_count: u64) -> bool {
    let key = menu_key(menu);
    let built_now = BUILT_MENUS.with_borrow(|built| built.contains(&(key, change_count)));
    built_now
        && menu
            .itemArray()
            .iter()
            .any(|item| item.tag() == GENERATED_ITEM_TAG)
}

/// Records that `menu` now shows the library at `change_count`.
fn remember_as_built(menu: &NSMenu, change_count: u64) {
    let key = menu_key(menu);
    BUILT_MENUS.with_borrow_mut(|built| {
        built.retain(|(menu, _)| *menu != key);
        built.push((key, change_count));
        // Two menus are generated; older entries belong to menu bars
        // that were replaced.
        let extra = built.len().saturating_sub(4);
        built.drain(..extra);
    });
}

/// Tells one menu object from another.
fn menu_key(menu: &NSMenu) -> usize {
    menu as *const NSMenu as usize
}

/// Removes every item [`update`] added earlier, keeping the fixed ones.
fn remove_generated_items(menu: &NSMenu) {
    for item in menu.itemArray().iter() {
        if item.tag() == GENERATED_ITEM_TAG {
            menu.removeItem(&item);
        }
    }
}

/// Appends the most recent visits under a "Recently Visited" heading;
/// nothing at all when there are none.
fn append_recent_pages(menu: &NSMenu, mtm: MainThreadMarker) {
    let recent =
        with_library(|library| library.recent_visits(RECENT_PAGES_IN_MENU)).unwrap_or_default();
    if recent.is_empty() {
        return;
    }
    let separator = NSMenuItem::separatorItem(mtm);
    separator.setTag(GENERATED_ITEM_TAG);
    menu.addItem(&separator);
    let heading = generated_item(text(Text::MenuRecentlyVisited), mtm);
    heading.setEnabled(false);
    menu.addItem(&heading);
    for entry in recent {
        let title = if entry.title.trim().is_empty() {
            &entry.url
        } else {
            &entry.title
        };
        menu.addItem(&url_item(title, &entry.url, mtm));
    }
}

/// Appends `nodes` with folders as submenus. An empty list, at the top or
/// in a folder, shows a disabled "no bookmarks" item so the menu is never
/// blank.
fn append_bookmarks(menu: &NSMenu, nodes: &[BookmarkNode], mtm: MainThreadMarker) {
    if nodes.is_empty() {
        let empty = generated_item(text(Text::MenuBookmarksEmpty), mtm);
        empty.setEnabled(false);
        menu.addItem(&empty);
    }
    for node in nodes {
        match (node.kind, &node.url) {
            (NodeKind::Bookmark, Some(url)) => menu.addItem(&url_item(&node.title, url, mtm)),
            (NodeKind::Folder, _) => {
                let folder = generated_item(&node.title, mtm);
                let submenu =
                    NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(&node.title));
                append_bookmarks(&submenu, &node.children, mtm);
                folder.setSubmenu(Some(&submenu));
                menu.addItem(&folder);
            }
            (NodeKind::Bookmark, None) => {}
        }
    }
}

/// An item that opens `url` when chosen.
fn url_item(title: &str, url: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let item = generated_item(&shorten(title), mtm);
    unsafe { item.setAction(Some(sel!(openURLFromMenu:))) };
    let represented: Retained<AnyObject> = NSString::from_str(url).into();
    unsafe { item.setRepresentedObject(Some(&represented)) };
    item.setToolTip(Some(&NSString::from_str(url)));
    item
}

/// An item tagged [`GENERATED_ITEM_TAG`], so the next update removes it.
fn generated_item(title: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let item = NSMenuItem::new(mtm);
    item.setTitle(&NSString::from_str(title));
    item.setTag(GENERATED_ITEM_TAG);
    item
}

/// `title` cut to [`MAXIMUM_TITLE_CHARACTERS`] characters (not bytes, so a
/// Turkish letter is never split), ending in an ellipsis when cut.
fn shorten(title: &str) -> String {
    if title.chars().count() <= MAXIMUM_TITLE_CHARACTERS {
        title.to_string()
    } else {
        let kept: String = title.chars().take(MAXIMUM_TITLE_CHARACTERS - 1).collect();
        format!("{}…", kept.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_titles_are_shortened_on_character_boundaries() {
        assert_eq!(shorten("Kısa"), "Kısa");
        let long = "ğ".repeat(80);
        let short = shorten(&long);
        assert_eq!(short.chars().count(), MAXIMUM_TITLE_CHARACTERS);
        assert!(short.ends_with('…'));
    }
}
