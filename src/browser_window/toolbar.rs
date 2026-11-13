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
    NSImage, NSMenu, NSMenuItem, NSMenuToolbarItem, NSToolbar, NSToolbarDelegate,
    NSToolbarDisplayMode, NSToolbarFlexibleSpaceItemIdentifier, NSToolbarItem,
    NSToolbarSidebarTrackingSeparatorItemIdentifier, NSToolbarToggleSidebarItemIdentifier, NSView,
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
pub const PROTECTION: &str = "wong.toolbar.protection";
pub const READER: &str = "wong.toolbar.reader";
pub const DOWNLOADS: &str = "wong.toolbar.downloads";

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

/// Item identifiers from left to right for `layout`. The downloads button
/// only appears once something was downloaded this session.
/// `extension_ids` adds one button per loaded web extension before the
/// shield.
pub fn item_identifiers(
    layout: TabLayout,
    show_downloads: bool,
    extension_ids: &[String],
) -> Retained<NSArray<NSString>> {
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
        NSString::from_str(READER),
        flexible_space,
    ]);
    if show_downloads {
        identifiers.push(NSString::from_str(DOWNLOADS));
    }
    identifiers.extend(extension_ids.iter().map(|id| {
        NSString::from_str(&format!(
            "{}{id}",
            crate::extensions::TOOLBAR_IDENTIFIER_PREFIX
        ))
    }));
    identifiers.extend([NSString::from_str(PROTECTION), NSString::from_str(NEW_TAB)]);
    NSArray::from_retained_slice(&identifiers)
}

/// What the protection item shows for the selected tab.
pub struct ProtectionStatus {
    pub state: crate::content_blocking::ProtectionState,
    /// Settings key of the selected tab's site, if it shows a page.
    pub site: Option<String>,
    pub disabled_for_site: bool,
}

/// The shield button with a menu: status line and the per-site switch.
/// Its contents are filled by [`update_protection_item`].
pub fn make_protection_item(
    identifier: &NSString,
    mtm: MainThreadMarker,
) -> Retained<NSMenuToolbarItem> {
    let item = NSMenuToolbarItem::initWithItemIdentifier(NSMenuToolbarItem::alloc(mtm), identifier);
    item.setShowsIndicator(false);
    item.setBordered(true);
    item
}

/// The shield's symbol, its status line and its menu (status line and the
/// per-site switch), shared by the toolbar item and the sidebar button.
pub struct ProtectionLook {
    pub symbol: &'static str,
    pub headline: Text,
    pub menu: Retained<NSMenu>,
}

pub fn protection_look(
    status: &ProtectionStatus,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> ProtectionLook {
    use crate::content_blocking::ProtectionState;

    let (symbol, headline) = match status.state {
        ProtectionState::Off => ("shield.slash", Text::ProtectionOffEverywhere),
        ProtectionState::Starting => ("shield", Text::ProtectionStarting),
        ProtectionState::Failed => ("exclamationmark.shield", Text::ProtectionUnavailable),
        ProtectionState::Ready if status.disabled_for_site => {
            ("shield.slash", Text::ProtectionOffForSite)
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

/// Refreshes the shield symbol, label and menu of the protection item.
pub fn update_protection_item(
    item: &NSMenuToolbarItem,
    status: &ProtectionStatus,
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    let look = protection_look(status, target, mtm);
    let label = NSString::from_str(text(Text::ToolbarProtection));
    item.setLabel(&label);
    item.setToolTip(Some(&NSString::from_str(text(look.headline))));
    item.setImage(
        NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(look.symbol),
            Some(&label),
        )
        .as_deref(),
    );
    item.setMenu(&look.menu);
}

/// The downloads button: a menu listing this session's downloads.
pub fn make_downloads_item(
    identifier: &NSString,
    mtm: MainThreadMarker,
) -> Retained<NSMenuToolbarItem> {
    let item = NSMenuToolbarItem::initWithItemIdentifier(NSMenuToolbarItem::alloc(mtm), identifier);
    item.setShowsIndicator(false);
    item.setBordered(true);
    let label = NSString::from_str(text(Text::ToolbarDownloads));
    item.setLabel(&label);
    item.setToolTip(Some(&label));
    item.setImage(
        NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str("arrow.down.circle"),
            Some(&label),
        )
        .as_deref(),
    );
    item
}

/// Refills the downloads menu of the toolbar item.
pub fn update_downloads_item(
    item: &NSMenuToolbarItem,
    downloads: &[crate::downloads::DownloadSummary],
    target: &AnyObject,
    mtm: MainThreadMarker,
) {
    item.setMenu(&downloads_menu(downloads, target, mtm));
}

/// The downloads menu: one row per download (finished ones reveal the file
/// in Finder, running ones offer Cancel), then folder and clear. Shared by
/// the toolbar item and the sidebar button.
pub fn downloads_menu(
    downloads: &[crate::downloads::DownloadSummary],
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSMenu> {
    use crate::downloads::DownloadState;

    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    for (index, download) in downloads.iter().enumerate() {
        let name = if download.file_name.is_empty() {
            text(Text::DownloadPreparing)
        } else {
            &download.file_name
        };
        let entry = NSMenuItem::new(mtm);
        entry.setTag(index as isize);
        match download.state {
            DownloadState::Finished => {
                entry.setTitle(&NSString::from_str(name));
                unsafe {
                    entry.setTarget(Some(target));
                    entry.setAction(Some(sel!(revealDownload:)));
                }
            }
            DownloadState::Failed => {
                entry.setTitle(&NSString::from_str(&format!(
                    "{name} — {}",
                    text(Text::DownloadFailed)
                )));
                entry.setEnabled(false);
            }
            DownloadState::InProgress { fraction } => {
                let progress = fraction.map_or_else(
                    || "…".to_string(),
                    |fraction| format!("{:.0}%", fraction * 100.0),
                );
                entry.setTitle(&NSString::from_str(&format!("{name} — {progress}")));
                let actions = NSMenu::new(mtm);
                let cancel = NSMenuItem::new(mtm);
                cancel.setTitle(&NSString::from_str(text(Text::DownloadCancel)));
                cancel.setTag(index as isize);
                unsafe {
                    cancel.setTarget(Some(target));
                    cancel.setAction(Some(sel!(cancelDownload:)));
                }
                actions.addItem(&cancel);
                entry.setSubmenu(Some(&actions));
            }
        }
        menu.addItem(&entry);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    for (title, action) in [
        (Text::DownloadsShowFolder, sel!(showDownloadsFolder:)),
        (Text::DownloadsClear, sel!(clearDownloads:)),
    ] {
        let entry = NSMenuItem::new(mtm);
        entry.setTitle(&NSString::from_str(text(title)));
        unsafe {
            entry.setTarget(Some(target));
            entry.setAction(Some(action));
        }
        menu.addItem(&entry);
    }
    menu
}

/// Builds one of wong's own items. Returns `None` for identifiers AppKit
/// provides itself (spaces, sidebar toggle) and for the protection item,
/// which the window controller creates with [`make_protection_item`].
pub fn make_item(
    identifier: &NSString,
    target: &AnyObject,
    address_view: Option<&NSView>,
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
