//! The window toolbar of the top layout: which items it shows and how each
//! item is built. The sidebar layout has no toolbar; its controls are in
//! the sidebar (`sidebar_controls`).
//!
//! The toolbar is rebuilt whenever the layout or the language changes,
//! because its labels are localized and its downloads and extension
//! buttons come and go. The address field itself is created once per
//! window and reused.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSButton, NSButtonCell, NSImage, NSMenu, NSMenuItem, NSToolbar, NSToolbarDelegate,
    NSToolbarDisplayMode, NSToolbarFlexibleSpaceItemIdentifier, NSToolbarItem,
    NSToolbarSpaceItemIdentifier, NSView,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSCopying, NSSet, NSString};

use crate::localization::{Text, text};
use crate::ui::design::{colors, controls};

// Identifiers of wong's own toolbar items. AppKit compares them by value,
// and `toolbar_state` uses them to find an item again.

/// The back button.
pub const BACK: &str = "wong.toolbar.back";
/// The forward button.
pub const FORWARD: &str = "wong.toolbar.forward";
/// The reload button, which turns into Stop while a page loads.
pub const RELOAD: &str = "wong.toolbar.reload";
/// The address field, centred in the toolbar.
pub const ADDRESS: &str = "wong.toolbar.address";
/// The new tab button.
pub const NEW_TAB: &str = "wong.toolbar.new-tab";
/// The reader view button.
pub const READER: &str = "wong.toolbar.reader";
/// The downloads button, present only while downloads exist.
pub const DOWNLOADS: &str = "wong.toolbar.downloads";
/// The "Private" label of a private window (decision 55).
pub const PRIVATE: &str = "wong.toolbar.private";

/// The toolbar's own identifier. AppKit shares item configuration
/// between toolbars with the same identifier.
const TOOLBAR_IDENTIFIER: &str = "wong.browser.top-tabs";

/// Creates the top layout's toolbar, whose items are supplied by
/// `delegate`.
pub fn make_toolbar(
    delegate: &ProtocolObject<dyn NSToolbarDelegate>,
    mtm: MainThreadMarker,
) -> Retained<NSToolbar> {
    let toolbar = NSToolbar::initWithIdentifier(
        NSToolbar::alloc(mtm),
        &NSString::from_str(TOOLBAR_IDENTIFIER),
    );
    toolbar.setDelegate(Some(delegate));
    toolbar.setDisplayMode(NSToolbarDisplayMode::IconOnly);
    toolbar.setAllowsUserCustomization(false);
    toolbar.setCenteredItemIdentifiers(&NSSet::from_retained_slice(&[NSString::from_str(ADDRESS)]));
    toolbar
}

/// Item identifiers from left to right. The downloads button only
/// appears once something was downloaded this session. `extension_ids`
/// adds one button per loaded web extension before New Tab. A private
/// window (`is_private`) has its "Private" label after the navigation
/// buttons, in a capsule of its own.
pub fn item_identifiers(
    show_downloads: bool,
    extension_ids: &[String],
    is_private: bool,
) -> Retained<NSArray<NSString>> {
    let flexible_space = unsafe { NSToolbarFlexibleSpaceItemIdentifier }.copy();
    let mut identifiers = Vec::new();
    identifiers.extend([
        NSString::from_str(BACK),
        NSString::from_str(FORWARD),
        NSString::from_str(RELOAD),
    ]);
    if is_private {
        // AppKit draws neighbouring items in one capsule; a space between
        // them keeps the label out of the navigation buttons' capsule.
        identifiers.push(unsafe { NSToolbarSpaceItemIdentifier }.copy());
        identifiers.push(NSString::from_str(PRIVATE));
    }
    identifiers.extend([
        flexible_space.clone(),
        NSString::from_str(ADDRESS),
        NSString::from_str(READER),
        flexible_space,
    ]);
    if show_downloads {
        identifiers.push(NSString::from_str(DOWNLOADS));
    }
    identifiers.extend(extension_ids.iter().map(|id| {
        NSString::from_str(&format!(
            "{}{id}",
            crate::ui::extensions::TOOLBAR_IDENTIFIER_PREFIX
        ))
    }));
    // The shield lives in the address field (decision 43).
    identifiers.push(NSString::from_str(NEW_TAB));
    NSArray::from_retained_slice(&identifiers)
}

/// What the protection item shows for the selected tab.
pub struct ProtectionStatus {
    /// Whether content blocking is off, starting, failed or ready.
    pub state: crate::services::content_blocking::ProtectionState,
    /// Some category that is on could not be used; the others work.
    pub partly_unavailable: bool,
    /// Settings key of the selected tab's site, if it shows a page.
    pub site: Option<String>,
    /// The owner switched protection off for this site.
    pub disabled_for_site: bool,
}

/// The shield's symbol, its status line and its menu (status line and the
/// per-site switch), for the shield badge in the address field.
pub struct ProtectionLook {
    /// SF Symbol name of the shield.
    pub symbol: &'static str,
    /// The status line, also the shield's tooltip and spoken label.
    pub headline: Text,
    /// What clicking the shield shows.
    pub menu: Retained<NSMenu>,
}

/// What the shield in the address field shows for `status`; the menu's
/// items send their actions to `target`.
pub fn protection_look(
    status: &ProtectionStatus,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> ProtectionLook {
    use crate::services::content_blocking::ProtectionState;

    let (symbol, headline) = match status.state {
        ProtectionState::Off => ("shield.slash", Text::ProtectionOffEverywhere),
        ProtectionState::Starting => ("shield", Text::ProtectionStarting),
        ProtectionState::Failed => ("exclamationmark.shield", Text::ProtectionUnavailable),
        ProtectionState::Ready if status.disabled_for_site => {
            ("shield.slash", Text::ProtectionOffForSite)
        }
        ProtectionState::Ready if status.partly_unavailable => {
            ("exclamationmark.shield", Text::ProtectionPartlyUnavailable)
        }
        ProtectionState::Ready => ("checkmark.shield", Text::ProtectionOn),
    };

    let menu = NSMenu::new(mtm);
    let headline_item = NSMenuItem::new(mtm);
    headline_item.setTitle(&NSString::from_str(text(headline)));
    headline_item.setEnabled(false);
    menu.addItem(&headline_item);
    menu.addItem(&NSMenuItem::separatorItem(mtm));

    let switch_item = NSMenuItem::new(mtm);
    match (&status.site, status.state) {
        (Some(site), ProtectionState::Ready) => {
            let template = if status.disabled_for_site {
                Text::ProtectionTurnOnForSite
            } else {
                Text::ProtectionTurnOffForSite
            };
            switch_item.setTitle(&NSString::from_str(&text(template).replace("{site}", site)));
            unsafe {
                switch_item.setTarget(Some(target));
                switch_item.setAction(Some(sel!(toggleProtectionForSite:)));
            }
        }
        (_, ProtectionState::Off) => {
            switch_item.setTitle(&NSString::from_str(text(Text::ProtectionTurnOnEverywhere)));
            unsafe {
                switch_item.setTarget(Some(target));
                switch_item.setAction(Some(sel!(turnProtectionOn:)));
            }
        }
        _ => {
            switch_item.setTitle(&NSString::from_str(text(Text::ProtectionNoSite)));
            switch_item.setEnabled(false);
        }
    }
    menu.addItem(&switch_item);
    // Everything else wong keeps for the site (decision 42).
    if status.site.is_some() {
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let site_item = NSMenuItem::new(mtm);
        site_item.setTitle(&NSString::from_str(text(Text::MenuSiteInformation)));
        unsafe {
            site_item.setTarget(Some(target));
            site_item.setAction(Some(sel!(showSiteInformation:)));
        }
        menu.addItem(&site_item);
    }
    // Items above manage their own enabled state.
    menu.setAutoenablesItems(false);
    ProtectionLook {
        symbol,
        headline,
        menu,
    }
}

/// The downloads button: opens the downloads panel
/// (`downloads_panel`).
pub fn make_downloads_item(
    identifier: &NSString,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSToolbarItem> {
    let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
    configure_button(
        &item,
        "arrow.down.circle",
        Text::ToolbarDownloads,
        sel!(showDownloads:),
        target,
    );
    item
}

/// Builds one of wong's own items. Returns `None` for identifiers AppKit
/// provides itself (spaces).
pub fn make_item(
    identifier: &NSString,
    target: &AnyObject,
    address_view: Option<&NSView>,
    mtm: MainThreadMarker,
) -> Option<Retained<NSToolbarItem>> {
    let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
    match identifier.to_string().as_str() {
        BACK => configure_navigation_button(
            &item,
            "chevron.left",
            Text::ToolbarBack,
            sel!(goBack:),
            target,
            mtm,
        ),
        FORWARD => configure_navigation_button(
            &item,
            "chevron.right",
            Text::ToolbarForward,
            sel!(goForward:),
            target,
            mtm,
        ),
        RELOAD => configure_navigation_button(
            &item,
            "arrow.clockwise",
            Text::ToolbarReload,
            sel!(reloadPage:),
            target,
            mtm,
        ),
        NEW_TAB => configure_button(&item, "plus", Text::ToolbarNewTab, sel!(newTab:), target),
        READER => configure_button(
            &item,
            "doc.plaintext",
            Text::ToolbarReader,
            sel!(toggleReader:),
            target,
        ),
        ADDRESS => {
            item.setLabel(&NSString::from_str(text(Text::ToolbarAddress)));
            item.setView(address_view);
        }
        PRIVATE => {
            item.setLabel(&NSString::from_str(text(Text::PrivateWindowLabel)));
            item.setView(Some(&super::sidebar_controls::private_toolbar_label(mtm)));
        }
        _ => return None,
    }
    Some(item)
}

/// Back, forward and reload: an item whose view is wong's own icon
/// button, so that an unavailable one is shown at the round's 30%
/// (`colors::UNAVAILABLE_OPACITY`) like the sidebar's, instead of the way
/// AppKit dims a disabled toolbar item. AppKit does not validate items
/// with a view; [`set_navigation_available`] keeps them current. Reload
/// is one of them so that the three stand the same way: an item with a
/// view has no glass of its own, and one glass circle beside two bare
/// symbols read as a different kind of button.
fn configure_navigation_button(
    item: &NSToolbarItem,
    symbol: &str,
    label: Text,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let button = controls::icon_button(symbol, text(label), action, target, mtm);
    // The opacity says "unavailable"; AppKit's own dimming on top of it
    // would make the symbol vanish.
    let cell = button
        .cell()
        .and_then(|cell| cell.downcast::<NSButtonCell>().ok());
    if let Some(cell) = cell {
        cell.setImageDimsWhenDisabled(false);
    }
    item.setLabel(&NSString::from_str(text(label)));
    item.setView(Some(&button));
}

/// Shows the back or forward item of `toolbar` as available or not: an
/// unavailable one stays in place, at rest (decision 55).
pub fn set_navigation_available(toolbar: &NSToolbar, identifier: &str, available: bool) {
    let button = toolbar
        .items()
        .iter()
        .find(|item| item.itemIdentifier().to_string() == identifier)
        .and_then(|item| item.view())
        .and_then(|view| view.downcast::<NSButton>().ok());
    if let Some(button) = button {
        show_availability(&button, available);
    }
}

/// Enables or disables `button` and shows which: an unavailable button
/// stays in place at `colors::UNAVAILABLE_OPACITY` instead of being hidden
/// or dimmed by AppKit (decision 55). Used by the toolbar's navigation
/// items and the sidebar's buttons alike, so both look the same.
pub fn show_availability(button: &NSButton, available: bool) {
    button.setEnabled(available);
    button.setAlphaValue(if available {
        1.0
    } else {
        colors::UNAVAILABLE_OPACITY
    });
}

/// A plain toolbar item: AppKit's own bordered button with `symbol`, and
/// `label` as its name, tooltip and spoken description.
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
