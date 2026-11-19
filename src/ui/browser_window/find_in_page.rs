//! Find in page: the window's side of the find bar.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    // MARK: Find in page
    /// Whether `notification` comes from the find bar's search field.
    pub(super) fn is_find_field(&self, notification: &NSNotification) -> bool {
        let Some(bar) = self.ivars().find_bar.get() else {
            return false;
        };
        notification.object().is_some_and(|object| {
            let field: &AnyObject = &bar.field;
            ptr::eq(&*object, field)
        })
    }

    /// Searches the selected tab with the bar's text, opening the bar if
    /// needed (⌘G with the bar closed).
    pub(super) fn find(&self, backwards: bool) {
        let (Some(bar), Some(web_view)) = (self.ivars().find_bar.get(), self.selected_web_view())
        else {
            return;
        };
        if !bar.is_visible() {
            bar.show();
        }
        bar.search(&web_view, backwards, self.mtm());
    }

    /// Turns the bar's case-sensitive option on or off and searches
    /// again with it, keeping the keyboard in the field.
    pub(super) fn toggle_find_case_sensitive(&self) {
        let Some(bar) = self.ivars().find_bar.get() else {
            return;
        };
        bar.toggle_case_sensitive();
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&bar.field));
        }
        self.find(false);
    }

    /// Closes the find bar and gives the page the keyboard back.
    pub(super) fn close_find_bar(&self) {
        let Some(bar) = self.ivars().find_bar.get() else {
            return;
        };
        bar.hide();
        if let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    /// Enter: next match; ⇧Enter: previous; Esc: close the bar.
    pub(super) fn handle_find_field_command(&self, command: Sel) -> bool {
        if command == sel!(insertNewline:) {
            let shift_held = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .is_some_and(|event| {
                    event
                        .modifierFlags()
                        .contains(objc2_app_kit::NSEventModifierFlags::Shift)
                });
            self.find(shift_held);
            return true;
        }
        if command == sel!(cancelOperation:) {
            self.close_find_bar();
            return true;
        }
        false
    }
}
