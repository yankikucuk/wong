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

use crate::ui::design::controls::{self};
use crate::ui::design::{radius, type_size};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSColor, NSGlassEffectView, NSLayoutConstraint, NSLayoutGuide,
    NSTitlePosition, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSString};

/// Width of the panel when the page is wide enough (decision 50).
const PREFERRED_WIDTH: f64 = 600.0;
/// Space kept free on each side of the panel in narrow windows.
const SIDE_ROOM: f64 = 24.0;
/// Where the palette's centre sits, as a share of the page card's height
/// from its top (decision 50): above the middle, leaving room for the
/// suggestions, and where the new tab page draws its search field (its
/// style sheet uses the same 38%).
pub const CENTRE_FROM_TOP: f64 = 0.38;
const CORNER_RADIUS: f64 = radius::OVERLAY;
/// Space around the field's 34 pt surface: the palette is 48 pt tall.
const PADDING: f64 = 7.0;
/// Font size of the address while it floats.
pub const FLOATING_FONT_SIZE: f64 = type_size::TITLE_2;

pub struct AddressPalette {
    glass: Retained<NSGlassEffectView>,
    /// Dims the page while the palette is open; a click on it closes the
    /// palette (decision 50).
    dimmer: Retained<NSBox>,
    /// Holds the address field container while the palette is open.
    holder: Retained<NSView>,
}

impl AddressPalette {
    /// Builds the (hidden) palette inside `window_root`, placed over `card`.
    /// `target` receives `dismissAddressPalette:` when the dimmed page is
    /// clicked.
    pub fn new(
        window_root: &NSView,
        card: &NSView,
        target: &AnyObject,
        mtm: MainThreadMarker,
    ) -> AddressPalette {
        let dimmer = make_dimmer(target, mtm);
        window_root.addSubview(&dimmer);
        for constraint in super::page_card::fill(&dimmer, card) {
            constraint.setActive(true);
        }
        let glass = controls::glass_surface(CORNER_RADIUS, mtm);
        // Tinted with the window colour, as the find bar is, so neither the
        // page nor the new tab page's own search field shows through it.
        glass.setTintColor(Some(&NSColor::windowBackgroundColor()));
        glass.setTranslatesAutoresizingMaskIntoConstraints(false);
        let holder = NSView::new(mtm);
        holder.setTranslatesAutoresizingMaskIntoConstraints(false);
        glass.setContentView(Some(&holder));
        glass.setHidden(true);
        window_root.addSubview(&glass);

        // From the card's top down to where the palette's centre goes.
        let centre_line = NSLayoutGuide::new();
        window_root.addLayoutGuide(&centre_line);
        centre_line
            .topAnchor()
            .constraintEqualToAnchor(&card.topAnchor())
            .setActive(true);
        centre_line
            .heightAnchor()
            .constraintEqualToAnchor_multiplier(&card.heightAnchor(), CENTRE_FROM_TOP)
            .setActive(true);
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
                .constraintEqualToAnchor(&centre_line.bottomAnchor()),
            glass
                .widthAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&card.widthAnchor(), -2.0 * SIDE_ROOM),
            preferred,
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        AddressPalette {
            glass,
            dimmer,
            holder,
        }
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
        // The palette's glass is the field's surface while it floats.
        super::address_field::set_surface_floating(address, true);
        self.dimmer.setHidden(false);
        self.glass.setHidden(false);
    }

    /// Hides the palette; the caller puts the field container back home.
    pub fn close(&self) {
        self.glass.setHidden(true);
        self.dimmer.setHidden(true);
        for address in self.holder.subviews().iter() {
            super::address_field::set_surface_floating(&address, false);
        }
    }
}

/// A quiet dark veil over the page with a transparent button on it.
fn make_dimmer(target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSBox> {
    let dimmer = NSBox::new(mtm);
    dimmer.setBoxType(NSBoxType::Custom);
    dimmer.setBorderWidth(0.0);
    dimmer.setTitlePosition(NSTitlePosition::NoTitle);
    dimmer.setCornerRadius(radius::CARD);
    dimmer.setFillColor(&NSColor::blackColor().colorWithAlphaComponent(0.18));
    dimmer.setTranslatesAutoresizingMaskIntoConstraints(false);
    dimmer.setHidden(true);
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(""),
            Some(target),
            Some(objc2::sel!(dismissAddressPalette:)),
            mtm,
        )
    };
    button.setTransparent(true);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    dimmer.addSubview(&button);
    for constraint in super::page_card::fill(&button, &dimmer) {
        constraint.setActive(true);
    }
    dimmer
}
