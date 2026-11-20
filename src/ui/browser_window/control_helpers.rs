//! Small helpers the window's menu and toolbar code repeats: the text a
//! menu item carries, its check mark, the clipboard, and the symbol and
//! label of the reload and reader controls.

use super::*;

/// The string a field menu item carries as its represented object
/// (`field_menu` encodes each choice as text), or `None` for an item
/// without one.
pub(super) fn represented_text(item: &NSMenuItem) -> Option<String> {
    item.representedObject()
        .and_then(|object| object.downcast::<NSString>().ok())
        .map(|text| text.to_string())
}

/// Shows or clears the check mark in front of a menu item.
pub(super) fn set_checked(item: &NSMenuItem, checked: bool) {
    item.setState(if checked {
        objc2_app_kit::NSControlStateValueOn
    } else {
        objc2_app_kit::NSControlStateValueOff
    });
}

/// Replaces the clipboard's contents with `text`.
pub(super) fn copy_to_clipboard(text: &str) {
    let pasteboard = objc2_app_kit::NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    unsafe {
        pasteboard.setString_forType(
            &NSString::from_str(text),
            objc2_app_kit::NSPasteboardTypeString,
        );
    }
}

/// Reload, or Stop while the page loads: symbol, label and action.
pub(super) fn reload_look(loading: bool) -> (&'static str, Text, objc2::runtime::Sel) {
    if loading {
        ("xmark", Text::MenuStop, sel!(stopLoading:))
    } else {
        ("arrow.clockwise", Text::ToolbarReload, sel!(reloadPage:))
    }
}

/// Filled page and "Hide Reader" while the reader view shows; outline and
/// "Show Reader" otherwise.
pub(super) fn reader_look(active: bool) -> (&'static str, Text) {
    if active {
        ("doc.plaintext.fill", Text::MenuHideReader)
    } else {
        ("doc.plaintext", Text::MenuShowReader)
    }
}
