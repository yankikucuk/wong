//! Site icons as they are shown: an icon that would vanish on a dark
//! surface gets a light plate under it (decision 55, ADR 0034, the
//! sweep).
//!
//! Which icons need one is a rule on the icon's pixels
//! (`model::icon_contrast`, asked through
//! `services::site_icon_store::needs_light_plate`). The plate is the
//! `ICON_PLATE` colour token, which is clear in light appearance: there
//! a dark mark reads as its site made it and is drawn untouched.
//!
//! [`presentable`] is what every row, tile and panel shows. The answer is
//! kept on the icon itself, so the pixels are looked at once per icon.

use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2_app_kit::{
    NSAppearance, NSBezierPath, NSCompositingOperation, NSImage, NSImageCacheMode,
};
use objc2_foundation::{NSCopying, NSNumber, NSPoint, NSRect, NSSize};

use super::colors;
use crate::services::site_icon_store;

/// How far the icon sits in from the plate's edge, as a share of the
/// plate's side: 2 points of a 16 point icon.
const INSET_SHARE: f64 = 0.125;
/// The plate's corner radius, as a share of its side: 4 points of 16.
const RADIUS_SHARE: f64 = 0.25;

/// The key of the associated object that holds, on an icon, what
/// [`presentable`] found for it. Only its address is used.
static PRESENTABLE_KEY: u8 = 0;

/// `icon` as it is shown: itself, or, when it is too dark for a dark
/// surface, a picture of it on a light plate in dark appearance.
pub fn presentable(icon: &NSImage) -> Retained<NSImage> {
    if let Some(known) = remembered(icon) {
        return known.unwrap_or_else(|| icon.retain());
    }
    let plated = site_icon_store::needs_light_plate(icon).then(|| on_plate(icon));
    remember(icon, plated.as_deref());
    plated.unwrap_or_else(|| icon.retain())
}

/// A picture as large as `icon` that draws, in dark appearance, a light
/// plate with the icon a little smaller on it, and in light appearance
/// the icon alone.
fn on_plate(icon: &NSImage) -> Retained<NSImage> {
    // A copy, so that the picture kept on `icon` does not keep `icon`
    // itself alive (the two would never be released).
    let source: Retained<NSImage> = icon.copy();
    let draw = block2::RcBlock::new(move |bounds: NSRect| {
        let is_dark = colors::is_dark(&NSAppearance::currentDrawingAppearance());
        let target = if is_dark {
            let side = bounds.size.width.min(bounds.size.height);
            let radius = side * RADIUS_SHARE;
            colors::ICON_PLATE.color().setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(bounds, radius, radius).fill();
            let inset = side * INSET_SHARE;
            NSRect::new(
                NSPoint::new(bounds.origin.x + inset, bounds.origin.y + inset),
                NSSize::new(
                    bounds.size.width - 2.0 * inset,
                    bounds.size.height - 2.0 * inset,
                ),
            )
        } else {
            bounds
        };
        source.drawInRect_fromRect_operation_fraction(
            target,
            NSRect::ZERO,
            NSCompositingOperation::SourceOver,
            1.0,
        );
        Bool::YES
    });
    let picture = NSImage::imageWithSize_flipped_drawingHandler(icon.size(), false, &draw);
    // Drawn anew each time, so a change of appearance shows at once.
    picture.setCacheMode(NSImageCacheMode::Never);
    picture
}

/// What [`presentable`] found for `icon` earlier: `Some(Some(picture))`
/// for an icon on a plate, `Some(None)` for an icon shown as it is,
/// `None` for an icon not looked at yet.
fn remembered(icon: &NSImage) -> Option<Option<Retained<NSImage>>> {
    let object: *const NSImage = icon;
    // SAFETY: `icon` is a live object; the key is a static's address;
    // only `remember` stores under it, an `NSImage` or an `NSNumber`.
    let stored = unsafe {
        objc2::ffi::objc_getAssociatedObject(object.cast(), key())
            .cast::<AnyObject>()
            .as_ref()
    }?;
    Some(
        stored
            .downcast_ref::<NSImage>()
            .map(|picture| picture.retain()),
    )
}

/// Keeps what [`presentable`] found on `icon`: the plated picture, or a
/// mark that the icon needs none.
fn remember(icon: &NSImage, plated: Option<&NSImage>) {
    let object: *const NSImage = icon;
    let no_plate = NSNumber::new_bool(false);
    let stored: *const AnyObject = match plated {
        Some(picture) => (picture as *const NSImage).cast(),
        None => Retained::as_ptr(&no_plate).cast(),
    };
    // SAFETY: as in `remembered`; the icon retains what is stored and
    // releases it with itself.
    unsafe {
        objc2::ffi::objc_setAssociatedObject(
            object.cast_mut().cast(),
            key(),
            stored.cast_mut().cast(),
            objc2::ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
    }
}

/// The associated object key: the address of [`PRESENTABLE_KEY`].
fn key() -> *const std::ffi::c_void {
    let key: *const u8 = &PRESENTABLE_KEY;
    key.cast()
}
