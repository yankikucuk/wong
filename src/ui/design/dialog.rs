//! What wong puts into its dialogs (decision 55, ADR 0034, the sweep).
//!
//! The dialogs themselves are the system's alerts and sheets, as the
//! menus are the system's menus: their window, their title and their
//! buttons are drawn by AppKit and are not restyled. What wong adds to
//! them (a name field, a password field, a list of choices) is built
//! here from the round's own controls, so a dialog's fields and switches
//! look like every other field and switch of wong: the field colour with
//! an accent outline and caret while edited, the capsule switch instead
//! of the system's checkbox.

use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSButton, NSSecureTextField, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSSize, NSString};

use super::controls::{self, Weight};
use super::{colors, fields, panel, space, type_size};

/// Adds the "Cancel" button to `alert` and gives it the Escape key.
/// AppKit gives Escape only to a button titled exactly "Cancel", so in
/// Turkish ("Vazgeç") Escape did nothing without this. Every alert of
/// wong with a Cancel button adds it here.
pub fn add_cancel_button(alert: &objc2_app_kit::NSAlert) {
    let button = alert.addButtonWithTitle(&NSString::from_str(crate::localization::text(
        crate::localization::Text::DialogCancel,
    )));
    give_escape_key(&button);
}

/// Adds a button titled `title` that dismisses `alert` the way Cancel
/// would ("Later", "Don't Allow"), and gives it the Escape key, which
/// AppKit gives only to a button titled "Cancel". Escape then picks the
/// answer that changes nothing (or the safer one, for a permission).
pub fn add_dismiss_button(alert: &objc2_app_kit::NSAlert, title: &str) {
    let button = alert.addButtonWithTitle(&NSString::from_str(title));
    give_escape_key(&button);
}

/// Makes Escape press `button`.
fn give_escape_key(button: &NSButton) {
    button.setKeyEquivalent(&NSString::from_str("\u{1b}"));
}

/// How high a dialog's field is.
pub const FIELD_HEIGHT: f64 = fields::HEIGHT;

/// A dialog's text field: the field the dialog reads and focuses, and the
/// surface it stands on, which is what goes into the dialog.
pub struct DialogField<Field> {
    pub input: Retained<Field>,
    pub surface: Retained<NSView>,
}

/// A text field `width` wide holding `value`, with `placeholder` shown
/// while it is empty.
pub fn text_field(
    value: &str,
    placeholder: Option<&str>,
    width: f64,
    mtm: MainThreadMarker,
) -> DialogField<NSTextField> {
    let input = fields::text_field(value, &colors::ACCENT.color(), mtm);
    let surface = sized_surface(&input, placeholder, width, mtm);
    DialogField { input, surface }
}

/// A password field `width` wide.
pub fn secure_field(
    placeholder: Option<&str>,
    width: f64,
    mtm: MainThreadMarker,
) -> DialogField<NSSecureTextField> {
    let input = fields::secure_field(&colors::ACCENT.color(), mtm);
    let surface = sized_surface(&input, placeholder, width, mtm);
    DialogField { input, surface }
}

/// The surface of `field`, `width` wide. An alert lays its accessory view
/// out by its frame, so the surface has a frame as well as constraints.
fn sized_surface(
    field: &NSTextField,
    placeholder: Option<&str>,
    width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    if let Some(placeholder) = placeholder {
        field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
    }
    let surface = fields::surface(field, fields::HEIGHT, mtm);
    surface.setTranslatesAutoresizingMaskIntoConstraints(true);
    surface.setFrameSize(NSSize::new(width, fields::HEIGHT));
    surface
        .widthAnchor()
        .constraintEqualToConstant(width)
        .setActive(true);
    surface
}

/// A choice that is on or off: the round's switch with `title` beside
/// it. Returns the row for the dialog and the switch, whose `state()`
/// the dialog reads when it is confirmed.
pub fn switch_row(
    title: &str,
    on: bool,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let switch = panel::quiet_switch(on, &colors::ACCENT.color(), title, mtm);
    // The words are beside the switch; a tooltip would repeat them.
    switch.setToolTip(None);
    let label = controls::label(title, type_size::BODY, Weight::Regular, mtm);
    // VoiceOver reads the switch, which carries the same words.
    label.setAccessibilityElement(false);
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::SMALL);
    row.addArrangedSubview(&switch);
    row.addArrangedSubview(&label);
    (Retained::into_super(row), switch)
}
