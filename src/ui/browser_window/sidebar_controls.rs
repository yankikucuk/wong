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
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSControlSize, NSImage, NSImageSymbolConfiguration,
    NSLayoutAttribute, NSStackView, NSStackViewGravity, NSUserInterfaceLayoutOrientation,
};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::localization::{Text, text};

/// Point size of the control symbols, a little larger than tab text.
const SYMBOL_POINT_SIZE: f64 = 14.0;
/// Width and height of every icon button, so rows line up.
pub const BUTTON_SIZE: f64 = 28.0;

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
        let back = icon_button(
            "chevron.left",
            Text::ToolbarBack,
            sel!(goBack:),
            target,
            mtm,
        );
        let forward = icon_button(
            "chevron.right",
            Text::ToolbarForward,
            sel!(goForward:),
            target,
            mtm,
        );
        let reload = icon_button(
            "arrow.clockwise",
            Text::ToolbarReload,
            sel!(reloadPage:),
            target,
            mtm,
        );

        let reader = icon_button(
            "doc.plaintext",
            Text::ToolbarReader,
            sel!(toggleReader:),
            target,
            mtm,
        );
        let navigation_row = row(mtm);
        navigation_row.setSpacing(2.0);
        navigation_row.addView_inGravity(
            &glass_group(&[&back, &forward, &reload], mtm),
            NSStackViewGravity::Leading,
        );
        navigation_row.addView_inGravity(&reader, NSStackViewGravity::Trailing);

        let address_row = row(mtm);

        let accessory_row = row(mtm);
        accessory_row.setSpacing(2.0);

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

/// A borderless symbol button with a tooltip and a spoken label.
pub fn icon_button(
    symbol: &str,
    label: Text,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = unsafe {
        NSButton::buttonWithImage_target_action(
            &symbol_image(symbol, text(label)),
            Some(target),
            Some(action),
            mtm,
        )
    };
    button.setBordered(false);
    button.setControlSize(NSControlSize::Large);
    button.setToolTip(Some(&NSString::from_str(text(label))));
    button.setAccessibilityLabel(Some(&NSString::from_str(text(label))));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        button.widthAnchor().constraintEqualToConstant(BUTTON_SIZE),
        button.heightAnchor().constraintEqualToConstant(BUTTON_SIZE),
    ] {
        constraint.setActive(true);
    }
    button
}

/// Changes a button's symbol and its tooltip and spoken label together.
pub fn set_symbol(button: &NSButton, symbol: &str, label: &str) {
    button.setImage(Some(&symbol_image(symbol, label)));
    button.setToolTip(Some(&NSString::from_str(label)));
    button.setAccessibilityLabel(Some(&NSString::from_str(label)));
}

fn symbol_image(symbol: &str, label: &str) -> Retained<NSImage> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(symbol),
        Some(&NSString::from_str(label)),
    )
    .expect("SF Symbols ship with macOS");
    let configuration =
        NSImageSymbolConfiguration::configurationWithPointSize_weight(SYMBOL_POINT_SIZE, unsafe {
            objc2_app_kit::NSFontWeightRegular
        });
    image
        .imageWithSymbolConfiguration(&configuration)
        .unwrap_or(image)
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
        left: 4.0,
        bottom: 0.0,
        right: 4.0,
    });
    for button in buttons {
        stack.addArrangedSubview(button);
    }
    let glass = objc2_app_kit::NSGlassEffectView::initWithFrame(
        objc2_app_kit::NSGlassEffectView::alloc(mtm),
        objc2_foundation::NSRect::ZERO,
    );
    glass.setCornerRadius(BUTTON_SIZE / 2.0 + 2.0);
    glass.setContentView(Some(&stack));
    Retained::into_super(glass)
}
