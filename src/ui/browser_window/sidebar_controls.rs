//! The single toolbar of the sidebar layout (project decision 36, design
//! round inspired by Zen).
//!
//! With tabs in the sidebar, the window has no toolbar: the page card runs
//! up to the top of the window and the controls live in the sidebar.
//!
//! - The navigation row sits beside the window buttons: back, forward and
//!   reload (or stop) together on one piece of glass on the left (decision
//!   43, Apple's grouping of related toolbar controls), and the reader
//!   button on the right, shown only for pages that read like articles.
//!   The shield lives in the address field.
//! - The address row holds only the address field (moved here from the
//!   toolbar when the layout changes), so it gets the full sidebar width.
//! - The accessory row at the bottom holds the downloads button (only once
//!   something was downloaded) and one button per web extension; it is
//!   rebuilt with the layout.
//!
//! Buttons call the same actions as the toolbar items, and the window
//! controller refreshes their symbols and enabled state with the toolbar's.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::sel;
use objc2_app_kit::{
    NSButton, NSButtonCell, NSLayoutAttribute, NSStackView, NSStackViewGravity,
    NSUserInterfaceLayoutOrientation,
};
use objc2_foundation::MainThreadMarker;

use crate::localization::{Text, text};
use crate::ui::design::controls::{self};
use crate::ui::design::{self, control_size, radius, space};

pub struct SidebarControls {
    pub navigation_row: Retained<NSStackView>,
    pub back: Retained<NSButton>,
    pub forward: Retained<NSButton>,
    pub reload: Retained<NSButton>,
    /// Receives the address field container.
    pub address_row: Retained<NSStackView>,
    pub reader: Retained<NSButton>,
    /// Downloads and extension buttons; refilled by the window controller.
    pub accessory_row: Retained<NSStackView>,
}

impl SidebarControls {
    pub fn new(target: &AnyObject, mtm: MainThreadMarker) -> SidebarControls {
        let back = design::controls::icon_button(
            "chevron.left",
            text(Text::ToolbarBack),
            sel!(goBack:),
            target,
            mtm,
        );
        let forward = design::controls::icon_button(
            "chevron.right",
            text(Text::ToolbarForward),
            sel!(goForward:),
            target,
            mtm,
        );
        let reload = design::controls::icon_button(
            "arrow.clockwise",
            text(Text::ToolbarReload),
            sel!(reloadPage:),
            target,
            mtm,
        );

        let reader = design::controls::icon_button(
            "doc.plaintext",
            text(Text::ToolbarReader),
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
        navigation_row.setSpacing(space::HAIRLINE);
        navigation_row.addView_inGravity(
            &glass_group(&[&back, &forward, &reload], mtm),
            NSStackViewGravity::Leading,
        );
        navigation_row.addView_inGravity(&reader, NSStackViewGravity::Trailing);

        let address_row = row(mtm);

        let accessory_row = row(mtm);
        accessory_row.setSpacing(space::HAIRLINE);

        SidebarControls {
            navigation_row,
            back,
            forward,
            reload,
            address_row,
            reader,
            accessory_row,
        }
    }
}

fn row(mtm: MainThreadMarker) -> Retained<NSStackView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setAlignment(NSLayoutAttribute::CenterY);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    stack
}

/// Buttons side by side on one capsule of glass.
fn glass_group(buttons: &[&NSButton], mtm: MainThreadMarker) -> Retained<objc2_app_kit::NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setSpacing(0.0);
    stack.setEdgeInsets(objc2_foundation::NSEdgeInsets {
        top: 0.0,
        left: space::EXTRA_SMALL,
        bottom: 0.0,
        right: space::EXTRA_SMALL,
    });
    for button in buttons {
        stack.addArrangedSubview(button);
    }
    let glass = controls::glass_surface(radius::capsule(control_size::icon_button()) + 2.0, mtm);
    glass.setContentView(Some(&stack));
    Retained::into_super(glass)
}
