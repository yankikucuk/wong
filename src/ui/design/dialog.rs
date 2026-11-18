//! What wong puts into its dialogs (decision 55, ADR 0034; decision 65/4A,
//! ADR 0043).
//!
//! The dialogs themselves are wong's own card windows
//! (`design::dialog_window`). What goes into them (a name field, a
//! password field, a list of choices) is built here from the redesign's
//! controls (ADR 0040), so a dialog's fields and switches look like the
//! Settings window's: a field is a well a step below the card with a
//! one-point rim, outlined in the accent while edited; a choice is the
//! redesign's capsule switch; a choice among several is the borderless
//! pop-up, its value aligned with the fields' text (decision 67a).

use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSBox, NSButton, NSColor, NSPopUpButton, NSSecureTextField, NSStackView,
    NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSSize};

use super::controls::{self, Weight};
use super::shape::{Corners, Fill, ShapeView};
use super::{colors, fields, palette, radius, space, switch as capsule_switch, type_size};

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
    let input = fields::text_field(value, &palette::ACCENT.color(), mtm);
    let surface = sized_surface(&input, placeholder, width, mtm);
    DialogField { input, surface }
}

/// A password field `width` wide.
pub fn secure_field(
    placeholder: Option<&str>,
    width: f64,
    mtm: MainThreadMarker,
) -> DialogField<NSSecureTextField> {
    let input = fields::secure_field(&palette::ACCENT.color(), mtm);
    let surface = sized_surface(&input, placeholder, width, mtm);
    DialogField { input, surface }
}

/// The surface of `field`, `width` wide: a well in the redesign's
/// recorder colour with a one-point rim (`fields::surface` gives the
/// outline in the accent while it is edited, drawn over the rim). A
/// dialog may lay its accessory out by its frame, so the surface has a
/// frame as well as constraints.
fn sized_surface(
    field: &NSTextField,
    placeholder: Option<&str>,
    width: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    if let Some(placeholder) = placeholder {
        field.setPlaceholderString(Some(&objc2_foundation::NSString::from_str(placeholder)));
    }
    let outline = fields::surface(field, fields::HEIGHT, mtm);
    field.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    if let Some(outline) = outline.downcast_ref::<NSBox>() {
        // The well below draws the fill and the rim; the box keeps only
        // the accent outline it shows while the field is edited.
        outline.setFillColor(&NSColor::clearColor());
    }
    let well = ShapeView::new(
        Fill::Solid(palette::RECORDER),
        Corners::Radius(radius::CONTROL.min(radius::capsule(fields::HEIGHT))),
        mtm,
    );
    well.set_rim(Some((palette::RECORDER_RIM, colors::HAIRLINE_WIDTH)));
    well.addSubview(&outline);
    for constraint in [
        outline
            .topAnchor()
            .constraintEqualToAnchor(&well.topAnchor()),
        outline
            .bottomAnchor()
            .constraintEqualToAnchor(&well.bottomAnchor()),
        outline
            .leadingAnchor()
            .constraintEqualToAnchor(&well.leadingAnchor()),
        outline
            .trailingAnchor()
            .constraintEqualToAnchor(&well.trailingAnchor()),
        well.widthAnchor().constraintEqualToConstant(width),
        well.heightAnchor()
            .constraintEqualToConstant(fields::HEIGHT),
    ] {
        constraint.setActive(true);
    }
    well.setTranslatesAutoresizingMaskIntoConstraints(true);
    well.setFrameSize(NSSize::new(width, fields::HEIGHT));
    Retained::into_super(well)
}

/// How far in from the control column a dialog pop-up starts, so its value
/// lines up with a field's text: the text starts 10 points into its well
/// (`fields::surface` insets the field by `space::SMALL`, the text cell
/// pads it by 2), and a borderless pop-up cell draws its value 5 points
/// into its own frame (measured on macOS 27).
pub const VALUE_INSET: f64 = 5.0;

/// A pop-up for a dialog (decision 67a): the redesign's borderless pop-up
/// (`popup::fitting_popup`, made by the caller with its items) laid out
/// in a box `width` wide and as high as a field, its value starting where
/// a field's text starts and the chevron disc right after it.
pub fn popup(popup: &NSPopUpButton, width: f64, mtm: MainThreadMarker) -> Retained<NSView> {
    super::popup::leading_popup(popup, width, FIELD_HEIGHT, VALUE_INSET, mtm)
}

/// The redesign's switch for a dialog, on or off, with `label` as what
/// VoiceOver says. It sends nothing: the dialog reads its `state()` when
/// it is confirmed.
pub fn switch(on: bool, label: &str, mtm: MainThreadMarker) -> Retained<NSButton> {
    // `switch` wants a target and an action; the dialog needs neither.
    let placeholder = NSObject::new();
    let switch = capsule_switch::switch(on, label, objc2::sel!(self), &placeholder, mtm);
    unsafe {
        switch.setTarget(None);
        switch.setAction(None);
    }
    switch
}

/// A choice that is on or off: the round's switch with `title` beside
/// it. Returns the row for the dialog and the switch, whose `state()`
/// the dialog reads when it is confirmed.
pub fn switch_row(
    title: &str,
    on: bool,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let switch = switch(on, title, mtm);
    let label = controls::label(title, type_size::BODY, Weight::Regular, mtm);
    label.setTextColor(Some(&palette::TEXT_PRIMARY.color()));
    // VoiceOver reads the switch, which carries the same words.
    label.setAccessibilityElement(false);
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::SMALL);
    row.addArrangedSubview(&switch);
    row.addArrangedSubview(&label);
    (Retained::into_super(row), switch)
}
