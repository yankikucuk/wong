//! The drawn miniature of wong that a choice tile shows (ADR 0034 step S7,
//! ADR 0040): the shapes of a window with its tabs in the sidebar or on
//! top, or its rows at one density.
//!
//! The option cards that first showed these miniatures (Settings and the
//! welcome tour) were replaced by the redesign's choice tiles
//! (`design::choice_tiles`); only the miniature is left here.
//!
//! What a preview shows is decided in `model::option_preview`; this file
//! draws those shapes with the colour tokens, so a preview follows light
//! and dark like the window it miniaturises.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAccessibility, NSBezierPath, NSView};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};

use super::colors::{self, Token};
use crate::model::option_preview::{self, Part, Preview};

/// The fill and, where the real thing has one, the hairline of a part.
fn tokens_of(part: Part) -> (Token, Option<Token>) {
    match part {
        Part::Window => (colors::WINDOW, Some(colors::HAIRLINE)),
        Part::Card => (colors::CARD, Some(colors::HAIRLINE)),
        Part::Row => (colors::FIELD, None),
        Part::SelectedRow => (colors::SELECTED_ROW, Some(colors::HAIRLINE)),
    }
}

/// What a [`PreviewView`] draws.
pub struct PreviewViewIvars {
    preview: Preview,
}

define_class!(
    /// Draws one preview: the shapes of `model::option_preview`, each in
    /// its part's colour tokens. It draws in `drawRect:`, where a dynamic
    /// colour resolves for the appearance being drawn, so nothing needs
    /// redoing when the appearance changes.
    // SAFETY: NSView allows subclassing; the ivars hold a plain enum.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongOptionPreviewView"]
    #[ivars = PreviewViewIvars]
    struct PreviewView;

    impl PreviewView {
        /// The shapes are measured from the top-left corner.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            // The shapes are measured for a preview of the model's size;
            // a larger view (a choice tile's thumbnail) scales them up.
            let bounds = self.bounds();
            if bounds.size.width > 0.0 && bounds.size.height > 0.0 {
                use objc2_app_kit::NSAffineTransformNSAppKitAdditions;
                let transform = objc2_foundation::NSAffineTransform::transform();
                transform.scaleXBy_yBy(
                    bounds.size.width / option_preview::WIDTH,
                    bounds.size.height / option_preview::HEIGHT,
                );
                transform.concat();
            }
            for shape in option_preview::shapes(self.ivars().preview) {
                let (fill, hairline) = tokens_of(shape.part);
                // Half a point in, so a one-point hairline falls on
                // whole pixels instead of being smeared over two.
                let half = colors::HAIRLINE_WIDTH / 2.0;
                let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    NSRect::new(
                        NSPoint::new(shape.x + half, shape.y + half),
                        NSSize::new(
                            shape.width - colors::HAIRLINE_WIDTH,
                            shape.height - colors::HAIRLINE_WIDTH,
                        ),
                    ),
                    shape.radius,
                    shape.radius,
                );
                fill.color().setFill();
                path.fill();
                if let Some(hairline) = hairline {
                    hairline.color().setStroke();
                    path.setLineWidth(colors::HAIRLINE_WIDTH);
                    path.stroke();
                }
            }
        }
    }
);

/// A drawn preview of `preview` that fills whatever size it is given,
/// for the redesign's choice tiles (`design::choice_tiles`).
pub fn preview_view(preview: Preview, mtm: MainThreadMarker) -> Retained<NSView> {
    Retained::into_super(PreviewView::new(preview, mtm))
}

impl PreviewView {
    fn new(preview: Preview, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PreviewViewIvars { preview });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        // Decoration: the card's button says what the card is.
        view.setAccessibilityElement(false);
        view
    }
}
