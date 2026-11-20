//! Corners that follow the window's own (macOS 27 concentric corners,
//! decision 50).
//!
//! macOS 27 can compute a view's corner radius from its container: a view
//! asks for "concentric with my container, at least N", and AppKit derives
//! the radius from the window's real corner and the view's distance from
//! it. wong used to hard-code the window radius it had measured (16 pt);
//! [`ConcentricView`] asks the system instead, so the page card stays
//! concentric if Apple changes the window's corner again.
//!
//! A [`ConcentricView`] can also be a surface: a fill, a hairline round it
//! and a shadow in light appearance only (decision 55: in dark, surfaces
//! are separated by hairlines, not shadows). Those live on the view's
//! layer, which does not follow the appearance by itself, so the view
//! resolves them again in `updateLayer`.
//!
//! The classes (`NSViewCornerConfiguration`, `NSViewCornerRadius`) are new
//! in macOS 27 and not in the Rust bindings yet, so they are looked up by
//! name. If the lookup fails the view keeps its minimum radius.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAppearanceCustomization, NSView};
use objc2_foundation::{MainThreadMarker, NSRect};

use super::colors::{self, Token};

/// State of a [`ConcentricView`]: the smallest radius it accepts and what
/// its layer draws.
pub struct ConcentricViewIvars {
    minimum_radius: f64,
    /// The layer's background.
    fill: Cell<Option<Token>>,
    /// A hairline round the view, drawn over its content's edge.
    outline: Cell<Option<Token>>,
    /// Off while the view runs to the window's edges (focus mode).
    outline_shown: Cell<bool>,
    /// The shadow's opacity in light appearance; dark appearance has none.
    light_shadow_opacity: Cell<f32>,
}

define_class!(
    /// A layer-backed view whose corners are concentric with the window's.
    // SAFETY: NSView allows subclassing; the ivars hold plain values in
    // cells, and there is no Drop impl.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongConcentricView"]
    #[ivars = ConcentricViewIvars]
    pub struct ConcentricView;

    impl ConcentricView {
        /// Asks AppKit for corners concentric with the container.
        #[unsafe(method_id(cornerConfiguration))]
        fn corner_configuration(&self) -> Option<Retained<AnyObject>> {
            concentric_configuration(self.ivars().minimum_radius)
        }

        /// AppKit computed new radii (layout or window changes): apply them.
        #[unsafe(method(viewDidChangeEffectiveCornerRadii))]
        fn view_did_change_effective_corner_radii(&self) {
            self.apply_radius();
        }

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

impl ConcentricView {
    /// A view with at least `minimum_radius` (one of `radius`) and
    /// continuous corners.
    pub fn new(minimum_radius: f64, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ConcentricViewIvars {
            minimum_radius,
            fill: Cell::new(None),
            outline: Cell::new(None),
            outline_shown: Cell::new(true),
            light_shadow_opacity: Cell::new(0.0),
        });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setCornerCurve(unsafe { objc2_quartz_core::kCACornerCurveContinuous });
        }
        view.apply_radius();
        view
    }

    /// The radius AppKit computed, or the minimum before it has.
    fn radius(&self) -> f64 {
        effective_radius(self).unwrap_or(self.ivars().minimum_radius)
    }

    /// Fills the view with `token`.
    pub fn set_fill(&self, token: Token) {
        self.ivars().fill.set(Some(token));
        self.apply_surface();
    }

    /// Draws a hairline in `token` round the view.
    pub fn set_outline(&self, token: Token) {
        self.ivars().outline.set(Some(token));
        self.apply_surface();
    }

    /// Shows or hides the hairline set with [`Self::set_outline`].
    pub fn set_outline_shown(&self, shown: bool) {
        self.ivars().outline_shown.set(shown);
        self.apply_surface();
    }

    /// Gives the view a shadow of `opacity` in light appearance. The
    /// caller sets the shadow's radius and offset on the layer.
    pub fn set_light_shadow(&self, opacity: f32) {
        self.ivars().light_shadow_opacity.set(opacity);
        self.apply_surface();
    }

    /// Gives the layer the radius AppKit computed (or the minimum).
    fn apply_radius(&self) {
        if let Some(layer) = self.layer() {
            layer.setCornerRadius(self.radius());
        }
    }

    /// Puts fill, hairline and shadow on the layer for the appearance the
    /// view is shown in.
    fn apply_surface(&self) {
        let Some(layer) = self.layer() else { return };
        let ivars = self.ivars();
        let appearance = self.effectiveAppearance();
        let resolve = |token: Token| token.resolved(&appearance).CGColor();
        if let Some(fill) = ivars.fill.get() {
            layer.setBackgroundColor(Some(&resolve(fill)));
        }
        match ivars.outline.get().filter(|_| ivars.outline_shown.get()) {
            Some(outline) => {
                layer.setBorderColor(Some(&resolve(outline)));
                layer.setBorderWidth(colors::HAIRLINE_WIDTH);
            }
            None => layer.setBorderWidth(0.0),
        }
        let shadow = if colors::is_dark(&appearance) {
            0.0
        } else {
            ivars.light_shadow_opacity.get()
        };
        layer.setShadowOpacity(shadow);
    }
}

/// `[NSViewCornerConfiguration configurationWithUniformRadius:
/// [NSViewCornerRadius containerConcentricRadiusWithMinimum:minimum]]`.
fn concentric_configuration(minimum: f64) -> Option<Retained<AnyObject>> {
    let radius_class = AnyClass::get(c"NSViewCornerRadius")?;
    let configuration_class = AnyClass::get(c"NSViewCornerConfiguration")?;
    let radius: Option<Retained<AnyObject>> =
        unsafe { msg_send![radius_class, containerConcentricRadiusWithMinimum: minimum] };
    let radius = radius?;
    unsafe { msg_send![configuration_class, configurationWithUniformRadius: &*radius] }
}

/// The largest of the view's effective corner radii, when AppKit has
/// computed them.
fn effective_radius(view: &NSView) -> Option<f64> {
    let responds: bool =
        unsafe { msg_send![view, respondsToSelector: objc2::sel!(effectiveCornerRadii)] };
    if !responds {
        return None;
    }
    let radii: Option<Retained<AnyObject>> = unsafe { msg_send![view, effectiveCornerRadii] };
    let radii = radii?;
    let corners: [f64; 4] = unsafe {
        [
            msg_send![&*radii, topLeft],
            msg_send![&*radii, topRight],
            msg_send![&*radii, bottomLeft],
            msg_send![&*radii, bottomRight],
        ]
    };
    corners.into_iter().reduce(f64::max)
}
