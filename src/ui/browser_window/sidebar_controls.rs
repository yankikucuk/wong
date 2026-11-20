//! The single toolbar of the sidebar layout (project decision 36, design
//! round inspired by Zen; rearranged in decision 55).
//!
//! With tabs in the sidebar, the window has no toolbar: the page card runs
//! up to the top of the window and the controls live in the sidebar.
//!
//! - The navigation row shares the header with the window buttons: back,
//!   forward and reload (or stop) right after them, and the reader button
//!   at the far end, shown only for pages that read like articles. The
//!   buttons sit directly on the window's ground (no glass), in the
//!   secondary colour. The shield lives in the address field.
//! - The address row holds only the address field (moved here from the
//!   toolbar when the layout changes), so it gets the full sidebar width.
//!   Its height is fixed, and while the field floats in the address
//!   palette an empty field shape (`address_slot`) keeps its place, so
//!   nothing below it moves.
//! - The footer has the library button and one button per web extension at
//!   its leading end (`accessory_row`, refilled with the layout) and the
//!   downloads button at its trailing end. Between them a standard window
//!   has its workspace switcher; a private window, which has no
//!   workspaces, has its "Private" label there (`private_label`). The
//!   label was in the header until step S8 of decision 55: beside the
//!   window buttons, three navigation buttons and the reader button the
//!   header has no room for it, and none at all in a narrow sidebar.
//!
//! Buttons call the same actions as the toolbar items, and the window
//! controller refreshes their symbols and enabled state with the toolbar's.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::sel;
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSButtonCell, NSLayoutAttribute, NSStackView, NSStackViewGravity,
    NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::localization::{Text, text};
use crate::ui::design::{self, colors, radius, space};

/// The sidebar layout's controls, which stand in for the toolbar.
pub struct SidebarControls {
    /// Back, forward and reload beside the window buttons, the reader at
    /// the far end.
    pub navigation_row: Retained<NSStackView>,
    pub back: Retained<NSButton>,
    pub forward: Retained<NSButton>,
    /// Turns into Stop while the page loads (`reload_look`).
    pub reload: Retained<NSButton>,
    /// Receives the address field container.
    pub address_row: Retained<NSStackView>,
    /// The empty shape of the address field, shown in the address row
    /// while the field itself floats in the address palette.
    pub address_slot: Retained<NSBox>,
    /// Shown only for pages that read like articles.
    pub reader: Retained<NSButton>,
    /// The footer's leading end: the library button, then extension
    /// buttons; refilled by the window controller.
    pub accessory_row: Retained<NSStackView>,
    /// Opens the library panel (View > Show Library).
    pub library: Retained<NSButton>,
    /// The footer's trailing end: opens the downloads panel.
    pub downloads: Retained<NSButton>,
}

impl SidebarControls {
    /// Builds the controls; their buttons send their actions to `target`.
    pub fn new(target: &AnyObject, mtm: MainThreadMarker) -> SidebarControls {
        let back = quiet_icon_button(
            "chevron.left",
            Text::ToolbarBack,
            sel!(goBack:),
            target,
            mtm,
        );
        let forward = quiet_icon_button(
            "chevron.right",
            Text::ToolbarForward,
            sel!(goForward:),
            target,
            mtm,
        );
        let reload = quiet_icon_button(
            "arrow.clockwise",
            Text::ToolbarReload,
            sel!(reloadPage:),
            target,
            mtm,
        );
        let reader = quiet_icon_button(
            "doc.plaintext",
            Text::ToolbarReader,
            sel!(toggleReader:),
            target,
            mtm,
        );
        // An unavailable button stays in place at reduced opacity
        // (`refresh_sidebar_controls`); AppKit's own dimming on top of
        // that would make it disappear.
        for button in [&back, &forward, &reload, &reader] {
            let cell = button
                .cell()
                .and_then(|cell| cell.downcast::<NSButtonCell>().ok());
            if let Some(cell) = cell {
                cell.setImageDimsWhenDisabled(false);
            }
        }
        let navigation_row = row(mtm);
        for button in [&back, &forward, &reload] {
            navigation_row.addView_inGravity(button, NSStackViewGravity::Leading);
        }
        navigation_row.addView_inGravity(&reader, NSStackViewGravity::Trailing);

        let address_row = row(mtm);
        let address_slot = make_address_slot(mtm);

        let library = quiet_icon_button(
            "books.vertical",
            Text::MenuShowLibrary,
            sel!(toggleLibrary:),
            target,
            mtm,
        );
        let downloads = quiet_icon_button(
            "arrow.down.circle",
            Text::ToolbarDownloads,
            sel!(showDownloads:),
            target,
            mtm,
        );
        let accessory_row = row(mtm);
        accessory_row.setSpacing(space::HAIRLINE);
        accessory_row.addArrangedSubview(&library);

        SidebarControls {
            navigation_row,
            back,
            forward,
            reload,
            address_row,
            address_slot,
            reader,
            accessory_row,
            library,
            downloads,
        }
    }
}

/// The small label that marks a private window, in the private accent,
/// in the middle of the sidebar's footer (decision 55); the toolbar of
/// the top layout has `private_toolbar_label`. Its tooltip says what a
/// private window keeps.
pub fn private_label(mtm: MainThreadMarker) -> Retained<NSView> {
    let label = design::controls::tag_label(
        text(Text::PrivateWindowLabel),
        &colors::private::ACCENT.color(),
        mtm,
    );
    label.setToolTip(Some(&NSString::from_str(text(Text::StartPrivateBody))));
    label
}

/// The same mark for the toolbar of the top layout: the word alone, in
/// the private accent. AppKit draws a toolbar item's view on a glass
/// capsule of its own, which is the label's shape there; the boxed tag
/// of the sidebar would be a chip inside a chip.
pub fn private_toolbar_label(mtm: MainThreadMarker) -> Retained<NSView> {
    let word = design::controls::label(
        text(Text::PrivateWindowLabel),
        design::type_size::CAPTION,
        design::controls::Weight::Semibold,
        mtm,
    );
    word.setTextColor(Some(&colors::private::ACCENT.color()));
    word.setTranslatesAutoresizingMaskIntoConstraints(false);
    let holder = NSView::new(mtm);
    holder.addSubview(&word);
    for constraint in [
        word.leadingAnchor()
            .constraintEqualToAnchor_constant(&holder.leadingAnchor(), space::SMALL),
        word.trailingAnchor()
            .constraintEqualToAnchor_constant(&holder.trailingAnchor(), -space::SMALL),
        word.centerYAnchor()
            .constraintEqualToAnchor(&holder.centerYAnchor()),
        holder
            .heightAnchor()
            .constraintGreaterThanOrEqualToAnchor(&word.heightAnchor()),
    ] {
        constraint.setActive(true);
    }
    holder.setToolTip(Some(&NSString::from_str(text(Text::StartPrivateBody))));
    holder
}

/// An icon button in the secondary colour: the sidebar's controls stay
/// quiet beside the site icons, the only colour there (decision 55).
fn quiet_icon_button(
    symbol: &str,
    label: Text,
    action: objc2::runtime::Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = design::controls::icon_button(symbol, text(label), action, target, mtm);
    button.setContentTintColor(Some(&colors::TEXT_SECONDARY.color()));
    button
}

/// The address field's surface without the field: the same fill and
/// corners, hidden until the field leaves for the address palette.
fn make_address_slot(mtm: MainThreadMarker) -> Retained<NSBox> {
    let slot = NSBox::new(mtm);
    slot.setBoxType(NSBoxType::Custom);
    slot.setTitlePosition(NSTitlePosition::NoTitle);
    slot.setBorderWidth(0.0);
    slot.setCornerRadius(radius::FIELD);
    slot.setFillColor(&colors::FIELD.color());
    slot.setTranslatesAutoresizingMaskIntoConstraints(false);
    slot.setHidden(true);
    slot
}

/// A horizontal row of the sidebar's controls, centred vertically and
/// without gaps: the buttons' own padding spaces them.
fn row(mtm: MainThreadMarker) -> Retained<NSStackView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setAlignment(NSLayoutAttribute::CenterY);
    stack.setSpacing(0.0);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    stack
}
