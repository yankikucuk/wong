//! The window toolbar: which items it shows in each tab layout and how each
//! item is built.
//!
//! The toolbar is rebuilt whenever the tab layout or the language changes,
//! because the sidebar layout adds the system sidebar toggle and labels are
//! localized. The address field itself is created once per window and reused.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSImage, NSTextField, NSToolbar, NSToolbarDelegate, NSToolbarDisplayMode,
    NSToolbarFlexibleSpaceItemIdentifier, NSToolbarItem,
    NSToolbarSidebarTrackingSeparatorItemIdentifier, NSToolbarToggleSidebarItemIdentifier,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSCopying, NSSet, NSString};

use crate::localization::{Text, text};
use crate::settings::TabLayout;

/// Identifiers of wong's own toolbar items. AppKit compares them by value.
pub const BACK: &str = "wong.toolbar.back";
pub const FORWARD: &str = "wong.toolbar.forward";
pub const RELOAD: &str = "wong.toolbar.reload";
pub const ADDRESS: &str = "wong.toolbar.address";
pub const NEW_TAB: &str = "wong.toolbar.new-tab";

/// Creates a toolbar for `layout` whose items are supplied by `delegate`.
pub fn make_toolbar(
    layout: TabLayout,
    delegate: &ProtocolObject<dyn NSToolbarDelegate>,
    mtm: MainThreadMarker,
) -> Retained<NSToolbar> {
    // Distinct identifiers per layout: AppKit shares item configuration
    // between toolbars with the same identifier.
    let identifier = match layout {
        TabLayout::Top => "wong.browser.top-tabs",
        TabLayout::Sidebar => "wong.browser.sidebar-tabs",
    };
    let toolbar =
        NSToolbar::initWithIdentifier(NSToolbar::alloc(mtm), &NSString::from_str(identifier));
    toolbar.setDelegate(Some(delegate));
    toolbar.setDisplayMode(NSToolbarDisplayMode::IconOnly);
    toolbar.setAllowsUserCustomization(false);
    toolbar.setCenteredItemIdentifiers(&NSSet::from_retained_slice(&[NSString::from_str(ADDRESS)]));
    toolbar
}

/// Item identifiers from left to right for `layout`.
pub fn item_identifiers(layout: TabLayout) -> Retained<NSArray<NSString>> {
    let flexible_space = unsafe { NSToolbarFlexibleSpaceItemIdentifier }.copy();
    let mut identifiers = Vec::new();
    if layout == TabLayout::Sidebar {
        identifiers.push(unsafe { NSToolbarToggleSidebarItemIdentifier }.copy());
        // Keeps the following items to the right of the sidebar edge.
        identifiers.push(unsafe { NSToolbarSidebarTrackingSeparatorItemIdentifier }.copy());
    }
    identifiers.extend([
        NSString::from_str(BACK),
        NSString::from_str(FORWARD),
        NSString::from_str(RELOAD),
        flexible_space.clone(),
        NSString::from_str(ADDRESS),
        flexible_space,
        NSString::from_str(NEW_TAB),
    ]);
    NSArray::from_retained_slice(&identifiers)
}

/// Builds one of wong's own items. Returns `None` for identifiers AppKit
/// provides itself (spaces, sidebar toggle).
pub fn make_item(
    identifier: &NSString,
    target: &AnyObject,
    address_field: Option<&NSTextField>,
    mtm: MainThreadMarker,
) -> Option<Retained<NSToolbarItem>> {
    let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
    match identifier.to_string().as_str() {
        BACK => configure_button(
            &item,
            "chevron.left",
            Text::ToolbarBack,
            sel!(goBack:),
            target,
        ),
        FORWARD => configure_button(
            &item,
            "chevron.right",
            Text::ToolbarForward,
            sel!(goForward:),
            target,
        ),
        RELOAD => configure_button(
            &item,
            "arrow.clockwise",
            Text::ToolbarReload,
            sel!(reloadPage:),
            target,
        ),
        NEW_TAB => configure_button(&item, "plus", Text::ToolbarNewTab, sel!(newTab:), target),
        ADDRESS => {
            item.setLabel(&NSString::from_str(text(Text::ToolbarAddress)));
            item.setView(address_field.map(|field| &***field));
        }
        _ => return None,
    }
    Some(item)
}

fn configure_button(
    item: &NSToolbarItem,
    symbol: &str,
    label: Text,
    action: Sel,
    target: &AnyObject,
) {
    let label = NSString::from_str(text(label));
    item.setLabel(&label);
    item.setToolTip(Some(&label));
    item.setImage(
        NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(symbol),
            Some(&label),
        )
        .as_deref(),
    );
    item.setBordered(true);
    unsafe {
        item.setTarget(Some(target));
        item.setAction(Some(action));
    }
}
