//! The page card (project decision 36, design round inspired by Zen).
//!
//! Web pages do not touch the window edges. They sit on a card with rounded
//! corners and a soft shadow; `window_layout` places it a few points from
//! the window edges over the sidebar material, so the sidebar and the space
//! around the page read as one surface and the page as the thing on it.
//!
//! Two views make the card because a layer cannot both clip its content to
//! rounded corners and draw a shadow outside them: `frame` draws the
//! shadow, `content` (inside it, same size) clips the web view, the waiting
//! note, the loading line and the find bar.

use objc2::rc::Retained;
use objc2_app_kit::{NSLayoutConstraint, NSView};
use objc2_foundation::{MainThreadMarker, NSSize};

/// The window's own corner radius on macOS 26 and 27, measured from
/// captures (35 pixels at 2x, the continuous curve reaching a little past
/// the radius). AppKit does not publish it.
const WINDOW_CORNER_RADIUS: f64 = 16.0;
/// How far the card sits in from the window edges (`window_layout`).
const CARD_INSET: f64 = 8.0;
/// Concentric with the window's corner (decision 43): the card's curve is
/// the window's, moved in by the inset, as Apple's guidelines ask.
pub const CORNER_RADIUS: f64 = WINDOW_CORNER_RADIUS - CARD_INSET;

pub struct PageCard {
    /// The card as placed in the window; draws the shadow.
    pub frame: Retained<NSView>,
    /// Holds everything shown on the page; clips to the rounded corners.
    pub content: Retained<NSView>,
}

impl PageCard {
    pub fn new(mtm: MainThreadMarker) -> PageCard {
        let frame = make_shadow(mtm);
        let content = make_clipping_content(mtm);
        frame.addSubview(&content);
        for constraint in fill(&content, &frame) {
            constraint.setActive(true);
        }
        PageCard { frame, content }
    }
}

fn make_shadow(mtm: MainThreadMarker) -> Retained<NSView> {
    let shadow = NSView::new(mtm);
    shadow.setWantsLayer(true);
    shadow.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = shadow.layer() {
        // A faint, wide shadow: the card lifts off without a dark edge.
        layer.setShadowOpacity(0.12);
        layer.setShadowRadius(10.0);
        layer.setShadowOffset(NSSize::new(0.0, -1.0));
        layer.setCornerRadius(CORNER_RADIUS);
        layer.setCornerCurve(unsafe { objc2_quartz_core::kCACornerCurveContinuous });
    }
    shadow
}

fn make_clipping_content(mtm: MainThreadMarker) -> Retained<NSView> {
    let content = NSView::new(mtm);
    content.setWantsLayer(true);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = content.layer() {
        layer.setCornerRadius(CORNER_RADIUS);
        layer.setCornerCurve(unsafe { objc2_quartz_core::kCACornerCurveContinuous });
        layer.setMasksToBounds(true);
    }
    content
}

/// Constraints pinning `view` to every edge of `container`.
pub fn fill(view: &NSView, container: &NSView) -> [Retained<NSLayoutConstraint>; 4] {
    [
        view.topAnchor()
            .constraintEqualToAnchor(&container.topAnchor()),
        view.leadingAnchor()
            .constraintEqualToAnchor(&container.leadingAnchor()),
        view.trailingAnchor()
            .constraintEqualToAnchor(&container.trailingAnchor()),
        view.bottomAnchor()
            .constraintEqualToAnchor(&container.bottomAnchor()),
    ]
}
