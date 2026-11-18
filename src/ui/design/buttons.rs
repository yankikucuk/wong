//! Filled buttons (ADR 0040): LookAway's push buttons, a word on a small
//! rounded fill one step above the card, with no bezel and no border.
//! Settings has no blue default button; [`ButtonStyle::Primary`] (the
//! accent fill) is for the one command a dialog or panel leads with,
//! from R3 on. [`ButtonStyle::Destructive`] keeps the quiet fill and puts
//! the words in red.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::{NSButton, NSLayoutConstraintOrientation, NSView};
use objc2_foundation::{MainThreadMarker, NSString};

use super::controls::{self, Weight};
use super::palette;
use super::shape::{Corners, Fill, ShapeView};
use super::tokens::{radius, space, type_size};

/// A filled button's height, in points (measured on LookAway).
pub const HEIGHT: f64 = 24.0;

/// How a filled button is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    /// The everyday button: the control fill and primary words.
    Secondary,
    /// The command a surface leads with: the accent fill, white words.
    Primary,
    /// A command that removes something: the control fill, red words.
    Destructive,
}

/// A filled button saying `title`. Returns the fill to lay out and the
/// button inside it, which the caller may give an identifier, a tag, a
/// key equivalent or a spoken label.
pub fn filled_button(
    title: &str,
    style: ButtonStyle,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSButton>) {
    let fill = match style {
        ButtonStyle::Primary => palette::ACCENT,
        ButtonStyle::Secondary | ButtonStyle::Destructive => palette::CONTROL,
    };
    let words = match style {
        ButtonStyle::Primary => palette::ON_ACCENT,
        ButtonStyle::Secondary => palette::TEXT_PRIMARY,
        ButtonStyle::Destructive => palette::DANGER,
    };
    let surface = ShapeView::new(Fill::Solid(fill), Corners::Radius(radius::BUTTON), mtm);
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(title),
            Some(target),
            Some(action),
            mtm,
        )
    };
    button.setBordered(false);
    let weight = if style == ButtonStyle::Primary {
        Weight::Semibold
    } else {
        Weight::Regular
    };
    button.setFont(Some(&controls::font(type_size::BODY, weight)));
    button.setContentTintColor(Some(&words.color()));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    surface.addSubview(&button);
    for constraint in [
        button
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&surface.leadingAnchor(), space::MEDIUM),
        button
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&surface.trailingAnchor(), -space::MEDIUM),
        button
            .centerYAnchor()
            .constraintEqualToAnchor(&surface.centerYAnchor()),
        surface.heightAnchor().constraintEqualToConstant(HEIGHT),
    ] {
        constraint.setActive(true);
    }
    for view in [&*surface as &NSView, &*button] {
        view.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            NSLayoutConstraintOrientation::Horizontal,
        );
        view.setContentCompressionResistancePriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityRequired,
            NSLayoutConstraintOrientation::Horizontal,
        );
    }
    (Retained::into_super(surface), button)
}

/// A shortcut recorder's height, in points.
pub const RECORDER_HEIGHT: f64 = 26.0;
/// The clear button's symbol size inside a recorder.
const CLEAR_SYMBOL_SIZE: f64 = 13.0;

/// What a shortcut recorder shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecorderState {
    /// No shortcut: a placeholder in the secondary colour.
    Empty,
    /// The keys of a shortcut, in the primary colour.
    Keys,
    /// Waiting for keys: a prompt in the secondary colour and the
    /// outline in the accent, so the recorder that listens is plain.
    Recording,
}

/// A shortcut recorder as LookAway draws one: a capsule with a
/// one-point outline, a step darker than the card, `title` centred in it
/// as `state` says, and, when `clear` is given, a small ⓧ at its far end
/// that sends that action. `width` keeps recorders in a column. Returns
/// the capsule, the button that records and the clear button, if any.
pub fn recorder_capsule(
    title: &str,
    state: RecorderState,
    action: Sel,
    clear: Option<Sel>,
    target: &AnyObject,
    width: f64,
    mtm: MainThreadMarker,
) -> (
    Retained<NSView>,
    Retained<NSButton>,
    Option<Retained<NSButton>>,
) {
    let capsule = ShapeView::new(Fill::Solid(palette::RECORDER), Corners::Capsule, mtm);
    capsule.set_rim(Some(if state == RecorderState::Recording {
        (palette::ACCENT, super::colors::FOCUS_OUTLINE_WIDTH)
    } else {
        (palette::RECORDER_RIM, super::colors::HAIRLINE_WIDTH)
    }));
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(title),
            Some(target),
            Some(action),
            mtm,
        )
    };
    button.setBordered(false);
    button.setFont(Some(&controls::font(type_size::BODY, Weight::Regular)));
    button.setContentTintColor(Some(
        &if state == RecorderState::Keys {
            palette::TEXT_PRIMARY
        } else {
            palette::TEXT_SECONDARY
        }
        .color(),
    ));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    capsule.addSubview(&button);
    let mut constraints = vec![
        capsule.widthAnchor().constraintEqualToConstant(width),
        capsule
            .heightAnchor()
            .constraintEqualToConstant(RECORDER_HEIGHT),
        button
            .topAnchor()
            .constraintEqualToAnchor(&capsule.topAnchor()),
        button
            .bottomAnchor()
            .constraintEqualToAnchor(&capsule.bottomAnchor()),
        button
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&capsule.leadingAnchor(), space::SMALL),
    ];
    let clear_button = clear.map(|clear_action| {
        let image = controls::two_tone_symbol_image(
            "xmark.circle.fill",
            CLEAR_SYMBOL_SIZE,
            Weight::Regular,
            &palette::RECORDER.color(),
            &palette::TEXT_SECONDARY.color(),
        );
        let clear_button = unsafe {
            NSButton::buttonWithImage_target_action(&image, Some(target), Some(clear_action), mtm)
        };
        clear_button.setBordered(false);
        clear_button.setTranslatesAutoresizingMaskIntoConstraints(false);
        capsule.addSubview(&clear_button);
        constraints.extend([
            clear_button
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&capsule.trailingAnchor(), -space::TIGHT),
            clear_button
                .centerYAnchor()
                .constraintEqualToAnchor(&capsule.centerYAnchor()),
        ]);
        clear_button
    });
    // The keys stay centred in the capsule; the clear button sits over
    // the far end of the recording button's area.
    constraints.push(
        button
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&capsule.trailingAnchor(), -space::SMALL),
    );
    for constraint in constraints {
        constraint.setActive(true);
    }
    (Retained::into_super(capsule), button, clear_button)
}
