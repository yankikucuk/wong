//! The redesign's switch (ADR 0040): LookAway's macOS 26 switch, a slim
//! capsule track with a pill-shaped knob that is wider than it is tall.
//! On, the track is the accent and the knob a blue-tinted white; off, the
//! track is a quiet grey and the knob light.
//!
//! It is a toggle button showing one picture per state, so an action
//! reads its `state()` like any checkbox's, and keyboard focus, the
//! Space key and VoiceOver work as for any button. The system's
//! `NSSwitch` cannot be tinted: it takes the user's accent colour, and
//! the redesign's accent is LookAway's blue whatever that is.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Sel};
use objc2_app_kit::{
    NSAccessibility, NSBezierPath, NSButton, NSButtonType, NSCellImagePosition,
    NSControlStateValueOff, NSControlStateValueOn, NSImage, NSLayoutConstraintOrientation,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

use super::colors::Token;
use super::palette;

/// The track's width, in points (measured on LookAway's screenshots).
pub const TRACK_WIDTH: f64 = 36.0;
/// The track's height, in points.
pub const TRACK_HEIGHT: f64 = 16.0;
/// The pill knob's width: wider than tall, the macOS 26 shape.
const KNOB_WIDTH: f64 = 21.0;
/// Between the track's edge and the knob.
const KNOB_INSET: f64 = 2.0;

/// A switch, on or off, with `label` as what VoiceOver says. A click
/// toggles it and sends `action` to `target`; read the new value with
/// `state()`.
pub fn switch(
    on: bool,
    label: &str,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = unsafe {
        NSButton::buttonWithImage_target_action(
            &switch_image(false),
            Some(target),
            Some(action),
            mtm,
        )
    };
    button.setButtonType(NSButtonType::Toggle);
    button.setAlternateImage(Some(&switch_image(true)));
    button.setBordered(false);
    button.setImagePosition(NSCellImagePosition::ImageOnly);
    button.setState(if on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    button.setAccessibilityLabel(Some(&NSString::from_str(label)));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    for orientation in [
        NSLayoutConstraintOrientation::Horizontal,
        NSLayoutConstraintOrientation::Vertical,
    ] {
        button.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            orientation,
        );
        button.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            orientation,
        );
    }
    button
}

/// The picture of a switch in either state. The colours are tokens, so
/// the picture is drawn again for light and dark mode.
fn switch_image(on: bool) -> Retained<NSImage> {
    let (track, knob): (Token, Token) = if on {
        (palette::ACCENT, palette::SWITCH_ON_KNOB)
    } else {
        (palette::SWITCH_OFF_TRACK, palette::SWITCH_OFF_KNOB)
    };
    let draw = block2::RcBlock::new(move |bounds: NSRect| {
        let track_radius = bounds.size.height / 2.0;
        track.color().setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(bounds, track_radius, track_radius)
            .fill();
        let knob_height = bounds.size.height - 2.0 * KNOB_INSET;
        let knob_left = if on {
            bounds.size.width - KNOB_INSET - KNOB_WIDTH
        } else {
            KNOB_INSET
        };
        let knob_rect = NSRect::new(
            NSPoint::new(bounds.origin.x + knob_left, bounds.origin.y + KNOB_INSET),
            NSSize::new(KNOB_WIDTH, knob_height),
        );
        knob.color().setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            knob_rect,
            knob_height / 2.0,
            knob_height / 2.0,
        )
        .fill();
        Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(
        NSSize::new(TRACK_WIDTH, TRACK_HEIGHT),
        false,
        &draw,
    )
}
