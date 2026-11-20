//! A view that draws one rounded shape: the fill, gradient and rim behind
//! the redesign's components (ADR 0040): grouped cards, the floating
//! sidebar's tint, filled buttons, the pop-up's chevron disc, navigation
//! icon tiles, grey icon circles and the chosen tile's ring.
//!
//! It draws in `drawRect:`, where a dynamic colour resolves for the
//! appearance being drawn, so a shape follows light and dark mode by
//! itself. (`NSBox` does too, but cannot draw a gradient, a capsule that
//! follows its height, or a rim without a fill.)

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAppearanceCustomization, NSBezierPath, NSGradient, NSView};
use objc2_foundation::{MainThreadMarker, NSRect};

use super::colors::Token;

/// How a shape is filled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// Nothing: a rim alone (the chosen tile's ring).
    None,
    /// One colour token.
    Solid(Token),
    /// A vertical gradient from `top` to `bottom` (the ramp's tiles).
    Gradient {
        /// The colour at the shape's top edge.
        top: Token,
        /// The colour at its bottom edge.
        bottom: Token,
    },
}

/// How round a shape's corners are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corners {
    /// A fixed radius, in points.
    Radius(f64),
    /// Half the shape's height: a capsule, or a circle when square.
    Capsule,
    /// `radius` at the top corners, the bottom ones, both or neither: a
    /// piece of a card that is drawn row by row (the Shortcuts list,
    /// whose rows a table builds one at a time).
    Partial {
        /// The radius of the rounded corners.
        radius: f64,
        /// Whether the two top corners are rounded.
        top: bool,
        /// Whether the two bottom corners are rounded.
        bottom: bool,
    },
}

/// What a [`ShapeView`] draws. The fields are cells so a shape can change
/// after it is built (a choice tile's ring showing the keyboard focus).
pub struct ShapeIvars {
    fill: Cell<Fill>,
    rim: Cell<Option<(Token, f64)>>,
    corners: Cell<Corners>,
}

define_class!(
    /// Draws one rounded shape and nothing else; its subviews draw over it.
    // SAFETY: NSView allows subclassing; the ivars hold plain values.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongShapeView"]
    #[ivars = ShapeIvars]
    pub struct ShapeView;

    impl ShapeView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            self.draw();
        }

        /// Rounded corners leave the view's corners uncovered, so what is
        /// behind must still be drawn.
        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            false
        }
    }
);

impl ShapeView {
    /// A shape filled with `fill`, its corners `corners`.
    pub fn new(fill: Fill, corners: Corners, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ShapeIvars {
            fill: Cell::new(fill),
            rim: Cell::new(None),
            corners: Cell::new(corners),
        });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        view
    }

    /// Fills the shape with `fill` from now on (a list row that becomes
    /// the highlighted one).
    pub fn set_fill(&self, fill: Fill) {
        self.ivars().fill.set(fill);
        self.setNeedsDisplay(true);
    }

    /// Draws a rim of `width` points in `token` inside the shape's edge,
    /// or none.
    pub fn set_rim(&self, rim: Option<(Token, f64)>) {
        self.ivars().rim.set(rim);
        self.setNeedsDisplay(true);
    }

    /// Fills (and outlines) the shape for the appearance being drawn in.
    fn draw(&self) {
        let bounds = self.bounds();
        let rim = self.ivars().rim.get();
        // A rim is drawn half a width in, so all of it stays inside the
        // view and a one-point line falls on whole pixels.
        let inset = rim.map_or(0.0, |(_, width)| width / 2.0);
        let rect = bounds.inset(inset, inset);
        let corners = self.ivars().corners.get();
        let radius = match corners {
            Corners::Radius(radius) | Corners::Partial { radius, .. } => (radius - inset).max(0.0),
            Corners::Capsule => rect.size.height.min(rect.size.width) / 2.0,
        };
        let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, radius, radius);
        if let Corners::Partial { top, bottom, .. } = corners {
            // Square corners: the rounded shape plus a plain rectangle
            // over the half whose corners stay square. The view is not
            // flipped, so the top half is the upper one in y.
            let half = rect.size.height / 2.0;
            if !top {
                path.appendBezierPathWithRect(NSRect::new(
                    objc2_foundation::NSPoint::new(rect.origin.x, rect.origin.y + half),
                    objc2_foundation::NSSize::new(rect.size.width, half),
                ));
            }
            if !bottom {
                path.appendBezierPathWithRect(NSRect::new(
                    rect.origin,
                    objc2_foundation::NSSize::new(rect.size.width, half),
                ));
            }
            path.setWindingRule(objc2_app_kit::NSWindingRule::NonZero);
        }
        match self.ivars().fill.get() {
            Fill::None => {}
            Fill::Solid(token) => {
                token.color().setFill();
                path.fill();
            }
            Fill::Gradient { top, bottom } => {
                // A gradient keeps fixed colours: resolve both ends for
                // the appearance this view is drawn in.
                let appearance = self.effectiveAppearance();
                let gradient = NSGradient::initWithStartingColor_endingColor(
                    NSGradient::alloc(),
                    &bottom.resolved(&appearance),
                    &top.resolved(&appearance),
                );
                // 90 degrees runs from the bottom up in an unflipped view.
                if let Some(gradient) = gradient {
                    gradient.drawInBezierPath_angle(&path, 90.0);
                }
            }
        }
        if let Some((token, width)) = rim {
            token.color().setStroke();
            path.setLineWidth(width);
            path.stroke();
        }
    }
}

/// Shrinking a rectangle, which `NSRect` has no method for.
trait Inset {
    /// The rectangle shrunk by `dx` and `dy` on each side, never below
    /// an empty size.
    fn inset(self, dx: f64, dy: f64) -> NSRect;
}

impl Inset for NSRect {
    fn inset(self, dx: f64, dy: f64) -> NSRect {
        NSRect::new(
            objc2_foundation::NSPoint::new(self.origin.x + dx, self.origin.y + dy),
            objc2_foundation::NSSize::new(
                (self.size.width - 2.0 * dx).max(0.0),
                (self.size.height - 2.0 * dy).max(0.0),
            ),
        )
    }
}
