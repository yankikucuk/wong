//! The borderless pop-up (ADR 0040): LookAway shows a choice as its value
//! in the primary colour, with no bezel round it, followed by a 20-point
//! disc in the control fill that holds a small up-and-down chevron.
//!
//! The value is a real `NSPopUpButton`, drawn without its border and its
//! own arrows, so its menu, keyboard handling, `indexOfSelectedItem` and
//! VoiceOver stay the system's. The disc is a button that clicks the
//! pop-up, so either opens the menu.
//!
//! Two layouts share the look. Settings rows end in the value and the
//! disc ([`borderless_popup`]): the value is right-aligned against the
//! disc. Dialog forms ([`fitting_popup`] laid out by [`leading_popup`],
//! decision 67a, ADR 0043) start at the control column's edge, like the
//! fields above and below them, so the value is left-aligned and the
//! pop-up is only as wide as the item it shows, which keeps the disc
//! right after the value whichever item is chosen.

use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSControl, NSFontAttributeName, NSLayoutConstraintOrientation,
    NSLayoutPriorityDefaultLow, NSLineBreakMode, NSMenu, NSMenuDelegate, NSMenuItem,
    NSPopUpArrowPosition, NSPopUpButton, NSPopUpButtonCell, NSResponder, NSStackView,
    NSStringDrawing, NSTextAlignment, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSDictionary, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};

use super::controls::{self, Weight};
use super::palette;
use super::shape::{Corners, Fill, ShapeView};
use super::tokens::{space, type_size};

/// The chevron disc's diameter, in points.
pub const DISC_SIZE: f64 = 20.0;
/// The chevrons' point size inside the disc.
const CHEVRON_SIZE: f64 = 9.0;
/// The widest a pop-up's value may get before it ends in an ellipsis,
/// so a long item never pushes a row's title out of the card.
pub const MAXIMUM_VALUE_WIDTH: f64 = 300.0;
/// The room a pop-up cell leaves between an item's picture and its
/// title, used to size a [`fitting_popup`] for the item it shows.
const IMAGE_TITLE_GAP: f64 = 4.0;

/// A borderless pop-up offering `titles`, the one at `selected` shown. A
/// choice sends `action` to `target` with the pop-up as sender. Returns
/// the view to lay out (value and disc) and the pop-up itself, for
/// adding items with pictures or a spoken label.
pub fn borderless_popup(
    titles: &[&str],
    selected: usize,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSPopUpButton>) {
    let popup: Retained<NSPopUpButton> = unsafe {
        msg_send![
            NSPopUpButton::alloc(mtm),
            initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(120.0, 22.0)),
            pullsDown: false
        ]
    };
    for title in titles {
        add_item(&popup, title);
    }
    popup.selectItemAtIndex(selected as isize);
    style_borderless(&popup, NSTextAlignment::Right);
    unsafe {
        popup.setTarget(Some(target));
        popup.setAction(Some(action));
    }
    popup.setTranslatesAutoresizingMaskIntoConstraints(false);
    popup
        .widthAnchor()
        .constraintLessThanOrEqualToConstant(MAXIMUM_VALUE_WIDTH)
        .setActive(true);

    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::EXTRA_SMALL);
    // In the trailing gravity area, so the disc ends where the row ends
    // even when the row is given more room than the value needs.
    row.addView_inGravity(&popup, objc2_app_kit::NSStackViewGravity::Trailing);
    row.addView_inGravity(
        &chevron_disc(&popup, mtm),
        objc2_app_kit::NSStackViewGravity::Trailing,
    );
    for orientation in [
        NSLayoutConstraintOrientation::Horizontal,
        NSLayoutConstraintOrientation::Vertical,
    ] {
        // High, not required: a stack view ignores a required hugging
        // priority.
        row.setHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultHigh,
            orientation,
        );
    }
    (Retained::into_super(row), popup)
}

/// Adds an item titled `title` at the end of `popup`'s menu and returns
/// it, for a picture or a tag.
///
/// `addItemWithTitle:` first removes any item that already has the
/// title, which shifts the positions after it. Callers read a choice back
/// by its position, and lists of things the user named (containers,
/// logins, bookmark folders) can repeat a title, so every such list adds
/// its items here instead.
pub fn add_item(popup: &NSPopUpButton, title: &str) -> Retained<NSMenuItem> {
    let item = NSMenuItem::new(popup.mtm());
    item.setTitle(&NSString::from_str(title));
    if let Some(menu) = popup.menu() {
        menu.addItem(&item);
    }
    item
}

/// Draws `popup` the borderless way: no bezel, no arrows of its own (the
/// disc is the arrow), the value in body text aligned to `alignment`,
/// ending in an ellipsis when it does not fit.
fn style_borderless(popup: &NSPopUpButton, alignment: NSTextAlignment) {
    popup.setBordered(false);
    popup.setFont(Some(&controls::font(type_size::BODY, Weight::Regular)));
    popup.setAlignment(alignment);
    if let Some(cell) = popup
        .cell()
        .and_then(|cell| cell.downcast::<NSPopUpButtonCell>().ok())
    {
        cell.setArrowPosition(NSPopUpArrowPosition::NoArrow);
        cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    }
}

define_class!(
    /// A borderless pop-up as wide as the item it shows, not as its widest
    /// item (what `NSPopUpButton` asks for), so the chevron disc can sit
    /// right after a left-aligned value. It is its own menu's delegate to
    /// learn when a choice may have changed the value.
    // SAFETY: NSPopUpButton allows subclassing; the class adds no ivars
    // and overrides only documented methods, calling super where AppKit's
    // behaviour is kept.
    #[unsafe(super(NSPopUpButton, NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongFittingPopUpButton"]
    pub struct FittingPopUpButton;

    unsafe impl NSObjectProtocol for FittingPopUpButton {}

    unsafe impl NSMenuDelegate for FittingPopUpButton {
        /// AppKit applies a choice made in the menu before its next layout
        /// pass, so marking the size stale when the menu closes lets that
        /// pass read the chosen item's width.
        #[unsafe(method(menuDidClose:))]
        fn menu_did_close(&self, _menu: &NSMenu) {
            self.invalidateIntrinsicContentSize();
        }
    }

    impl FittingPopUpButton {
        /// The shown item's picture and title plus the cell's own margins.
        /// The margins are what AppKit's size has beyond the widest item,
        /// so they follow the system's drawing rather than a guess.
        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            let natural: NSSize = unsafe { msg_send![super(self), intrinsicContentSize] };
            let widest = self
                .itemArray()
                .iter()
                .map(|item| self.content_width(&item))
                .fold(0.0, f64::max);
            let margins = (natural.width - widest).max(0.0);
            let shown = self
                .selectedItem()
                .map_or(0.0, |item| self.content_width(&item));
            NSSize::new((shown + margins).ceil(), natural.height)
        }

        /// A choice made in code changes the value as well.
        #[unsafe(method(selectItemAtIndex:))]
        fn select_item_at_index(&self, index: isize) {
            let _: () = unsafe { msg_send![super(self), selectItemAtIndex: index] };
            self.invalidateIntrinsicContentSize();
        }
    }
);

impl FittingPopUpButton {
    /// How wide `item`'s picture and title are in the pop-up's font.
    fn content_width(&self, item: &NSMenuItem) -> f64 {
        let font = self
            .font()
            .unwrap_or_else(|| controls::font(type_size::BODY, Weight::Regular));
        let attributes: Retained<NSDictionary<NSString, AnyObject>> =
            NSDictionary::from_retained_objects(
                &[unsafe { NSFontAttributeName }],
                &[Retained::into_super(Retained::into_super(font))],
            );
        let title = unsafe { item.title().sizeWithAttributes(Some(&attributes)) }.width;
        let image = item
            .image()
            .map_or(0.0, |image| image.size().width + IMAGE_TITLE_GAP);
        title + image
    }
}

/// An empty borderless pop-up for a dialog form: its value left-aligned
/// and the pop-up only as wide as the item it shows. The caller adds the
/// items (with pictures and tags where it needs them), chooses one, sets
/// a target if it wants to hear of changes, and lays it out with
/// [`leading_popup`].
pub fn fitting_popup(mtm: MainThreadMarker) -> Retained<NSPopUpButton> {
    let popup: Retained<FittingPopUpButton> = unsafe {
        msg_send![
            FittingPopUpButton::alloc(mtm),
            initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(120.0, 22.0)),
            pullsDown: false
        ]
    };
    style_borderless(&popup, NSTextAlignment::Left);
    if let Some(menu) = popup.menu() {
        menu.setDelegate(Some(ProtocolObject::from_ref(&*popup)));
    }
    Retained::into_super(popup)
}

/// `popup` and its disc laid out from the leading edge of a box `width`
/// by `height` points: the value starts `value_inset` points in (where a
/// field's text starts, so the two line up in a form) and the disc
/// follows it. A value too long for the box ends in an ellipsis; the disc
/// always stays inside. The box has a frame as well as constraints, for
/// a dialog that lays its accessory out by frame.
pub fn leading_popup(
    popup: &NSPopUpButton,
    width: f64,
    height: f64,
    value_inset: f64,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let holder = NSView::new(mtm);
    holder.setTranslatesAutoresizingMaskIntoConstraints(false);
    holder.setFrameSize(NSSize::new(width, height));
    popup.setTranslatesAutoresizingMaskIntoConstraints(false);
    // Lower than the box's width: a long value gives way and truncates.
    popup.setContentCompressionResistancePriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    let disc = chevron_disc(popup, mtm);
    holder.addSubview(popup);
    holder.addSubview(&disc);
    for constraint in [
        holder.widthAnchor().constraintEqualToConstant(width),
        holder.heightAnchor().constraintEqualToConstant(height),
        popup
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&holder.leadingAnchor(), value_inset),
        popup
            .centerYAnchor()
            .constraintEqualToAnchor(&holder.centerYAnchor()),
        disc.leadingAnchor()
            .constraintEqualToAnchor_constant(&popup.trailingAnchor(), space::EXTRA_SMALL),
        disc.centerYAnchor()
            .constraintEqualToAnchor(&holder.centerYAnchor()),
        disc.trailingAnchor()
            .constraintLessThanOrEqualToAnchor(&holder.trailingAnchor()),
    ] {
        constraint.setActive(true);
    }
    holder
}

/// The 20-point disc with the up-and-down chevron. Clicking it clicks
/// `popup`; VoiceOver skips it, since the pop-up says the same.
fn chevron_disc(popup: &NSPopUpButton, mtm: MainThreadMarker) -> Retained<NSView> {
    let disc = ShapeView::new(Fill::Solid(palette::CONTROL), Corners::Capsule, mtm);
    disc.setTranslatesAutoresizingMaskIntoConstraints(false);
    let image = controls::tinted_symbol_image(
        "chevron.up.chevron.down",
        CHEVRON_SIZE,
        Weight::Bold,
        &palette::TEXT_PRIMARY.color(),
    );
    let button = unsafe {
        NSButton::buttonWithImage_target_action(&image, Some(popup), Some(sel!(performClick:)), mtm)
    };
    button.setBordered(false);
    button.setAccessibilityElement(false);
    button.setRefusesFirstResponder(true);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    disc.addSubview(&button);
    for constraint in [
        disc.widthAnchor().constraintEqualToConstant(DISC_SIZE),
        disc.heightAnchor().constraintEqualToConstant(DISC_SIZE),
        button
            .centerXAnchor()
            .constraintEqualToAnchor(&disc.centerXAnchor()),
        button
            .centerYAnchor()
            .constraintEqualToAnchor(&disc.centerYAnchor()),
        button.widthAnchor().constraintEqualToConstant(DISC_SIZE),
        button.heightAnchor().constraintEqualToConstant(DISC_SIZE),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(disc)
}

/// The pop-up inside a view [`borderless_popup`] made, or inside a row
/// that holds one a few levels down, so a row can give it its title as
/// the spoken label.
pub fn find_popup(view: &NSView) -> Option<Retained<NSPopUpButton>> {
    if let Some(popup) = view.downcast_ref::<NSPopUpButton>() {
        return Some(popup.retain());
    }
    view.subviews().iter().find_map(|child| find_popup(&child))
}

/// Gives `popup` the spoken label `label` ("Language"), so VoiceOver
/// reads the row's name with the value.
pub fn set_spoken_label(popup: &NSPopUpButton, label: &str) {
    popup.setAccessibilityLabel(Some(&NSString::from_str(label)));
}
