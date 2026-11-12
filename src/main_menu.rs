//! The menu bar.
//!
//! Every item sends its action to the first responder (no explicit target), so
//! the focused window's controller or the application delegate handles it.
//! Standard selectors (`copy:`, `performClose:` and so on) are answered by
//! AppKit itself.

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSString};

/// Builds the complete menu bar.
pub fn build(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu_bar = NSMenu::new(mtm);
    for submenu in [
        application_menu(mtm),
        file_menu(mtm),
        edit_menu(mtm),
        view_menu(mtm),
        history_menu(mtm),
        window_menu(mtm),
    ] {
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(&submenu));
        menu_bar.addItem(&holder);
    }
    menu_bar
}

fn application_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu("wong", mtm);
    menu.addItem(&item(
        "About wong",
        Some(sel!(orderFrontStandardAboutPanel:)),
        "",
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item("Hide wong", Some(sel!(hide:)), "h", mtm));
    let hide_others = item("Hide Others", Some(sel!(hideOtherApplications:)), "h", mtm);
    hide_others
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    menu.addItem(&hide_others);
    menu.addItem(&item(
        "Show All",
        Some(sel!(unhideAllApplications:)),
        "",
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item("Quit wong", Some(sel!(terminate:)), "q", mtm));
    menu
}

fn file_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu("File", mtm);
    menu.addItem(&item("New Window", Some(sel!(newWindow:)), "n", mtm));
    let private_window = item(
        "New Private Window",
        Some(sel!(newPrivateWindow:)),
        "n",
        mtm,
    );
    private_window
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
    menu.addItem(&private_window);
    menu.addItem(&item(
        "Open Location…",
        Some(sel!(focusAddressField:)),
        "l",
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item("Close Window", Some(sel!(performClose:)), "w", mtm));
    menu
}

fn edit_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu("Edit", mtm);
    menu.addItem(&item("Undo", Some(sel!(undo:)), "z", mtm));
    let redo = item("Redo", Some(sel!(redo:)), "z", mtm);
    redo.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
    menu.addItem(&redo);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item("Cut", Some(sel!(cut:)), "x", mtm));
    menu.addItem(&item("Copy", Some(sel!(copy:)), "c", mtm));
    menu.addItem(&item("Paste", Some(sel!(paste:)), "v", mtm));
    menu.addItem(&item("Select All", Some(sel!(selectAll:)), "a", mtm));
    menu
}

fn view_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu("View", mtm);
    menu.addItem(&item("Reload Page", Some(sel!(reloadPage:)), "r", mtm));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    let full_screen = item("Enter Full Screen", Some(sel!(toggleFullScreen:)), "f", mtm);
    full_screen.setKeyEquivalentModifierMask(
        NSEventModifierFlags::Command | NSEventModifierFlags::Control,
    );
    menu.addItem(&full_screen);
    menu
}

fn history_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu("History", mtm);
    menu.addItem(&item("Back", Some(sel!(goBack:)), "[", mtm));
    menu.addItem(&item("Forward", Some(sel!(goForward:)), "]", mtm));
    menu
}

fn window_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu("Window", mtm);
    menu.addItem(&item("Minimize", Some(sel!(performMiniaturize:)), "m", mtm));
    menu.addItem(&item("Zoom", Some(sel!(performZoom:)), "", mtm));
    // Registering the menu lets AppKit list open windows in it automatically.
    objc2_app_kit::NSApplication::sharedApplication(mtm).setWindowsMenu(Some(&menu));
    menu
}

fn titled_menu(title: &str, mtm: MainThreadMarker) -> Retained<NSMenu> {
    NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title))
}

/// A menu item with ⌘ plus `key` as its shortcut (empty `key` for none).
fn item(
    title: &str,
    action: Option<Sel>,
    key: &str,
    mtm: MainThreadMarker,
) -> Retained<NSMenuItem> {
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    }
}
