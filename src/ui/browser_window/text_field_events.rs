//! Which of the window's text fields an editing event belongs to (the
//! address field, the find bar, the rename field, the library's search)
//! and handing it to that field's code.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    /// Editing ended in one of the window's fields: the rename field keeps
    /// its name; the address field's suggestions go and, unless editing
    /// starts again at once, the floating address bar closes.
    pub(super) fn text_editing_ended(&self, notification: &NSNotification) {
        if self.notification_is_rename_field(notification) {
            // Enter or leaving the field keeps the name.
            self.finish_renaming(true);
            return;
        }
        if !self.is_find_field(notification) {
            self.hide_suggestions();
            // Decided on the next pass: focusing the field again (⌘L
            // while already typing) ends and restarts editing, and the
            // palette must stay open then.
            let none: Option<&AnyObject> = None;
            unsafe {
                let _: () = msg_send![
                    self,
                    performSelector: sel!(closeAddressPaletteIfIdle:),
                    withObject: none,
                    afterDelay: 0.0f64
                ];
            }
            // The floating sidebar stayed open for typing; now it may go.
            self.conceal_floating_sidebar_when_idle();
        }
    }

    /// Hands a key command typed in one of the window's fields (library
    /// search, rename, find, address) to that field's handler; returns
    /// whether it was handled.
    pub(super) fn text_field_command(&self, control: &NSControl, command: Sel) -> bool {
        let in_find_field = self
            .ivars()
            .find_bar
            .get()
            .is_some_and(|bar| ptr::eq(&**bar.field as &NSControl, control));
        if let Some(handled) = self.handle_library_field_command(control, command) {
            handled
        } else if self.is_rename_field(control) {
            self.handle_rename_field_command(command)
        } else if in_find_field {
            self.handle_find_field_command(command)
        } else if self.handle_address_field_command(command) {
            true
        } else {
            self.leave_floating_address_field(command)
        }
    }
}
