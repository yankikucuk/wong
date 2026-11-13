//! The floating address bar (project decision 36, like Zen's).
//!
//! ⌘L and ⌘T do not edit the address in its small place in the toolbar or
//! sidebar: the address field moves into a large glass panel centred over
//! the page, and moves back when editing ends (Enter, Esc, or a click
//! elsewhere). Clicking the field itself still edits it in place.
//!
//! The same field is moved rather than a second one shown, so typing,
//! suggestions (which follow the field), Enter and Esc all keep working
//! through the code that already handles the address field.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{NSGlassEffectView, NSLayoutConstraint, NSView};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSRect};

/// Width of the panel when the page is wide enough.
const PREFERRED_WIDTH: f64 = 640.0;
/// Space kept free on each side of the panel in narrow windows.
const SIDE_ROOM: f64 = 24.0;
/// How far above the page card's centre the palette sits: high enough to
/// leave room for suggestions below it, low enough not to cover the top of
/// the new tab page.
const ABOVE_CENTRE: f64 = 120.0;
const CORNER_RADIUS: f64 = 16.0;
const PADDING: f64 = 10.0;
/// Font size of the address while it floats.
pub const FLOATING_FONT_SIZE: f64 = 17.0;

pub struct AddressPalette {
    glass: Retained<NSGlassEffectView>,
    /// Holds the address field container while the palette is open.
    holder: Retained<NSView>,
}

impl AddressPalette {
    /// Builds the (hidden) palette inside `window_root`, placed over `card`.
    pub fn new(window_root: &NSView, card: &NSView, mtm: MainThreadMarker) -> AddressPalette {
        let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), NSRect::ZERO);
        glass.setCornerRadius(CORNER_RADIUS);
        glass.setTranslatesAutoresizingMaskIntoConstraints(false);
        let holder = NSView::new(mtm);
        holder.setTranslatesAutoresizingMaskIntoConstraints(false);
        glass.setContentView(Some(&holder));
        glass.setHidden(true);
        window_root.addSubview(&glass);

        let preferred = glass
            .widthAnchor()
            .constraintEqualToConstant(PREFERRED_WIDTH);
        // Below "required", so narrow pages shrink the panel instead.
        preferred.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
        let constraints: [Retained<NSLayoutConstraint>; 4] = [
            glass
                .centerXAnchor()
                .constraintEqualToAnchor(&card.centerXAnchor()),
            glass
                .centerYAnchor()
                .constraintEqualToAnchor_constant(&card.centerYAnchor(), -ABOVE_CENTRE),
            glass
                .widthAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&card.widthAnchor(), -2.0 * SIDE_ROOM),
            preferred,
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        AddressPalette { glass, holder }
    }

    pub fn is_open(&self) -> bool {
        !self.glass.isHidden()
    }

    /// Moves `address` (the field's container) into the palette and shows
    /// it.
    pub fn open(&self, address: &NSView) {
        address.removeFromSuperview();
        address.setTranslatesAutoresizingMaskIntoConstraints(false);
        self.holder.addSubview(address);
        let insets = NSEdgeInsets {
            top: PADDING,
            left: PADDING,
            bottom: PADDING,
            right: PADDING,
        };
        for constraint in [
            address
                .topAnchor()
                .constraintEqualToAnchor_constant(&self.holder.topAnchor(), insets.top),
            address
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&self.holder.leadingAnchor(), insets.left),
            address
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&self.holder.trailingAnchor(), -insets.right),
            address
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&self.holder.bottomAnchor(), -insets.bottom),
        ] {
            constraint.setActive(true);
        }
        self.glass.setHidden(false);
    }

    /// Hides the palette; the caller puts the field container back home.
    pub fn close(&self) {
        self.glass.setHidden(true);
    }
}
