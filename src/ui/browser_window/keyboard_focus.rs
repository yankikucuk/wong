//! Moving around the window without a mouse (decision 50).
//!
//! - F6 / ⇧F6 step between the window's areas: the address field, the
//!   sidebar (in the sidebar layout, when shown) and the page, as Chrome
//!   and Firefox do.
//! - While the sidebar has the keyboard (shown by an accent outline):
//!   ↑ ↓ select the previous or next tab, ⌥↑ ⌥↓ move it, ⌫ closes it,
//!   ↩ or Esc go back to the page. A click anywhere ends it.
//!
//! The sidebar's rows are buttons, which only take the keyboard with
//! macOS's Full Keyboard Access on, so the window itself takes the
//! keyboard and a key watcher (installed once) handles the keys above.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class.

use super::*;
use crate::ui::design::radius;
use block2::RcBlock;
use objc2_app_kit::{
    NSAppearanceCustomization, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType,
};

/// macOS key codes the sidebar handles.
const KEY_UP: u16 = 126;
const KEY_DOWN: u16 = 125;
const KEY_RETURN: u16 = 36;
const KEY_ESCAPE: u16 = 53;
const KEY_DELETE: u16 = 51;

thread_local! {
    static SIDEBAR_MONITOR_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// The window's areas, in F6 order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Area {
    Address,
    Sidebar,
    Page,
}

impl BrowserWindowController {
    /// F6 (`backwards` false) or ⇧F6: the next area that is on screen.
    pub(super) fn move_focus_between_areas(&self, backwards: bool) {
        let mut areas = vec![Area::Address];
        let sidebar_shown = self.ivars().layout.get() == TabLayout::Sidebar
            && self.ivars().sidebar_shown.get()
            && !self.is_focus_mode();
        if sidebar_shown {
            areas.push(Area::Sidebar);
        }
        areas.push(Area::Page);
        let current = areas
            .iter()
            .position(|area| *area == self.focused_area())
            .unwrap_or(areas.len() - 1) as isize;
        let step = if backwards { -1 } else { 1 };
        let next = areas[(current + step).rem_euclid(areas.len() as isize) as usize];
        self.focus_area(next);
    }

    fn focused_area(&self) -> Area {
        if self.ivars().sidebar_has_keyboard.get() {
            return Area::Sidebar;
        }
        let editing_address = self
            .ivars()
            .address_field
            .get()
            .is_some_and(|field| field.currentEditor().is_some());
        if editing_address {
            Area::Address
        } else {
            Area::Page
        }
    }

    fn focus_area(&self, area: Area) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        self.set_sidebar_keyboard(false);
        match area {
            Area::Address => {
                if let Some(field) = self.ivars().address_field.get() {
                    window.makeFirstResponder(Some(field));
                    unsafe { field.selectText(None) };
                }
            }
            Area::Sidebar => {
                window.makeFirstResponder(None);
                self.set_sidebar_keyboard(true);
                install_sidebar_monitor();
            }
            Area::Page => self.give_page_focus(),
        }
    }

    /// Gives the sidebar the keyboard (or takes it away), with the outline.
    fn set_sidebar_keyboard(&self, on: bool) {
        self.ivars().sidebar_has_keyboard.set(on);
        let Some(sidebar) = self.ivars().sidebar.get() else {
            return;
        };
        sidebar.root.setWantsLayer(true);
        if let Some(layer) = sidebar.root.layer() {
            layer.setBorderWidth(if on { 2.0 } else { 0.0 });
            layer.setCornerRadius(radius::PANEL);
            // The keyboard focus is one of the accent's three uses
            // (decision 55). A layer needs the colour resolved for the
            // appearance it is shown in.
            let accent = self.workspace_accent().unwrap_or_else(|| {
                self.surfaces()
                    .accent
                    .resolved(&sidebar.root.effectiveAppearance())
            });
            layer.setBorderColor(Some(&accent.CGColor()));
        }
    }

    /// A key while the sidebar has the keyboard. Returns whether it was used.
    fn handle_sidebar_key(&self, event: &NSEvent) -> bool {
        let option = event.modifierFlags().contains(NSEventModifierFlags::Option);
        match event.keyCode() {
            KEY_UP | KEY_DOWN => {
                let step = if event.keyCode() == KEY_UP { -1 } else { 1 };
                if option {
                    self.move_selected_tab(step);
                } else {
                    {
                        let mut tabs = self.ivars().tabs.borrow_mut();
                        if step < 0 {
                            tabs.select_previous();
                        } else {
                            tabs.select_next();
                        }
                    }
                    self.show_selected_tab();
                }
                // Showing a tab hands the page the keyboard; the sidebar
                // keeps it.
                if let Some(window) = self.ivars().window.get() {
                    window.makeFirstResponder(None);
                }
                true
            }
            KEY_DELETE => {
                if let Some(index) = self.ivars().tabs.borrow().selected_index() {
                    self.close_tab_at(index);
                }
                if let Some(window) = self.ivars().window.get() {
                    window.makeFirstResponder(None);
                }
                true
            }
            KEY_RETURN | KEY_ESCAPE => {
                self.set_sidebar_keyboard(false);
                self.give_page_focus();
                true
            }
            _ => false,
        }
    }
}

/// Installs, once, the key watcher behind the sidebar's keyboard use.
/// Keys reach a window's sidebar only while it has the keyboard; a mouse
/// click ends that.
fn install_sidebar_monitor() {
    if SIDEBAR_MONITOR_INSTALLED.get() {
        return;
    }
    SIDEBAR_MONITOR_INSTALLED.set(true);
    let handler = RcBlock::new(|event: ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        let Some(mtm) = MainThreadMarker::new() else {
            return event.as_ptr();
        };
        let Some(window) = event_ref.window(mtm) else {
            return event.as_ptr();
        };
        let controller = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| {
                    controller.ivars().sidebar_has_keyboard.get()
                        && controller
                            .ivars()
                            .window
                            .get()
                            .is_some_and(|own| ptr::eq(&**own, &*window))
                })
                .cloned()
        });
        let Some(controller) = controller else {
            return event.as_ptr();
        };
        if event_ref.r#type() != NSEventType::KeyDown {
            controller.set_sidebar_keyboard(false);
            return event.as_ptr();
        }
        if controller.handle_sidebar_key(event_ref) {
            ptr::null_mut()
        } else {
            event.as_ptr()
        }
    });
    let _token = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::KeyDown | NSEventMask::LeftMouseDown,
            &handler,
        )
    };
}
