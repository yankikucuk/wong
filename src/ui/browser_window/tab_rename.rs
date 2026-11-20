//! Renaming tabs in place (project decision 39), like Zen's tab renamer.
//!
//! A double-click on a tab's title, or Rename Tab in its menu, puts an
//! editable field over the title. Enter keeps the name, Esc (or an empty
//! name) goes back to the page title. Names are kept per tab, shown in the
//! tab list and the window title, and saved with the session.
//!
//! While the field is open the tab list is not rebuilt (a page changing its
//! own title would otherwise remove the field under the typing).
//!
//! The field is one of the round's (`design::fields`, decision 55): on the
//! field colour, outlined in the window's accent while it is edited, with
//! the caret in the accent, instead of the system's bezel and focus ring.

use std::collections::HashMap;
use std::ptr;

use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, Message, sel};
use objc2_app_kit::{NSButton, NSTextField, NSView};
use objc2_foundation::{NSNotification, NSRect};
use objc2_web_kit::WKWebView;

use super::{BrowserWindowController, TabLayout, page_key, tab_title, tab_views};
use crate::ui::design::fields;

/// An open rename field and the tab it renames.
pub struct Renaming {
    /// The editable field; its text becomes the name when kept.
    field: Retained<NSTextField>,
    /// The field's surface: what is put over the title and taken away.
    surface: Retained<NSView>,
    /// The title the field stands over; unseen while the field is open.
    title: Retained<NSButton>,
    /// The tab being renamed; the name goes to it even if the list
    /// changed while the field was open.
    web_view: Retained<WKWebView>,
}

/// Names users gave tabs, by page key.
pub type CustomTitles = HashMap<usize, String>;

impl BrowserWindowController {
    /// The name shown for `web_view`: the user's, or the page title.
    pub(super) fn display_title(&self, web_view: &WKWebView) -> String {
        self.ivars()
            .custom_titles
            .borrow()
            .get(&page_key(web_view))
            .cloned()
            .or_else(|| self.sleeping_title(web_view))
            .unwrap_or_else(|| tab_title(web_view))
    }

    /// The user's name for `web_view`, empty when it has none (session).
    pub(super) fn custom_title(&self, web_view: &WKWebView) -> String {
        self.ivars()
            .custom_titles
            .borrow()
            .get(&page_key(web_view))
            .cloned()
            .unwrap_or_default()
    }

    /// Names `web_view`'s tab `name`, trimmed and cut to 120 characters;
    /// an empty name gives the tab its page title back.
    pub(super) fn set_custom_title(&self, web_view: &WKWebView, name: &str) {
        let mut titles = self.ivars().custom_titles.borrow_mut();
        let name = name.trim();
        if name.is_empty() {
            titles.remove(&page_key(web_view));
        } else {
            titles.insert(page_key(web_view), name.chars().take(120).collect());
        }
    }

    /// Whether a rename field is open (the tab list waits meanwhile).
    pub(super) fn is_renaming(&self) -> bool {
        self.ivars().renaming.borrow().is_some()
    }

    /// Opens the rename field over `title_button` for the tab at `index`.
    pub(super) fn start_renaming(&self, index: usize, title_button: &NSButton) {
        self.finish_renaming(true);
        let Some(web_view) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let Some(row) = (unsafe { title_button.superview() }) else {
            return;
        };
        let mtm = self.mtm();
        let field = fields::text_field(&self.display_title(&web_view), &self.accent(), mtm);
        let frame = field_frame(title_button);
        let surface = fields::surface(&field, frame.size.height, mtm);
        field.setFont(title_button.font().as_deref());
        // Placed by its frame, over the title.
        surface.setTranslatesAutoresizingMaskIntoConstraints(true);
        surface.setFrame(frame);
        // The field colour lets what is under it show: the title waits
        // unseen (not hidden, which would move the row's other parts).
        title_button.setAlphaValue(0.0);
        unsafe {
            field.setTarget(Some(self));
            field.setAction(Some(sel!(finishTabRename:)));
            field.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
        if let Some(cell) = field.cell() {
            cell.setSendsActionOnEndEditing(true);
        }
        row.addSubview(&surface);
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&field));
        }
        unsafe { field.selectText(None) };
        *self.ivars().renaming.borrow_mut() = Some(Renaming {
            field,
            surface,
            title: title_button.retain(),
            web_view,
        });
    }

    /// Closes the rename field, keeping the typed name when `keep`.
    pub(super) fn finish_renaming(&self, keep: bool) {
        let Some(renaming) = self.ivars().renaming.borrow_mut().take() else {
            return;
        };
        if keep {
            self.set_custom_title(
                &renaming.web_view,
                &renaming.field.stringValue().to_string(),
            );
        }
        renaming.surface.removeFromSuperview();
        renaming.title.setAlphaValue(1.0);
        self.schedule_refresh();
    }

    /// Whether `field` is the open rename field.
    pub(super) fn is_rename_field(&self, field: &NSView) -> bool {
        self.ivars()
            .renaming
            .borrow()
            .as_ref()
            .is_some_and(|renaming| ptr::eq(&*renaming.field as &NSView, field))
    }

    /// Forgets the name of a closed tab.
    pub(super) fn forget_custom_title(&self, web_view: &WKWebView) {
        self.ivars()
            .custom_titles
            .borrow_mut()
            .remove(&page_key(web_view));
        let renaming_this = self
            .ivars()
            .renaming
            .borrow()
            .as_ref()
            .is_some_and(|renaming| ptr::eq(&*renaming.web_view, web_view));
        if renaming_this {
            self.finish_renaming(false);
        }
    }
}

/// The title button's frame, a little taller so the field's text sits where
/// the title was.
fn field_frame(title_button: &NSButton) -> NSRect {
    let mut frame = title_button.frame();
    frame.origin.y -= 2.0;
    frame.size.height += 4.0;
    frame
}

impl BrowserWindowController {
    /// The title button of the tab at `index` in the shown tab list: the
    /// strip with tabs on top, the list and the pinned grid in the sidebar.
    pub(super) fn tab_title_button(&self, index: usize) -> Option<Retained<NSButton>> {
        let ivars = self.ivars();
        let roots: Vec<Retained<NSView>> = match ivars.layout.get() {
            TabLayout::Top => ivars
                .tab_strip
                .get()
                .map(|strip| Retained::into_super(strip.stack.clone()))
                .into_iter()
                .collect(),
            TabLayout::Sidebar => ivars
                .sidebar
                .get()
                .map(|sidebar| {
                    vec![
                        Retained::into_super(sidebar.stack.clone()),
                        Retained::into_super(sidebar.pinned_grid.clone()),
                    ]
                })
                .unwrap_or_default(),
        };
        roots
            .iter()
            .find_map(|root| tab_views::find_title_button(root, index))
    }

    /// Esc in the rename field gives up the new name.
    pub(super) fn handle_rename_field_command(&self, command: Sel) -> bool {
        let cancel = command == sel!(cancelOperation:);
        if cancel {
            self.finish_renaming(false);
        }
        cancel
    }

    /// Whether `notification` comes from the open rename field.
    pub(super) fn notification_is_rename_field(&self, notification: &NSNotification) -> bool {
        notification
            .object()
            .and_then(|object| object.downcast::<NSView>().ok())
            .is_some_and(|view| self.is_rename_field(&view))
    }
}
