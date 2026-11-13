//! Swiping between workspaces (project decision 39), like Zen: a
//! two-finger sideways swipe over the sidebar shows the next or previous
//! workspace. Over the page the same gesture stays back/forward, and an
//! up-down swipe over the sidebar still scrolls the tab list.
//!
//! AppKit hands a trackpad gesture to the view it started over and may
//! then follow it in a loop of its own, so a view cannot count on seeing a
//! whole gesture. Instead an app-wide local monitor takes every gesture that
//! starts over a window's sidebar from its first event: it holds the first
//! few events until the direction is clear, then either switches workspace
//! (sideways; once per gesture) or scrolls the tab list by the movement
//! (up-down). Mouse wheels (no phases) and the momentum after lifting pass
//! through untouched.

use std::cell::Cell;
use std::ptr;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, Message};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventPhase};
use objc2_foundation::MainThreadMarker;

use super::{BrowserWindowController, OPEN_WINDOWS, TabLayout};

/// Sideways distance (points) a swipe needs to switch.
const SWITCH_DISTANCE: f64 = 70.0;
/// Movement (points) after which a gesture's direction is decided.
const DECIDE_DISTANCE: f64 = 6.0;

thread_local! {
    static MONITOR_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Where a gesture over the sidebar goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    /// No gesture over the sidebar.
    #[default]
    None,
    /// Started over the sidebar; direction not clear yet.
    Undecided,
    /// Workspace switching.
    Sideways,
    /// The tab list scrolls.
    UpDown,
}

/// One gesture over a sidebar.
#[derive(Default)]
pub struct Swipe {
    direction: Direction,
    sideways: f64,
    upways: f64,
    switched: bool,
    /// Events held while the direction is undecided.
    held: Vec<Retained<NSEvent>>,
}

/// Which way a gesture is going once it moved enough; `None` before.
pub fn direction_of(sideways: f64, upways: f64) -> Option<Direction> {
    if sideways.abs() + upways.abs() < DECIDE_DISTANCE {
        return None;
    }
    Some(if sideways.abs() > upways.abs() * 1.2 {
        Direction::Sideways
    } else {
        Direction::UpDown
    })
}

/// What a sideways gesture so far asks for: +1 next, -1 previous, 0
/// nothing yet.
pub fn swipe_step(sideways: f64) -> isize {
    if sideways.abs() < SWITCH_DISTANCE {
        0
    } else if sideways < 0.0 {
        // Fingers moving left (content pushed left): the next workspace.
        1
    } else {
        -1
    }
}

impl BrowserWindowController {
    /// Handles one phased scroll in this window. Returns whether it was
    /// taken (not to be dispatched normally).
    fn handle_gesture_event(&self, event: &NSEvent) -> bool {
        let phase = event.phase();
        let started = phase.contains(NSEventPhase::Began) || phase.contains(NSEventPhase::MayBegin);
        let finished =
            phase.contains(NSEventPhase::Ended) || phase.contains(NSEventPhase::Cancelled);
        if started {
            let over_sidebar = self.point_is_over_sidebar(event);
            let mut swipe = self.ivars().swipe.borrow_mut();
            *swipe = Swipe::default();
            if over_sidebar {
                swipe.direction = Direction::Undecided;
                swipe.held.push(event.retain());
            }
            return over_sidebar;
        }
        let direction = self.ivars().swipe.borrow().direction;
        match direction {
            Direction::None => false,
            Direction::Undecided => {
                self.add_movement(event);
                self.ivars().swipe.borrow_mut().held.push(event.retain());
                let (sideways, upways) = {
                    let swipe = self.ivars().swipe.borrow();
                    (swipe.sideways, swipe.upways)
                };
                match direction_of(sideways, upways) {
                    Some(Direction::Sideways) => {
                        let mut swipe = self.ivars().swipe.borrow_mut();
                        swipe.direction = Direction::Sideways;
                        swipe.held.clear();
                        drop(swipe);
                        self.switch_if_far_enough();
                    }
                    Some(_) => {
                        self.ivars().swipe.borrow_mut().direction = Direction::UpDown;
                        self.give_held_to_tab_list();
                    }
                    // Barely moved before lifting: the tab list may have it.
                    None if finished => self.give_held_to_tab_list(),
                    None => {}
                }
                if finished {
                    *self.ivars().swipe.borrow_mut() = Swipe::default();
                }
                true
            }
            Direction::Sideways => {
                self.add_movement(event);
                self.switch_if_far_enough();
                if finished {
                    *self.ivars().swipe.borrow_mut() = Swipe::default();
                }
                true
            }
            Direction::UpDown => {
                self.scroll_tab_list(&[event.retain()]);
                if finished {
                    *self.ivars().swipe.borrow_mut() = Swipe::default();
                }
                true
            }
        }
    }

    fn add_movement(&self, event: &NSEvent) {
        let mut swipe = self.ivars().swipe.borrow_mut();
        swipe.sideways += event.scrollingDeltaX();
        swipe.upways += event.scrollingDeltaY();
    }

    /// Switches once per gesture, when it went far enough sideways.
    fn switch_if_far_enough(&self) {
        let step = {
            let mut swipe = self.ivars().swipe.borrow_mut();
            let step = swipe_step(swipe.sideways);
            if swipe.switched || step == 0 {
                0
            } else {
                swipe.switched = true;
                step
            }
        };
        if step != 0 {
            self.switch_to_neighbour_workspace(step);
        }
    }

    fn give_held_to_tab_list(&self) {
        let held = std::mem::take(&mut self.ivars().swipe.borrow_mut().held);
        self.scroll_tab_list(&held);
    }

    /// Scrolls the sidebar's tab list by the up-down movement of `events`.
    /// The list is moved directly rather than handed the events: given a
    /// gesture's events, a scroll view follows the rest of the gesture in a
    /// loop of its own, which would also swallow the next swipe.
    fn scroll_tab_list(&self, events: &[Retained<NSEvent>]) {
        let Some(sidebar) = self.ivars().sidebar.get() else {
            return;
        };
        let scroll = &sidebar.scroll;
        let clip = scroll.contentView();
        let content_height = scroll
            .documentView()
            .map_or(0.0, |document| document.frame().size.height);
        let visible = clip.bounds();
        let lowest = (content_height - visible.size.height).max(0.0);
        let mut top = visible.origin.y;
        for event in events {
            // The document view is flipped: moving the fingers down shows
            // what is above.
            top = (top - event.scrollingDeltaY()).clamp(0.0, lowest);
        }
        clip.scrollToPoint(objc2_foundation::NSPoint::new(visible.origin.x, top));
        scroll.reflectScrolledClipView(&clip);
    }

    fn point_is_over_sidebar(&self, event: &NSEvent) -> bool {
        let ivars = self.ivars();
        if ivars.layout.get() != TabLayout::Sidebar {
            return false;
        }
        let Some(sidebar) = ivars.sidebar.get() else {
            return false;
        };
        if sidebar.root.isHidden() {
            return false;
        }
        let local = sidebar
            .root
            .convertPoint_fromView(event.locationInWindow(), None);
        objc2_foundation::NSPointInRect(local, sidebar.root.bounds())
    }
}

/// Installs the gesture watcher once.
pub fn install_monitor() {
    if MONITOR_INSTALLED.get() {
        return;
    }
    MONITOR_INSTALLED.set(true);
    let handler = RcBlock::new(|event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        let Some(mtm) = MainThreadMarker::new() else {
            return event.as_ptr();
        };
        if event_ref.phase().is_empty() || !event_ref.momentumPhase().is_empty() {
            return event.as_ptr();
        }
        let Some(window) = event_ref.window(mtm) else {
            return event.as_ptr();
        };
        let controller = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| {
                    controller
                        .ivars()
                        .window
                        .get()
                        .is_some_and(|own| ptr::eq(&**own, &*window))
                })
                .cloned()
        });
        match controller {
            Some(controller) if controller.handle_gesture_event(event_ref) => std::ptr::null_mut(),
            _ => event.as_ptr(),
        }
    });
    let _token = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::ScrollWheel, &handler)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_is_decided_after_a_little_movement() {
        assert_eq!(direction_of(-3.0, 1.0), None);
        assert_eq!(direction_of(-15.0, 2.0), Some(Direction::Sideways));
        assert_eq!(direction_of(4.0, 12.0), Some(Direction::UpDown));
    }

    #[test]
    fn long_swipes_switch_and_short_ones_do_not() {
        assert_eq!(swipe_step(-120.0), 1);
        assert_eq!(swipe_step(120.0), -1);
        assert_eq!(swipe_step(-40.0), 0);
    }
}
