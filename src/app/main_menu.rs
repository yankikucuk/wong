//! The menu bar.
//!
//! Every item sends its action to the first responder (no explicit target), so
//! the focused window's controller or the application delegate handles it.
//! Standard selectors (`copy:`, `performClose:` and so on)
//! are answered by AppKit itself.
//!
//! Titles come from `localization`; when the language changes the whole
//! menu bar is rebuilt with [`install`]. The shortcuts set here are the
//! built-in ones; `menu_shortcuts` applies the user's changes on top. Check
//! marks (tab layout, language) are set by `validateMenuItem:` in the
//! application delegate.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::runtime::Sel;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuDelegate, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::localization::{Language, Text, text};

/// Menu item tag for "Use System Language". Fixed languages use their index
/// in [`Language::ALL`] plus one.
pub const LANGUAGE_SYSTEM_TAG: isize = 0;

/// Tag of the Language menu item for `language`.
pub fn language_tag(language: Language) -> isize {
    let index = Language::ALL
        .iter()
        .position(|candidate| *candidate == language)
        .unwrap_or(0);
    index as isize + 1
}

/// Builds the menu bar in the active language and installs it.
/// `library_delegate` fills the History and Bookmarks menus when they open
/// (see `library_menus`).
pub fn install(library_delegate: &ProtocolObject<dyn NSMenuDelegate>, mtm: MainThreadMarker) {
    let application = NSApplication::sharedApplication(mtm);
    let menu_bar = NSMenu::new(mtm);
    let window_menu = window_menu(mtm);
    let help_menu = help_menu(mtm);
    for submenu in [
        application_menu(mtm),
        file_menu(mtm),
        edit_menu(mtm),
        view_menu(mtm),
        history_menu(library_delegate, mtm),
        bookmarks_menu(library_delegate, mtm),
        window_menu.clone(),
        help_menu.clone(),
    ] {
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(&submenu));
        menu_bar.addItem(&holder);
    }
    // The user's own shortcuts (decision 39) replace the built-in ones.
    crate::app::menu_shortcuts::apply(&menu_bar);
    application.setMainMenu(Some(&menu_bar));
    // Registering the Window menu lets AppKit list open windows in it.
    application.setWindowsMenu(Some(&window_menu));
    // Registering the Help menu gives it macOS's menu search.
    application.setHelpMenu(Some(&help_menu));
}

/// Help: the searchable list of every keyboard shortcut (decision 50) and
/// the temporary crash journal's folder (decision 71).
fn help_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu(text(Text::MenuHelp), mtm);
    menu.addItem(&item(
        Text::MenuKeyboardShortcuts,
        sel!(showKeyboardShortcuts:),
        "",
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuShowCrashLogs,
        sel!(showCrashLogs:),
        "",
        mtm,
    ));
    menu
}

/// wong: About, Welcome, Settings, Language, Hide and Quit.
fn application_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu("wong", mtm);
    menu.addItem(&item(
        Text::MenuAbout,
        sel!(orderFrontStandardAboutPanel:),
        "",
        mtm,
    ));
    menu.addItem(&item(Text::MenuWelcome, sel!(showWelcome:), "", mtm));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(Text::MenuSettings, sel!(showSettings:), ",", mtm));
    let language = NSMenuItem::new(mtm);
    language.setTitle(&NSString::from_str(text(Text::MenuLanguage)));
    language.setSubmenu(Some(&language_menu(mtm)));
    menu.addItem(&language);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(Text::MenuHide, sel!(hide:), "h", mtm));
    menu.addItem(&item_with_modifiers(
        Text::MenuHideOthers,
        sel!(hideOtherApplications:),
        "h",
        NSEventModifierFlags::Command | NSEventModifierFlags::Option,
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuShowAll,
        sel!(unhideAllApplications:),
        "",
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(Text::MenuQuit, sel!(terminate:), "q", mtm));
    menu
}

/// "Use System Language" followed by every language in its own name.
fn language_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu(text(Text::MenuLanguage), mtm);
    let system = item(Text::MenuLanguageSystem, sel!(setLanguage:), "", mtm);
    system.setTag(LANGUAGE_SYSTEM_TAG);
    menu.addItem(&system);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    for language in Language::ALL {
        let entry = plain_item(language.native_name(), sel!(setLanguage:), "", mtm);
        entry.setTag(language_tag(language));
        menu.addItem(&entry);
    }
    menu
}

/// File: windows and tabs, Open File, export, print, share and close.
fn file_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu(text(Text::MenuFile), mtm);
    menu.addItem(&item(Text::MenuNewTab, sel!(newTab:), "t", mtm));
    menu.addItem(&item(Text::MenuNewWindow, sel!(newWindow:), "n", mtm));
    menu.addItem(&item_with_modifiers(
        Text::MenuNewPrivateWindow,
        sel!(newPrivateWindow:),
        "n",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&item(Text::MenuOpenFile, sel!(openFile:), "o", mtm));
    menu.addItem(&item(
        Text::MenuOpenLocation,
        sel!(focusAddressField:),
        "l",
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(Text::MenuExportPDF, sel!(exportPDF:), "", mtm));
    menu.addItem(&item_with_modifiers(
        Text::MenuScreenshot,
        sel!(saveScreenshot:),
        "s",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuScreenshotWholePage,
        sel!(saveWholePageScreenshot:),
        "",
        mtm,
    ));
    menu.addItem(&item(Text::MenuPrint, sel!(printPage:), "p", mtm));
    // The macOS share picker for the page's address (decision 57).
    menu.addItem(&item(Text::MenuShare, sel!(sharePage:), "", mtm));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(Text::MenuCloseTab, sel!(closeTab:), "w", mtm));
    menu.addItem(&item_with_modifiers(
        Text::MenuCloseOtherTabs,
        sel!(closeOtherTabs:),
        "w",
        NSEventModifierFlags::Command | NSEventModifierFlags::Option,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuReopenClosedTab,
        sel!(reopenClosedTab:),
        "t",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuCloseWindow,
        sel!(performClose:),
        "w",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // Sharing setups as files (decision 42).
    menu.addItem(&item(Text::MenuImportShared, sel!(importShared:), "", mtm));
    menu
}

/// Edit: the standard editing items, copying the page address, find and
/// Fill Password.
fn edit_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu(text(Text::MenuEdit), mtm);
    menu.addItem(&item(Text::MenuUndo, sel!(undo:), "z", mtm));
    menu.addItem(&item_with_modifiers(
        Text::MenuRedo,
        sel!(redo:),
        "z",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(Text::MenuCut, sel!(cut:), "x", mtm));
    menu.addItem(&item(Text::MenuCopy, sel!(copy:), "c", mtm));
    menu.addItem(&item(Text::MenuPaste, sel!(paste:), "v", mtm));
    menu.addItem(&item(Text::MenuSelectAll, sel!(selectAll:), "a", mtm));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item_with_modifiers(
        Text::MenuCopyAddress,
        sel!(copyPageAddress:),
        "c",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuCopyAddressMarkdown,
        sel!(copyPageAddressAsMarkdown:),
        "c",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift | NSEventModifierFlags::Option,
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(Text::MenuFind, sel!(showFindBar:), "f", mtm));
    menu.addItem(&item(Text::MenuFindNext, sel!(findNext:), "g", mtm));
    menu.addItem(&item_with_modifiers(
        Text::MenuFindPrevious,
        sel!(findPrevious:),
        "g",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuUseSelectionForFind,
        sel!(useSelectionForFind:),
        "e",
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // The saved logins for the focused field (decision 80, 3A); the key
    // is Safari's AutoFill one. macOS would move ⌘\ to another key on
    // layouts without a backslash key, and on Turkish Q (PC) it picks ⌘,,
    // which is Settings; so the key stays as it is (Settings > Shortcuts
    // changes it, KNOWN-ISSUES).
    let fill_password = item(Text::MenuFillPassword, sel!(fillPassword:), "\\", mtm);
    fill_password.setAllowsAutomaticKeyEquivalentLocalization(false);
    menu.addItem(&fill_password);
    menu
}

/// View: tab layout, reload, zoom, reader, page tools, split view, focus
/// mode and full screen.
fn view_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu(text(Text::MenuView), mtm);
    menu.addItem(&item(Text::MenuTabsOnTop, sel!(showTabsOnTop:), "", mtm));
    menu.addItem(&item(
        Text::MenuTabsInSidebar,
        sel!(showTabsInSidebar:),
        "",
        mtm,
    ));
    // Same shortcut as Safari's sidebar.
    menu.addItem(&item_with_modifiers(
        Text::MenuToggleSidebar,
        sel!(toggleCompactSidebar:),
        "l",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(Text::MenuReloadPage, sel!(reloadPage:), "r", mtm));
    // Shown in place of Reload while ⌥ is held, as in Safari.
    let from_origin = item_with_modifiers(
        Text::MenuReloadFromOrigin,
        sel!(reloadFromOrigin:),
        "r",
        NSEventModifierFlags::Command | NSEventModifierFlags::Option,
        mtm,
    );
    from_origin.setAlternate(true);
    menu.addItem(&from_origin);
    menu.addItem(&item_with_modifiers(
        Text::MenuStartPage,
        sel!(goToStartPage:),
        "h",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&item(Text::MenuCommands, sel!(showCommands:), "k", mtm));
    menu.addItem(&item_with_modifiers(
        Text::MenuLinkHints,
        sel!(showLinkHints:),
        "f",
        NSEventModifierFlags::Control | NSEventModifierFlags::Option,
        mtm,
    ));
    menu.addItem(&item(Text::MenuStop, sel!(stopLoading:), ".", mtm));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(Text::MenuActualSize, sel!(actualSize:), "0", mtm));
    menu.addItem(&item(Text::MenuZoomIn, sel!(zoomIn:), "+", mtm));
    // ⌘= zooms in too, as in Safari (no Shift needed on most layouts).
    let zoom_in_equals = item(Text::MenuZoomIn, sel!(zoomIn:), "=", mtm);
    hide_keeping_shortcut(&zoom_in_equals);
    menu.addItem(&zoom_in_equals);
    menu.addItem(&item(Text::MenuZoomOut, sel!(zoomOut:), "-", mtm));
    // Same shortcut as Safari's Reader.
    menu.addItem(&item_with_modifiers(
        Text::MenuShowReader,
        sel!(toggleReader:),
        "r",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    // Same shortcut as Safari's Downloads list.
    menu.addItem(&item_with_modifiers(
        Text::MenuShowLibrary,
        sel!(toggleLibrary:),
        "l",
        NSEventModifierFlags::Command | NSEventModifierFlags::Option,
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuSiteInformation,
        sel!(showSiteInformation:),
        "",
        mtm,
    ));
    // Same shortcut as Safari's Show Page Source.
    menu.addItem(&item_with_modifiers(
        Text::MenuViewPageSource,
        sel!(viewPageSource:),
        "u",
        NSEventModifierFlags::Command | NSEventModifierFlags::Option,
        mtm,
    ));
    menu.addItem(&item(Text::MenuBoostSite, sel!(boostSite:), "", mtm));
    menu.addItem(&item(Text::MenuZapElements, sel!(zapElements:), "", mtm));
    menu.addItem(&item(
        Text::MenuShowZappedElements,
        sel!(showZappedElements:),
        "",
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuExportSplitView,
        sel!(exportSplitView:),
        "",
        mtm,
    ));
    // ⌃⇧ for split view, as in Arc (decision 50).
    let control_shift = NSEventModifierFlags::Control | NSEventModifierFlags::Shift;
    menu.addItem(&item_with_modifiers(
        Text::MenuSplitWithPreviousTab,
        sel!(splitWithPreviousTab:),
        "=",
        control_shift,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuNextPane,
        sel!(focusNextPane:),
        "]",
        control_shift,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuPreviousPane,
        sel!(focusPreviousPane:),
        "[",
        control_shift,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuCloseSplitView,
        sel!(closeSplitView:),
        "-",
        control_shift,
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // Only the page (decision 43).
    menu.addItem(&item_with_modifiers(
        Text::MenuFocusMode,
        sel!(toggleFocusMode:),
        "f",
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuEnterFullScreen,
        sel!(toggleFullScreen:),
        "f",
        NSEventModifierFlags::Command | NSEventModifierFlags::Control,
        mtm,
    ));
    menu
}

/// History: back, forward and the history page; `library_delegate` adds
/// the recently visited pages when it opens.
fn history_menu(
    library_delegate: &ProtocolObject<dyn NSMenuDelegate>,
    mtm: MainThreadMarker,
) -> Retained<NSMenu> {
    let menu = titled_menu(text(Text::MenuHistory), mtm);
    menu.addItem(&item(Text::MenuBack, sel!(goBack:), "[", mtm));
    menu.addItem(&item(Text::MenuForward, sel!(goForward:), "]", mtm));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(
        Text::MenuShowAllHistory,
        sel!(showHistory:),
        "y",
        mtm,
    ));
    menu.addItem(&item(Text::MenuClearHistory, sel!(clearHistory:), "", mtm));
    menu.setDelegate(Some(library_delegate));
    menu
}

/// Bookmarks: add, show, import and export; `library_delegate` adds the
/// bookmark tree below the last separator when it opens.
fn bookmarks_menu(
    library_delegate: &ProtocolObject<dyn NSMenuDelegate>,
    mtm: MainThreadMarker,
) -> Retained<NSMenu> {
    let menu = titled_menu(text(Text::MenuBookmarks), mtm);
    menu.addItem(&item(Text::MenuAddBookmark, sel!(addBookmark:), "d", mtm));
    menu.addItem(&item_with_modifiers(
        Text::MenuShowBookmarks,
        sel!(showBookmarks:),
        "b",
        NSEventModifierFlags::Command | NSEventModifierFlags::Option,
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(
        Text::MenuImportBookmarks,
        sel!(importBookmarks:),
        "",
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuExportBookmarks,
        sel!(exportBookmarks:),
        "",
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.setDelegate(Some(library_delegate));
    menu
}

/// Window: tab and workspace navigation and management, plus the hidden
/// number shortcuts. AppKit appends the list of open windows.
fn window_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = titled_menu(text(Text::MenuWindow), mtm);
    menu.addItem(&item(
        Text::MenuMinimize,
        sel!(performMiniaturize:),
        "m",
        mtm,
    ));
    menu.addItem(&item(Text::MenuZoom, sel!(performZoom:), "", mtm));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // ⇧⌘] and ⇧⌘[ match Safari's tab switching shortcuts.
    let shift_command = NSEventModifierFlags::Command | NSEventModifierFlags::Shift;
    menu.addItem(&item_with_modifiers(
        Text::MenuNextTab,
        sel!(selectNextTab:),
        "]",
        shift_command,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuPreviousTab,
        sel!(selectPreviousTab:),
        "[",
        shift_command,
        mtm,
    ));
    // Chrome's ⌥⌘→ / ⌥⌘← as well, hidden so the menu stays short.
    let option_command = NSEventModifierFlags::Command | NSEventModifierFlags::Option;
    for (action, arrow) in [
        (sel!(selectNextTab:), "\u{F703}"),
        (sel!(selectPreviousTab:), "\u{F702}"),
    ] {
        let alias = plain_item("", action, arrow, mtm);
        alias.setKeyEquivalentModifierMask(option_command);
        hide_keeping_shortcut(&alias);
        menu.addItem(&alias);
    }
    // F6 / ⇧F6 move between the address field, the sidebar and the page.
    menu.addItem(&item_with_modifiers(
        Text::MenuFocusNextArea,
        sel!(focusNextArea:),
        "\u{F709}",
        NSEventModifierFlags::empty(),
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuFocusPreviousArea,
        sel!(focusPreviousArea:),
        "\u{F709}",
        NSEventModifierFlags::Shift,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuSearchTabs,
        sel!(searchTabs:),
        "a",
        shift_command,
        mtm,
    ));
    let control_shift = NSEventModifierFlags::Control | NSEventModifierFlags::Shift;
    menu.addItem(&item_with_modifiers(
        Text::MenuMoveTabLeft,
        sel!(moveTabLeft:),
        "\u{F72C}",
        control_shift,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuMoveTabRight,
        sel!(moveTabRight:),
        "\u{F72D}",
        control_shift,
        mtm,
    ));
    // The sidebar's "Clear" (decision 55): here so it is a command with a
    // name, which the shortcut editor and the address bar can find. No
    // default shortcut: it closes many tabs at once.
    menu.addItem(&item(
        Text::MenuClearTabs,
        sel!(clearWorkspaceTabs:),
        "",
        mtm,
    ));
    // The menu way of dragging a tab out of its window (decision 57).
    menu.addItem(&item(
        Text::MenuMoveTabToNewWindow,
        sel!(moveTabToNewWindow:),
        "",
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // Workspaces (decision 37). ⌃⌘] and ⌃⌘[ mirror the tab shortcuts.
    menu.addItem(&item(Text::MenuNewWorkspace, sel!(newWorkspace:), "", mtm));
    menu.addItem(&item(
        Text::MenuNewLiveFolder,
        sel!(newLiveFolder:),
        "",
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuWorkspaceTheme,
        sel!(editWorkspaceTheme:),
        "",
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuExportWorkspace,
        sel!(exportWorkspace:),
        "",
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuEditWorkspace,
        sel!(editWorkspace:),
        "",
        mtm,
    ));
    menu.addItem(&item(
        Text::MenuDeleteWorkspace,
        sel!(deleteWorkspace:),
        "",
        mtm,
    ));
    let control_command = NSEventModifierFlags::Command | NSEventModifierFlags::Control;
    menu.addItem(&item_with_modifiers(
        Text::MenuNextWorkspace,
        sel!(nextWorkspace:),
        "]",
        control_command,
        mtm,
    ));
    menu.addItem(&item_with_modifiers(
        Text::MenuPreviousWorkspace,
        sel!(previousWorkspace:),
        "[",
        control_command,
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // Titles switch to Unpin / Unmute for the selected tab in
    // validateMenuItem: (browser_window).
    menu.addItem(&item(
        Text::MenuPinTab,
        sel!(togglePinSelectedTab:),
        "",
        mtm,
    ));
    // ⌃M, as in Firefox.
    menu.addItem(&item_with_modifiers(
        Text::MenuMuteTab,
        sel!(toggleMuteSelectedTab:),
        "m",
        NSEventModifierFlags::Control,
        mtm,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // ⌘1…⌘8 select a tab, ⌘9 the last one (Safari's shortcuts). Hidden so
    // the menu stays short; the shortcuts still work.
    for number in 1..=9 {
        let shortcut = plain_item("", sel!(selectTabByNumber:), &number.to_string(), mtm);
        shortcut.setTag(number);
        hide_keeping_shortcut(&shortcut);
        menu.addItem(&shortcut);
    }
    // ⌃1…⌃9 show a workspace by its place (as in Arc). Hidden too.
    for number in 1..=9 {
        let shortcut = plain_item("", sel!(selectWorkspaceByNumber:), &number.to_string(), mtm);
        shortcut.setKeyEquivalentModifierMask(NSEventModifierFlags::Control);
        shortcut.setTag(number);
        hide_keeping_shortcut(&shortcut);
        menu.addItem(&shortcut);
    }
    menu
}

/// An empty menu called `title`.
fn titled_menu(title: &str, mtm: MainThreadMarker) -> Retained<NSMenu> {
    NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title))
}

/// A localized menu item with ⌘ plus `key` as its shortcut (empty `key` for
/// none).
fn item(title: Text, action: Sel, key: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    plain_item(text(title), action, key, mtm)
}

/// A localized menu item whose shortcut is `key` with exactly `modifiers`
/// (which replace the default ⌘).
fn item_with_modifiers(
    title: Text,
    action: Sel,
    key: &str,
    modifiers: NSEventModifierFlags,
    mtm: MainThreadMarker,
) -> Retained<NSMenuItem> {
    let menu_item = item(title, action, key, mtm);
    menu_item.setKeyEquivalentModifierMask(modifiers);
    menu_item
}

/// A menu item with a title that is not localized (a language's own name,
/// or none for hidden shortcuts) and ⌘ plus `key` as its shortcut.
fn plain_item(title: &str, action: Sel, key: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            Some(action),
            &NSString::from_str(key),
        )
    }
}

/// Hides `item` from the menu while its shortcut keeps working: extra keys
/// for a command that is listed elsewhere, kept out so the menu stays short.
fn hide_keeping_shortcut(item: &NSMenuItem) {
    item.setHidden(true);
    item.setAllowsKeyEquivalentWhenHidden(true);
}
