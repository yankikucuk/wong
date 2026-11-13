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
//! - `reader`: reader view built on Mozilla Readability.
//! - `localization`: interface strings per language (pure, tested).
//! - `settings`: user preferences in `NSUserDefaults`.
//! - `settings_window`: the Settings window (⌘,).

mod address_input;
mod app_delegate;
mod browser_window;
mod content_blocking;
mod downloads;
mod internal_pages;
mod library;
mod library_dialogs;
mod library_menus;
mod localization;
mod main_menu;
mod reader;
mod settings;
mod settings_window;
mod tab_list;
mod web_view_configuration;

use objc2::AllocAnyThread;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage};
use objc2_foundation::{MainThreadMarker, NSData};

use crate::app_delegate::AppDelegate;

/// Packaging flag: `wong --compile-content-rules <folder>` compiles the
/// blocking rules into `folder` and exits (used by `scripts/bundle.sh`).
const COMPILE_CONTENT_RULES_FLAG: &str = "--compile-content-rules";

fn main() {
    let mtm = MainThreadMarker::new().expect("wong must start on the main thread");

    let arguments: Vec<String> = std::env::args().collect();
    if arguments.get(1).map(String::as_str) == Some(COMPILE_CONTENT_RULES_FLAG) {
        let Some(folder) = arguments.get(2) else {
            eprintln!("usage: wong {COMPILE_CONTENT_RULES_FLAG} <folder>");
            std::process::exit(64);
        };
        compile_content_rules_and_exit(std::path::Path::new(folder), mtm);
    }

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

/// Runs the packaging step without any window, then exits with 0 on
/// success and 1 on failure. WebKit reports completion through the run
/// loop, so the application loop runs until the callback exits.
fn compile_content_rules_and_exit(folder: &std::path::Path, mtm: MainThreadMarker) -> ! {
    let application = NSApplication::sharedApplication(mtm);
    application.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    content_blocking::compile_into_directory(folder, mtm, |succeeded| {
        std::process::exit(if succeeded { 0 } else { 1 });
    });
    application.run();
    std::process::exit(1);
}
