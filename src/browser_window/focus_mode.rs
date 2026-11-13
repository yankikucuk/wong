//! Focus mode (decision 43, item 9), like Brave's Focus Mode and Zen's
//! compact mode taken further: View > Focus Mode (⇧⌘F) leaves only the
//! page. The sidebar (or, with tabs on top, the toolbar and tab strip) and
//! the window buttons go, and the card loses its margins and rounding.
//!
//! The sidebar does not jump out when the pointer brushes the left edge,
//! the most common complaint about Zen's compact mode: it comes when the
//! pointer rests at the edge for a moment ([`EDGE_DWELL`]) or with the
//! shortcut. ⇧⌘F again restores everything as it was.

use objc2::DefinedClass;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel};

use super::{BrowserWindowController, TabLayout};

/// How long the pointer rests at the left edge before the sidebar comes.
pub const EDGE_DWELL: f64 = 0.6;
/// How close to the left edge counts as "at the edge" (points).
const EDGE_WIDTH: f64 = 8.0;

impl BrowserWindowController {
    pub(super) fn is_focus_mode(&self) -> bool {
        self.ivars().focus_mode.get()
    }

    /// View > Focus Mode: in or out.
    pub(super) fn toggle_focus_mode(&self) {
        let ivars = self.ivars();
        let (Some(window_layout), Some(window)) = (ivars.window_layout.get(), ivars.window.get())
        else {
            return;
        };
        let on = !ivars.focus_mode.get();
        ivars.focus_mode.set(on);
        match ivars.layout.get() {
            TabLayout::Sidebar => {
                if on {
                    // Compact mode first; the sidebar's state comes back after.
                    ivars.sidebar_before_focus.set(ivars.sidebar_shown.get());
                    ivars.sidebar_shown.set(false);
                } else {
                    ivars.sidebar_shown.set(ivars.sidebar_before_focus.get());
                }
                window_layout.apply(TabLayout::Sidebar, ivars.sidebar_shown.get(), window);
            }
            TabLayout::Top => {
                if let Some(toolbar) = window.toolbar() {
                    toolbar.setVisible(!on);
                }
                // The title bar keeps a material band otherwise; the top
                // layout draws it, the sidebar layout already does not.
                window.setTitlebarAppearsTransparent(on);
                if let Some(strip) = ivars.tab_strip.get() {
                    strip.accessory.setHidden(on);
                }
            }
        }
        window_layout.set_focus(on, ivars.layout.get(), window);
    }

    /// The pointer reached the left edge in compact or focus mode. In
    /// focus mode the sidebar waits for the pointer to rest there.
    pub(super) fn edge_reached(&self) {
        if !self.is_focus_mode() {
            self.reveal_floating_sidebar();
            return;
        }
        let none: Option<&AnyObject> = None;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(revealSidebarIfResting:),
                withObject: none,
                afterDelay: EDGE_DWELL
            ];
        }
    }

    /// The pointer left the edge before the wait was over: nothing comes.
    pub(super) fn edge_left(&self) {
        let none: Option<&AnyObject> = None;
        unsafe {
            let _: () = msg_send![
                objc2::class!(NSObject),
                cancelPreviousPerformRequestsWithTarget: self,
                selector: sel!(revealSidebarIfResting:),
                object: none
            ];
        }
    }

    /// After the wait: the sidebar comes if the pointer is still at the edge.
    pub(super) fn reveal_if_resting(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        if window.mouseLocationOutsideOfEventStream().x <= EDGE_WIDTH {
            self.reveal_floating_sidebar();
        }
    }
}
