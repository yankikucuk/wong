//! The address palette (project decision 36; one panel since decision 55,
//! ADR 0034 step S4).
//!
//! ⌘L and ⌘T do not edit the address in its small place in the toolbar or
//! sidebar: the address field moves into a panel centred over the page,
//! and moves back when editing ends (Enter, Esc, or a click elsewhere).
//! Clicking the field itself still edits it in place.
//!
//! The panel is one indigo glass surface (`design::glass`, decision
//! 65/3A, ADR 0042): an input row (a periwinkle magnifier, the field, an
//! "esc" keycap) and, under it, the suggestion list while there is one
//! (`address_suggestions` puts its list into
//! [`AddressPalette::attach_results`]). The panel grows downwards from
//! the input row, whose centre stays where the new tab page draws its
//! search field. The glass shows its content in the dark appearance, so
//! the address reads white on indigo in light mode too.
//!
//! The same field is moved rather than a second one shown, so typing,
//! suggestions, Enter and Esc all keep working through the code that
//! already handles the address field.

use crate::ui::design::controls::{self, Weight};
use crate::ui::design::glass::{self, GlassSurface};
use crate::ui::design::palette;
use crate::ui::design::{colors, radius, space, symbol_size, type_size};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSImageView, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLayoutGuide, NSStackView, NSStackViewDistribution, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSString};

/// Width of the panel when the page is wide enough (decision 50).
const PREFERRED_WIDTH: f64 = 600.0;
/// Space kept free between the panel and the page card's edges.
const SIDE_ROOM: f64 = space::EXTRA_LARGE;
/// Where the input row's centre sits, as a share of the page card's height
/// from its top (decision 50): above the middle, leaving room for the
/// suggestions, and where the new tab page draws its search field (its
/// style sheet uses the same 38%).
pub const CENTRE_FROM_TOP: f64 = 0.38;
/// The input row: the field's surface with room above and below.
const INPUT_ROW_HEIGHT: f64 = 50.0;
/// From the panel's edge to the magnifier and to the "esc" key label.
const INPUT_ROW_INSET: f64 = space::LARGE;
/// Font size of the address while it floats.
pub const FLOATING_FONT_SIZE: f64 = type_size::TITLE_2;
/// The panel, the veil behind it and the places the window controller
/// fills.
pub struct AddressPalette {
    surface: Retained<GlassSurface>,
    /// Dims the page while the palette is open; a click on it closes the
    /// palette (decision 50).
    dimmer: Retained<NSBox>,
    /// The panel's parts from top to bottom: the input row, then the
    /// suggestion list while there is one.
    column: Retained<NSStackView>,
    /// Holds the address field container while the palette is open.
    holder: Retained<NSView>,
}

impl AddressPalette {
    /// Builds the (hidden) palette inside `window_root`, placed over
    /// `card`. Standard and private windows share the glass. `target`
    /// receives `dismissAddressPalette:` when the dimmed page is clicked.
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
        let surface = GlassSurface::new(glass::SURFACE_RADIUS, true, mtm);
        surface.setHidden(true);
        window_root.addSubview(&surface);

        let holder = NSView::new(mtm);
        holder.setTranslatesAutoresizingMaskIntoConstraints(false);
        let input_row = make_input_row(&holder, mtm);
        let column = NSStackView::new(mtm);
        column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        column.setDistribution(NSStackViewDistribution::Fill);
        column.setSpacing(0.0);
        column.setTranslatesAutoresizingMaskIntoConstraints(false);
        surface.addSubview(&column);
        for constraint in super::page_card::fill(&column, &surface) {
            constraint.setActive(true);
        }
        add_full_width(&column, &input_row);

        // From the card's top down to where the input row's centre goes.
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
        let preferred_width = surface
            .widthAnchor()
            .constraintEqualToConstant(PREFERRED_WIDTH);
        // Below "required", so narrow pages shrink the panel instead.
        preferred_width.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
        // The panel hangs from the input row and grows downwards. A long
        // list in a short window may not run past the card's bottom edge,
        // so there the panel moves up instead: its place is a preference,
        // staying on the card is the stronger one.
        let preferred_top = surface
            .topAnchor()
            .constraintEqualToAnchor_constant(&centre_line.bottomAnchor(), -INPUT_ROW_HEIGHT / 2.0);
        preferred_top.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
        let stays_on_card = surface
            .bottomAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&card.bottomAnchor(), -SIDE_ROOM);
        stays_on_card.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh + 1.0);
        let constraints: [Retained<NSLayoutConstraint>; 5] = [
            surface
                .centerXAnchor()
                .constraintEqualToAnchor(&card.centerXAnchor()),
            surface
                .widthAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&card.widthAnchor(), -2.0 * SIDE_ROOM),
            preferred_width,
            preferred_top,
            stays_on_card,
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        AddressPalette {
            surface,
            dimmer,
            column,
            holder,
        }
    }

    /// Whether the palette is showing.
    pub fn is_open(&self) -> bool {
        !self.surface.isHidden()
    }

    /// Moves `address` (the field's container) into the input row and
    /// shows the palette.
    pub fn open(&self, address: &NSView) {
        address.removeFromSuperview();
        address.setTranslatesAutoresizingMaskIntoConstraints(false);
        self.holder.addSubview(address);
        for constraint in super::page_card::fill(address, &self.holder) {
            constraint.setActive(true);
        }
        // The panel is the field's surface while it floats.
        super::address_field::set_surface_floating(address, true);
        self.dimmer.setHidden(false);
        self.surface.setHidden(false);
    }

    /// Hides the palette; the caller puts the field container back home.
    pub fn close(&self) {
        self.surface.setHidden(true);
        self.dimmer.setHidden(true);
        for address in self.holder.subviews().iter() {
            super::address_field::set_surface_floating(&address, false);
        }
    }

    /// Shows `results` (the suggestion list) under the input row, as wide
    /// as the panel. The panel grows by the list's height.
    pub fn attach_results(&self, results: &NSView) {
        add_full_width(&self.column, results);
    }

    /// Takes `results` out again; the panel shrinks back to its input row.
    pub fn detach_results(&self, results: &NSView) {
        self.column.removeArrangedSubview(results);
        results.removeFromSuperview();
    }
}

/// Adds `view` to the bottom of `column`, as wide as the column.
fn add_full_width(column: &NSStackView, view: &NSView) {
    column.addArrangedSubview(view);
    view.widthAnchor()
        .constraintEqualToAnchor(&column.widthAnchor())
        .setActive(true);
}

/// The input row: a periwinkle magnifier, `holder` (which receives the
/// address field) and the keycap of the key that closes the palette.
fn make_input_row(holder: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    let row = NSView::new(mtm);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    let magnifier = NSImageView::imageViewWithImage(
        &controls::symbol_image("magnifyingglass", symbol_size::LARGE, Weight::Regular, None),
        mtm,
    );
    magnifier.setContentTintColor(Some(&palette::glass::ACCENT.color()));
    magnifier.setTranslatesAutoresizingMaskIntoConstraints(false);
    magnifier.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    let escape = glass::keycap("esc", mtm);
    for view in [&*magnifier as &NSView, holder, &*escape] {
        row.addSubview(view);
    }
    for constraint in [
        row.heightAnchor()
            .constraintEqualToConstant(INPUT_ROW_HEIGHT),
        magnifier
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), INPUT_ROW_INSET),
        magnifier
            .centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
        // The field's text starts a little inside its own surface, which
        // is the rest of the gap after the magnifier.
        holder
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&magnifier.trailingAnchor(), space::HAIRLINE),
        holder
            .centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
        escape
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&holder.trailingAnchor(), space::SMALL),
        escape
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&row.trailingAnchor(), -INPUT_ROW_INSET),
        escape
            .centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    row
}

/// A quiet dark veil over the page with a transparent button on it.
fn make_dimmer(target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSBox> {
    let dimmer = NSBox::new(mtm);
    dimmer.setBoxType(NSBoxType::Custom);
    dimmer.setBorderWidth(0.0);
    dimmer.setTitlePosition(NSTitlePosition::NoTitle);
    dimmer.setCornerRadius(radius::CARD);
    dimmer.setFillColor(&colors::SCRIM.color());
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
