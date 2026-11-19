//! The page card (project decision 36, design round inspired by Zen).
//!
//! Web pages do not touch the window edges. They sit on a card with rounded
//! corners; `window_layout` places it a few points from the window edges on
//! the window's ground, so the sidebar and the space around the page read
//! as one surface and the page as the thing on it.
//!
//! The card is filled with the card colour (what shows before a page
//! paints) and outlined with a hairline. In light appearance it also has a
//! faint shadow; in dark appearance the hairline alone separates it
//! (decision 55, ADR 0034).
//!
//! Two views make the card because a layer cannot both clip its content to
//! rounded corners and draw a shadow outside them: `frame` draws the
//! shadow, `content` (inside it, same size) clips the web view, the waiting
//! note, the loading line and the find bar, and draws the hairline over
//! their edge.

use crate::ui::design::corners::ConcentricView;
use crate::ui::design::{colors, radius};
use objc2::rc::Retained;
use objc2_app_kit::{NSLayoutConstraint, NSView};
use objc2_foundation::{MainThreadMarker, NSSize};

/// The card's smallest corner radius. Its actual corners are concentric
/// with the window's, computed by AppKit (`design::corners`, decision 50);
/// on a 16 pt window corner with the 8 pt inset that is this value.
pub const CORNER_RADIUS: f64 = radius::CARD;

/// The card's shadow in light appearance.
const LIGHT_SHADOW_OPACITY: f32 = 0.08;
/// How far the light shadow spreads, in points.
const LIGHT_SHADOW_RADIUS: f64 = 10.0;

/// The two views of the card (see the module comment for why two).
pub struct PageCard {
    /// The card as placed in the window; draws the shadow.
    pub frame: Retained<NSView>,
    /// Holds everything shown on the page; clips to the rounded corners.
    pub content: Retained<NSView>,
}

impl PageCard {
    /// A card in `colour`: the card token of a standard or of a private
    /// window.
    pub fn new(colour: colors::Token, mtm: MainThreadMarker) -> PageCard {
        let frame = make_shadow(mtm);
        let content = make_clipping_content(colour, mtm);
        frame.addSubview(&content);
        for constraint in fill(&content, &frame) {
            constraint.setActive(true);
        }
        PageCard { frame, content }
    }
}

/// The outer view: no fill of its own, only the light-appearance shadow.
fn make_shadow(mtm: MainThreadMarker) -> Retained<NSView> {
    let shadow = ConcentricView::new(CORNER_RADIUS, mtm);
    shadow.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = shadow.layer() {
        layer.setShadowRadius(LIGHT_SHADOW_RADIUS);
        layer.setShadowOffset(NSSize::new(0.0, -1.0));
    }
    // A faint, wide shadow in light appearance only: the card lifts off
    // without a dark edge. In dark appearance the hairline does that.
    shadow.set_light_shadow(LIGHT_SHADOW_OPACITY);
    Retained::into_super(shadow)
}

/// The inner view: filled with `colour`, outlined with the hairline and
/// clipping what it holds to the card's corners.
fn make_clipping_content(colour: colors::Token, mtm: MainThreadMarker) -> Retained<NSView> {
    let content = ConcentricView::new(CORNER_RADIUS, mtm);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = content.layer() {
        layer.setMasksToBounds(true);
    }
    content.set_fill(colour);
    content.set_outline(colors::HAIRLINE);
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
