//! The opaque floating surface of Quiet Graphite (decision 55, ADR 0034).
//! Since the redesign's second round (decision 65/3A, ADR 0042) the
//! transient surfaces (address palette, suggestions, panels, popovers)
//! are built from `design::transient`; this surface remains for the
//! Glance card, which holds a page and so stays part of the browser
//! window's own look.
//!
//! Every floating surface is the same family: opaque, filled with the
//! floating colour token, rounded by `radius::OVERLAY`, outlined with a
//! hairline and lifted by a shadow. Floating things are the only ones
//! that keep a shadow in dark appearance.
//!
//! Fill, hairline and shadow live on the view's layer, which does not
//! follow the appearance by itself, so the view resolves them again in
//! `updateLayer` (as `corners::ConcentricView` does for the page card).

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAppearanceCustomization, NSView};
use objc2_foundation::{MainThreadMarker, NSRect, NSSize};

use super::colors::{self, Token};
use super::radius;

/// How dark the shadow under a floating surface is, per appearance
/// (`colors::FLOATING_SHADOW`, which the JSON viewer's note shares).
const SHADOW_OPACITY_DARK: f32 = colors::FLOATING_SHADOW.dark.opacity as f32;
const SHADOW_OPACITY_LIGHT: f32 = colors::FLOATING_SHADOW.light.opacity as f32;
/// How far the shadow spreads and how far below the surface it falls.
const SHADOW_RADIUS: f64 = 30.0;
const SHADOW_DROP: f64 = 12.0;

/// What a [`FloatingSurface`] draws.
pub struct FloatingSurfaceIvars {
    fill: Token,
    /// Off when something else casts the shadow (a borderless window has
    /// its own).
    casts_shadow: bool,
}

define_class!(
    /// An opaque, rounded, hairlined view for content that floats.
    // SAFETY: NSView allows subclassing; the ivars hold plain values.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongFloatingSurface"]
    #[ivars = FloatingSurfaceIvars]
    pub struct FloatingSurface;

    impl FloatingSurface {
        /// The layer is set up in `updateLayer` instead of drawn into.
        #[unsafe(method(wantsUpdateLayer))]
        fn wants_update_layer(&self) -> bool {
            true
        }

        /// Called when the view needs display, which includes a change of
        /// appearance: the layer's colours are resolved for it again.
        #[unsafe(method(updateLayer))]
        fn update_layer(&self) {
            self.apply_surface();
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn view_did_change_effective_appearance(&self) {
            self.setNeedsDisplay(true);
        }
    }
);

impl FloatingSurface {
    /// A surface filled with `fill` (a floating colour token). With
    /// `casts_shadow` it draws the family's shadow itself; a surface that
    /// fills a borderless window leaves that to the window.
    pub fn new(fill: Token, casts_shadow: bool, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(FloatingSurfaceIvars { fill, casts_shadow });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        view.setWantsLayer(true);
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        if let Some(layer) = view.layer() {
            layer.setCornerRadius(radius::OVERLAY);
            layer.setCornerCurve(unsafe { objc2_quartz_core::kCACornerCurveContinuous });
            layer.setBorderWidth(colors::HAIRLINE_WIDTH);
            if casts_shadow {
                layer.setShadowRadius(SHADOW_RADIUS);
                // A layer's y axis points up: a negative offset falls down.
                layer.setShadowOffset(NSSize::new(0.0, -SHADOW_DROP));
            }
        }
        view.apply_surface();
        view
    }

    /// Puts fill, hairline and shadow on the layer for the appearance the
    /// view is shown in.
    fn apply_surface(&self) {
        let Some(layer) = self.layer() else { return };
        let appearance = self.effectiveAppearance();
        let resolve = |token: Token| token.resolved(&appearance).CGColor();
        layer.setBackgroundColor(Some(&resolve(self.ivars().fill)));
        layer.setBorderColor(Some(&resolve(colors::HAIRLINE)));
        if self.ivars().casts_shadow {
            layer.setShadowOpacity(if colors::is_dark(&appearance) {
                SHADOW_OPACITY_DARK
            } else {
                SHADOW_OPACITY_LIGHT
            });
        }
    }
}
