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
//! - `site_permissions`: remembered camera/microphone answers (tested).
//! - `zoom`: page zoom steps (pure, tested).

mod address_input;
mod app_delegate;
mod browser_window;
mod browsing_data;
mod container_ui;
mod containers;
mod content_blocking;
mod default_browser;
mod downloads;
mod extensions;
mod internal_pages;
mod library;
mod library_dialogs;
mod library_menus;
mod localization;
mod main_menu;
mod reader;
mod search_engine;
mod session;
mod settings;
mod settings_window;
mod share_text;
mod site_icons;
mod site_permissions;
mod site_routes;
mod tab_folders;
mod tab_list;
mod tab_sleep;
mod web_view_configuration;
mod workspace_dialogs;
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
