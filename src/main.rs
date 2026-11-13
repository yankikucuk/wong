//! wong: a privacy-first web browser for macOS, written in Rust on top of the
//! system WebKit.
//!
//! Start here. `main` creates the shared `NSApplication`, picks the interface
//! language, installs the menu bar and the application delegate, then hands
//! control to the AppKit run loop. The delegate (`app_delegate.rs`) opens the
//! first browser window.
//!
//! Module map:
//! - `app_delegate`: application lifecycle and app-wide menu actions.
//! - `main_menu`: the menu bar and its keyboard shortcuts.
//! - `browser_window`: one window with its tabs, toolbar and web views.
//! - `tab_list`: tab ordering and selection rules (pure, tested).
//! - `web_view_configuration`: the privacy baseline applied to every web view.
//! - `content_blocking`: bundled tracker and ad blocking lists (converter tested).
//! - `address_input`: turns typed text into a URL or a search (pure, tested).
//! - `library`: history and bookmarks in a local SQLite database (tested).
//! - `library_menus`, `library_dialogs`: History/Bookmarks menus and dialogs.
//! - `internal_pages`: the `wong://history` and `wong://bookmarks` pages.
//! - `downloads`: saving files to ~/Downloads with quarantine.
//! - `extensions`: web extensions (WKWebExtension); registry tested.
//! - `reader`: reader view built on Mozilla Readability.
//! - `localization`: interface strings per language (pure, tested).
//! - `search_engine`: address field search engines (pure, tested).
//! - `session`: open windows and tabs saved at quit (pure, tested).
//! - `settings`: user preferences in `NSUserDefaults`.
//! - `settings_window`: the Settings window (⌘,).
//! - `welcome_window`: the first-launch tour (wong > Welcome to wong…).
//! - `site_permissions`: remembered camera/microphone answers (tested).
//! - `tab_folders`: which tab is in which sidebar folder (pure, tested).
//! - `site_styles`: per-site Boosts and Zaps as CSS (pure, tested).
//! - `shortcuts`, `menu_shortcuts`: the user's keyboard shortcuts and
//!   applying them to the menu bar (model tested).
//! - `live_folders`, `live_folder_fetch`: live folders (parsers tested).
//! - `own_requests`: wong's own cookie-less, https-only requests.
//! - `github_auth`: optional GitHub sign-in for live folders (tested).
//! - `zoom`: page zoom steps (pure, tested).

// The window controller's `define_class!` declares well over a hundred
// Objective-C methods; expanding it needs more than the default 128 levels.
#![recursion_limit = "256"]

mod address_input;
mod app_delegate;
mod browser_window;
mod browsing_data;
mod command_palette;
mod container_ui;
mod containers;
mod content_blocking;
mod default_browser;
mod downloads;
mod extensions;
mod folder_dialogs;
mod github_auth;
mod internal_pages;
mod library;
mod library_dialogs;
mod library_menus;
mod live_folder_fetch;
mod live_folders;
mod localization;
mod main_menu;
mod menu_shortcuts;
mod own_requests;
mod reader;
mod search_engine;
mod session;
mod settings;
mod settings_panes;
mod settings_window;
mod share_format;
mod share_text;
mod shortcuts;
mod site_icons;
mod site_permissions;
mod site_routes;
mod site_styles;
mod tab_folders;
mod tab_list;
mod tab_sleep;
mod web_view_configuration;
mod welcome_window;
mod workspace_dialogs;
mod workspace_themes;
mod workspaces;
mod zoom;

use objc2::AllocAnyThread;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage};
use objc2_foundation::{MainThreadMarker, NSData};

use crate::app_delegate::AppDelegate;

fn main() {
    let mtm = MainThreadMarker::new().expect("wong must start on the main thread");

    let application = NSApplication::sharedApplication(mtm);
    // Needed when running the bare binary with `cargo run`; inside an .app
    // bundle Info.plist already makes it a regular Dock application.
    application.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    install_application_icon(&application);
    library::open_shared();

    let delegate = AppDelegate::new(mtm);
    application.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app_delegate::apply_language(&delegate, mtm);

    application.run();
}

/// The app icon, generated from the logo by `scripts/make-app-icon.swift`.
const APPLICATION_ICON_PNG: &[u8] = include_bytes!("../assets/app-icon.png");

/// Shows wong's icon in the Dock and the About panel. An `.app` bundle gets
/// it from its Info.plist; the bare binary from `cargo run` needs it set
/// here.
fn install_application_icon(application: &NSApplication) {
    let data = NSData::with_bytes(APPLICATION_ICON_PNG);
    if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) {
        unsafe { application.setApplicationIconImage(Some(&icon)) };
    }
}
