//! wong: a privacy-first web browser for macOS, written in Rust on top of the
//! system WebKit.
//!
//! Start here. `main` creates the shared `NSApplication`, picks the interface
//! language, installs the menu bar and the application delegate, then hands
//! control to the AppKit run loop. The delegate (`app/app_delegate.rs`) opens the
//! first browser window.
//!
//! Module map (see `docs/adr/0030-architecture-and-design-system.md`):
//! - `app`: application delegate and the menu bar.
//! - `model`: pure, tested rules and data (tabs, sessions, routes, styles).
//! - `services`: storage, networking, content blocking and WebKit setup.
//! - `ui`: windows, views and dialogs.
//! - `localization`: interface strings per language (pure, tested).

// The window controller's `define_class!` declares well over a hundred
// Objective-C methods; expanding it needs more than the default 128 levels.
#![recursion_limit = "256"]

mod app;
mod localization;
mod model;
mod services;
mod ui;

use objc2::AllocAnyThread;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage};
use objc2_foundation::{MainThreadMarker, NSBundle, NSData, NSString};

use crate::app::app_delegate::AppDelegate;

fn main() {
    // Temporary local crash journal (decision 71, ADR 0046).
    services::crash_journal::install();
    // The pages' colours come from the interface's theme files; services
    // never reach up into `ui` (ADR 0030), so they are handed down here,
    // before any page can be drawn.
    services::internal_pages::install_colour_tokens(ui::design::theme::page_tokens::css());
    let mtm = MainThreadMarker::new().expect("wong must start on the main thread");

    let application = NSApplication::sharedApplication(mtm);
    // Needed when running the bare binary with `cargo run`; inside an .app
    // bundle Info.plist already makes it a regular Dock application.
    application.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    install_application_icon(&application);
    services::library::open_shared();

    let delegate = AppDelegate::new(mtm);
    application.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app::app_delegate::apply_language(&delegate, mtm);

    application.run();
}

/// The app icon's light rendition, exported from `assets/wong.icon` by
/// `scripts/make-logo.sh`.
const APPLICATION_ICON_PNG: &[u8] = include_bytes!("../assets/app-icon.png");

/// Shows wong's icon in the Dock and the About panel when wong runs as the
/// bare binary from `cargo run`. An `.app` bundle names its icon in
/// Info.plist (`CFBundleIconFile`/`CFBundleIconName`, compiled from
/// `assets/wong.icon` by `scripts/bundle.sh`), so the bundled app skips
/// this: setting the 1024-pixel PNG delayed the first window by about
/// 40 ms and kept about 32 MB of decoded icon images (measured 2026-11-19,
/// docs/KNOWN-ISSUES.md). The bare binary always shows the light icon.
fn install_application_icon(application: &NSApplication) {
    let bundle_names_icon = NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str("CFBundleIconFile"))
        .is_some();
    if bundle_names_icon {
        return;
    }
    let data = NSData::with_bytes(APPLICATION_ICON_PNG);
    if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) {
        unsafe { application.setApplicationIconImage(Some(&icon)) };
    }
}
