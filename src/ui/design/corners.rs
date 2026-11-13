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
//! The classes (`NSViewCornerConfiguration`, `NSViewCornerRadius`) are new
//! in macOS 27 and not in the Rust bindings yet, so they are looked up by
//! name. If the lookup fails the view keeps its minimum radius.

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::NSView;
use objc2_foundation::{MainThreadMarker, NSRect};

/// State of a [`ConcentricView`]: the smallest radius it accepts.
pub struct ConcentricViewIvars {
    minimum_radius: f64,
}

define_class!(
    /// A layer-backed view whose corners are concentric with the window's.
    // SAFETY: NSView allows subclassing; the ivars hold a plain number.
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
    }
);

impl ConcentricView {
    /// A view with at least `minimum_radius` (one of `radius`) and
    /// continuous corners.
    pub fn new(minimum_radius: f64, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ConcentricViewIvars { minimum_radius });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setCornerCurve(unsafe { objc2_quartz_core::kCACornerCurveContinuous });
        }
        view.apply_radius();
        view
    }

    /// The radius AppKit computed, or the minimum before it has.
    pub fn radius(&self) -> f64 {
        effective_radius(self).unwrap_or(self.ivars().minimum_radius)
    }

    fn apply_radius(&self) {
        if let Some(layer) = self.layer() {
            layer.setCornerRadius(self.radius());
        }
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
