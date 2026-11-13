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

use crate::ui::design::corners::ConcentricView;
use crate::ui::design::radius;
use objc2::rc::Retained;
use objc2_app_kit::{NSLayoutConstraint, NSView};
use objc2_foundation::{MainThreadMarker, NSSize};

/// The card's smallest corner radius. Its actual corners are concentric
/// with the window's, computed by AppKit (`design::corners`, decision 50);
/// on a 16 pt window corner with the 8 pt inset that is this value.
pub const CORNER_RADIUS: f64 = radius::CARD;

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
    let shadow = ConcentricView::new(CORNER_RADIUS, mtm);
    shadow.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = shadow.layer() {
        // A faint, wide shadow: the card lifts off without a dark edge.
        layer.setShadowOpacity(0.12);
        layer.setShadowRadius(10.0);
        layer.setShadowOffset(NSSize::new(0.0, -1.0));
    }
    Retained::into_super(shadow)
}

fn make_clipping_content(mtm: MainThreadMarker) -> Retained<NSView> {
    let content = ConcentricView::new(CORNER_RADIUS, mtm);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = content.layer() {
        layer.setMasksToBounds(true);
    }
    Retained::into_super(content)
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
