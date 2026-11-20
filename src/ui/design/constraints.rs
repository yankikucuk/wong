//! The Auto Layout helpers every component repeats: pinning a view to all
//! four edges of its container, centring it in one, and turning a list of
//! constraints on.
//!
//! `NSLayoutConstraint::activateConstraints` wants an `NSArray`; most of
//! wong's layout code builds plain Rust arrays and vectors of constraints,
//! so [`activate`] takes a slice instead.

use objc2::rc::Retained;
use objc2_app_kit::{NSLayoutConstraint, NSView};

/// The constraints that pin `view`'s four edges to `container`'s, not yet
/// active, so a caller can add more before turning them all on.
pub fn fill(view: &NSView, container: &NSView) -> Vec<Retained<NSLayoutConstraint>> {
    vec![
        view.topAnchor()
            .constraintEqualToAnchor(&container.topAnchor()),
        view.bottomAnchor()
            .constraintEqualToAnchor(&container.bottomAnchor()),
        view.leadingAnchor()
            .constraintEqualToAnchor(&container.leadingAnchor()),
        view.trailingAnchor()
            .constraintEqualToAnchor(&container.trailingAnchor()),
    ]
}

/// The constraints that centre `view` in `container` on both axes, not
/// yet active, so a caller can add its size before turning them all on.
pub fn centre(view: &NSView, container: &NSView) -> Vec<Retained<NSLayoutConstraint>> {
    vec![
        view.centerXAnchor()
            .constraintEqualToAnchor(&container.centerXAnchor()),
        view.centerYAnchor()
            .constraintEqualToAnchor(&container.centerYAnchor()),
    ]
}

/// Turns every one of `constraints` on.
pub fn activate(constraints: &[Retained<NSLayoutConstraint>]) {
    for constraint in constraints {
        constraint.setActive(true);
    }
}
