//! Icons that lead a row (ADR 0040).
//!
//! - [`gradient_tile`]: a 24-point rounded square with a ramp step's
//!   vertical gradient and a white SF Symbol, for navigation (the
//!   Settings sidebar, rows that open a sub-page). Colour is reserved for
//!   navigation.
//! - [`grey_circle`]: a neutral circle with a white glyph, for a settings
//!   row that wants a picture: colour is kept off settings.

use objc2::rc::Retained;
use objc2_app_kit::{NSAccessibility, NSImageView, NSView};
use objc2_foundation::MainThreadMarker;

use super::constraints::activate;
use super::controls::{self, Weight};
use super::palette::{self, RampStep};
use super::shape::{Corners, Fill, ShapeView};
use super::tokens::radius;

/// A navigation tile's side, in points.
pub const TILE_SIZE: f64 = 24.0;
/// The symbol's point size inside a tile.
const TILE_SYMBOL_SIZE: f64 = 13.0;
/// A row icon circle's diameter: between LookAway's 28 and 32.
pub const CIRCLE_SIZE: f64 = 30.0;
/// The glyph's point size inside a circle.
const CIRCLE_SYMBOL_SIZE: f64 = 14.0;

/// A 24-point tile in `step`'s gradient holding the white symbol
/// `symbol`. Decoration only: the row beside it says what it is.
pub fn gradient_tile(symbol: &str, step: RampStep, mtm: MainThreadMarker) -> Retained<NSView> {
    let tile = ShapeView::new(
        Fill::Gradient {
            top: step.top,
            bottom: step.bottom,
        },
        Corners::Radius(radius::ICON_TILE),
        mtm,
    );
    centre_glyph(&tile, symbol, TILE_SYMBOL_SIZE, TILE_SIZE, mtm);
    Retained::into_super(tile)
}

/// A neutral circle holding the white symbol `symbol`.
pub fn grey_circle(symbol: &str, mtm: MainThreadMarker) -> Retained<NSView> {
    let circle = ShapeView::new(Fill::Solid(palette::ICON_CIRCLE), Corners::Capsule, mtm);
    centre_glyph(&circle, symbol, CIRCLE_SYMBOL_SIZE, CIRCLE_SIZE, mtm);
    Retained::into_super(circle)
}

/// Puts `symbol`, white and semibold at `point_size`, in the middle of
/// `shape` and makes the shape `side` points square. Decoration only:
/// VoiceOver skips both, since the text beside a tile says what it is.
/// The dialog's icon tile and the welcome tour's large tiles are built
/// the same way.
pub fn centre_glyph(
    shape: &ShapeView,
    symbol: &str,
    point_size: f64,
    side: f64,
    mtm: MainThreadMarker,
) {
    let image = controls::tinted_symbol_image(
        symbol,
        point_size,
        Weight::Semibold,
        &palette::ON_TILE.color(),
    );
    let glyph = NSImageView::imageViewWithImage(&image, mtm);
    glyph.setTranslatesAutoresizingMaskIntoConstraints(false);
    glyph.setAccessibilityElement(false);
    shape.addSubview(&glyph);
    shape.setAccessibilityElement(false);
    activate(&[
        shape.widthAnchor().constraintEqualToConstant(side),
        shape.heightAnchor().constraintEqualToConstant(side),
        glyph
            .centerXAnchor()
            .constraintEqualToAnchor(&shape.centerXAnchor()),
        glyph
            .centerYAnchor()
            .constraintEqualToAnchor(&shape.centerYAnchor()),
    ]);
}
