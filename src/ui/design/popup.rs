//! The borderless pop-up (ADR 0040): LookAway shows a choice as its value
//! in the primary colour, with no bezel round it, followed by a 20-point
//! disc in the control fill that holds a small up-and-down chevron.
//!
//! The value is a real `NSPopUpButton`, drawn without its border and its
//! own arrows, so its menu, keyboard handling, `indexOfSelectedItem` and
//! VoiceOver stay the system's. The disc is a button that clicks the
//! pop-up, so either opens the menu.

use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadOnly, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSLayoutConstraintOrientation, NSLineBreakMode,
    NSPopUpArrowPosition, NSPopUpButton, NSPopUpButtonCell, NSStackView, NSTextAlignment,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

use super::controls::{self, Weight};
use super::palette;
use super::shape::{Corners, Fill, ShapeView};
use super::tokens::{space, type_size};

/// The chevron disc's diameter, in points.
pub const DISC_SIZE: f64 = 20.0;
/// The chevrons' point size inside the disc.
const CHEVRON_SIZE: f64 = 9.0;
/// The widest a pop-up's value may get before it ends in an ellipsis,
/// so a long item never pushes a row's title out of the card.
pub const MAXIMUM_VALUE_WIDTH: f64 = 300.0;

/// A borderless pop-up offering `titles`, the one at `selected` shown. A
/// choice sends `action` to `target` with the pop-up as sender. Returns
/// the view to lay out (value and disc) and the pop-up itself, for
/// adding items with pictures or a spoken label.
pub fn borderless_popup(
    titles: &[&str],
    selected: usize,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSPopUpButton>) {
    let popup: Retained<NSPopUpButton> = unsafe {
        msg_send![
            NSPopUpButton::alloc(mtm),
            initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(120.0, 22.0)),
            pullsDown: false
        ]
    };
    for title in titles {
        popup.addItemWithTitle(&NSString::from_str(title));
    }
    popup.selectItemAtIndex(selected as isize);
    popup.setBordered(false);
    popup.setFont(Some(&controls::font(type_size::BODY, Weight::Regular)));
    popup.setAlignment(NSTextAlignment::Right);
    if let Some(cell) = popup
        .cell()
        .and_then(|cell| cell.downcast::<NSPopUpButtonCell>().ok())
    {
        // The disc is the arrow; the cell draws none of its own.
        cell.setArrowPosition(NSPopUpArrowPosition::NoArrow);
        cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
    unsafe {
        popup.setTarget(Some(target));
        popup.setAction(Some(action));
    }
    popup.setTranslatesAutoresizingMaskIntoConstraints(false);
    popup
        .widthAnchor()
        .constraintLessThanOrEqualToConstant(MAXIMUM_VALUE_WIDTH)
        .setActive(true);

    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::EXTRA_SMALL);
    // In the trailing gravity area, so the disc ends where the row ends
    // even when the row is given more room than the value needs.
    row.addView_inGravity(&popup, objc2_app_kit::NSStackViewGravity::Trailing);
    row.addView_inGravity(
        &chevron_disc(&popup, mtm),
        objc2_app_kit::NSStackViewGravity::Trailing,
    );
    for orientation in [
        NSLayoutConstraintOrientation::Horizontal,
        NSLayoutConstraintOrientation::Vertical,
    ] {
        // High, not required: a stack view ignores a required hugging
        // priority.
        row.setHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultHigh,
            orientation,
        );
    }
    (Retained::into_super(row), popup)
}

/// The 20-point disc with the up-and-down chevron. Clicking it clicks
/// `popup`; VoiceOver skips it, since the pop-up says the same.
fn chevron_disc(popup: &NSPopUpButton, mtm: MainThreadMarker) -> Retained<NSView> {
    let disc = ShapeView::new(Fill::Solid(palette::CONTROL), Corners::Capsule, mtm);
    let image = controls::tinted_symbol_image(
        "chevron.up.chevron.down",
        CHEVRON_SIZE,
        Weight::Bold,
        &palette::TEXT_PRIMARY.color(),
    );
    let button = unsafe {
        NSButton::buttonWithImage_target_action(&image, Some(popup), Some(sel!(performClick:)), mtm)
    };
    button.setBordered(false);
    button.setAccessibilityElement(false);
    button.setRefusesFirstResponder(true);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    disc.addSubview(&button);
    for constraint in [
        disc.widthAnchor().constraintEqualToConstant(DISC_SIZE),
        disc.heightAnchor().constraintEqualToConstant(DISC_SIZE),
        button
            .centerXAnchor()
            .constraintEqualToAnchor(&disc.centerXAnchor()),
        button
            .centerYAnchor()
            .constraintEqualToAnchor(&disc.centerYAnchor()),
        button.widthAnchor().constraintEqualToConstant(DISC_SIZE),
        button.heightAnchor().constraintEqualToConstant(DISC_SIZE),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(disc)
}

/// The pop-up inside a view [`borderless_popup`] made, or inside a row
/// that holds one a few levels down, so a row can give it its title as
/// the spoken label.
pub fn find_popup(view: &NSView) -> Option<Retained<NSPopUpButton>> {
    if let Some(popup) = view.downcast_ref::<NSPopUpButton>() {
        return Some(popup.retain());
    }
    view.subviews().iter().find_map(|child| find_popup(&child))
}

/// Gives `popup` the spoken label `label` ("Language"), so VoiceOver
/// reads the row's name with the value.
pub fn set_spoken_label(popup: &NSPopUpButton, label: &str) {
    popup.setAccessibilityLabel(Some(&NSString::from_str(label)));
}
