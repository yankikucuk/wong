//! Remembers the last ⌘-click or middle-click on a page so that a link
//! the page's own script opens right after it goes to a background tab
//! (`model::modified_click` has the reasons).
//!
//! WebKit does not pass the modifier on to script navigations, so the
//! click is taken from AppKit: a local monitor sees every mouse-up before
//! the page does and is passed on unchanged.

use std::cell::Cell;
use std::time::Instant;

use block2::RcBlock;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSView};
use objc2_foundation::MainThreadMarker;
use objc2_web_kit::WKWebView;

use super::{MIDDLE_MOUSE_BUTTON, page_key};
use crate::model::modified_click::ModifiedClick;

thread_local! {
    /// The last ⌘-click or middle-click on a page, until a navigation
    /// uses it up or it gets too old.
    static LAST_CLICK: Cell<Option<ModifiedClick>> = const { Cell::new(None) };
    /// Set once the click monitor is installed; one serves every window.
    static MONITOR_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Starts watching clicks; done once, for every window of the app.
pub(super) fn install_monitor() {
    if MONITOR_INSTALLED.replace(true) {
        return;
    }
    let handler = RcBlock::new(|event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        if is_modified_click(event_ref)
            && let Some(web_view) = web_view_under(event_ref)
        {
            LAST_CLICK.set(Some(ModifiedClick {
                page: page_key(&web_view),
                at: Instant::now(),
            }));
        }
        event.as_ptr()
    });
    // The monitor lives as long as the app; its token is not needed.
    let _token = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::LeftMouseUp | NSEventMask::OtherMouseUp,
            &handler,
        )
    };
}

/// Whether the latest ⌘-click or middle-click was on `web_view` just now.
/// The click is used up either way: one click opens at most one tab, and
/// a later navigation of another page cannot pick it up.
pub(super) fn take_recent(web_view: &WKWebView) -> bool {
    LAST_CLICK
        .take()
        .is_some_and(|click| click.is_answered_by(page_key(web_view), Instant::now()))
}

/// ⌘ with the main button, or the middle button: the clicks that open a
/// link in a background tab.
fn is_modified_click(event: &NSEvent) -> bool {
    let command_held = event
        .modifierFlags()
        .contains(NSEventModifierFlags::Command);
    let middle_button = event.buttonNumber() == MIDDLE_MOUSE_BUTTON;
    if event.r#type() == objc2_app_kit::NSEventType::OtherMouseUp {
        middle_button
    } else {
        command_held
    }
}

/// The page the click landed on, if it landed on one.
fn web_view_under(event: &NSEvent) -> Option<objc2::rc::Retained<WKWebView>> {
    // Local monitors run on the main thread; checked, not assumed.
    let mtm = MainThreadMarker::new()?;
    let content = event.window(mtm)?.contentView()?;
    // `hitTest:` takes a point in the coordinates of the view's superview.
    let point = match unsafe { content.superview() } {
        Some(frame_view) => frame_view.convertPoint_fromView(event.locationInWindow(), None),
        None => event.locationInWindow(),
    };
    let mut view: Option<objc2::rc::Retained<NSView>> = content.hitTest(point);
    while let Some(current) = view {
        if let Ok(web_view) = current.clone().downcast::<WKWebView>() {
            return Some(web_view);
        }
        view = unsafe { current.superview() };
    }
    None
}
