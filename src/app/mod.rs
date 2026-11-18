//! Application layer: process-wide AppKit objects.
//!
//! - `app_delegate`: application lifecycle and app-wide menu actions.
//! - `main_menu`: the menu bar and its default keyboard shortcuts.
//! - `menu_shortcuts`: applies the user's own shortcuts to the menu bar.
//! - `library_menus`: the History and Bookmarks menus.
//! - `relaunch`: quitting and starting wong again.

pub mod app_delegate;
pub mod library_menus;
pub mod main_menu;
pub mod menu_shortcuts;
pub mod relaunch;
