//! Application lifecycle: open the first window at launch, reopen one when
//! the Dock icon is clicked with no windows, and handle app-wide menu actions
//! (new window, new private window).
//!
//! Menu items for these actions have no explicit target. AppKit walks the
//! responder chain, which ends at the application delegate, so the methods
//! below receive them no matter which window is focused.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationDelegate};
use objc2_foundation::{MainThreadMarker, NSNotification};

use crate::browser_window::BrowserWindowController;
use crate::web_view_configuration::BrowsingMode;

define_class!(
    // SAFETY: NSObject has no subclassing requirements and AppDelegate does
    // not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongAppDelegate"]
    pub struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn application_did_finish_launching(&self, _notification: &NSNotification) {
            let mtm = self.mtm();
            // `wong apple.com` opens the given address, which also makes the
            // app scriptable from a terminal.
            let initial_input = std::env::args().nth(1);
            BrowserWindowController::open(BrowsingMode::Standard, initial_input.as_deref(), mtm);
            NSApplication::sharedApplication(mtm).activate();
        }

        /// Clicking the Dock icon with every window closed opens a new one,
        /// like Safari.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn application_should_handle_reopen(&self, _application: &NSApplication, has_visible_windows: bool) -> bool {
            if !has_visible_windows {
                BrowserWindowController::open(BrowsingMode::Standard, None, self.mtm());
            }
            true
        }
    }

    impl AppDelegate {
        /// File > New Window (⌘N).
        #[unsafe(method(newWindow:))]
        fn new_window(&self, _sender: Option<&AnyObject>) {
            BrowserWindowController::open(BrowsingMode::Standard, None, self.mtm());
        }

        /// File > New Private Window (⇧⌘N).
        #[unsafe(method(newPrivateWindow:))]
        fn new_private_window(&self, _sender: Option<&AnyObject>) {
            BrowserWindowController::open(BrowsingMode::Private, None, self.mtm());
        }
    }
);

impl AppDelegate {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}
