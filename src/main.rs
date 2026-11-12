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
//! - `address_input`: turns typed text into a URL or a search (pure, tested).
//! - `localization`: interface strings per language (pure, tested).
//! - `settings`: user preferences in `NSUserDefaults`.

mod address_input;
mod app_delegate;
mod browser_window;
mod localization;
mod main_menu;
mod settings;
mod tab_list;
mod web_view_configuration;

use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::MainThreadMarker;

use crate::app_delegate::AppDelegate;

fn main() {
    let mtm = MainThreadMarker::new().expect("wong must start on the main thread");

    let application = NSApplication::sharedApplication(mtm);
    // Needed when running the bare binary with `cargo run`; inside an .app
    // bundle Info.plist already makes it a regular Dock application.
    application.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let delegate = AppDelegate::new(mtm);
    application.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app_delegate::apply_language(mtm);

    application.run();
}
