//! Application lifecycle and app-wide menu actions.
//!
//! Opens the first window at launch, reopens one when the Dock icon is clicked
//! with no windows, and handles actions that are not tied to one window: new
//! window, new private window, tab layout and language.
//!
//! Menu items have no explicit target. AppKit walks the responder chain, which
//! ends at the application delegate, so the methods below receive an action
//! when no window handled it first. `newTab:` is the example: a focused
//! browser window adds a tab, and with no window open a new window is created.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegate, NSControlStateValueOff, NSControlStateValueOn, NSMenu,
    NSMenuDelegate, NSMenuItem,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSNotification, NSURL};

use crate::app::library_menus;
use crate::app::main_menu;
use crate::localization::{self, Language};
use crate::model::session;
use crate::services::change_notices::{self, Change};
use crate::services::content_blocking;
use crate::services::downloads;
use crate::services::internal_pages;
use crate::services::session_store;
use crate::services::settings::{self, LanguagePreference, TabLayout};
use crate::services::web_view_configuration::BrowsingMode;
use crate::ui::browser_window::BrowserWindowController;
use crate::ui::dialogs::{download_dialogs, library_dialogs};

define_class!(
    // SAFETY: NSObject has no subclassing requirements and AppDelegate does
    // not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongAppDelegate"]
    pub struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        /// Everything a window relies on is set up here, before the first
        /// window can exist. When a link in another app starts wong,
        /// AppKit hands the link over (`application:openURLs:`) before
        /// `applicationDidFinishLaunching:`; with the set-up there, that
        /// window was built without the density, without the extension
        /// controller, and with protection off its page was held for
        /// ever (ADR 0035, F12).
        #[unsafe(method(applicationWillFinishLaunching:))]
        fn application_will_finish_launching(&self, _notification: &NSNotification) {
            let mtm = self.mtm();
            apply_density();
            downloads::set_change_handler(BrowserWindowController::downloads_did_change, mtm);
            downloads::set_destination_asker(download_dialogs::ask_where_to_save, mtm);
            change_notices::set_handler(forward_change);
            // Custom engines' keywords become search shortcuts once,
            // before anything can write the engines (decision 60d).
            crate::services::settings::migrate_search_shortcuts();
            // A private-window proxy choice whose source went away in an
            // earlier version is cleared (decision 63/2).
            crate::services::settings::forget_lost_private_window_proxy(
                &crate::services::settings::containers(),
            );
            // Windows open at once. Until the blocking rules are ready,
            // page loads are held back (see `decide_navigation`), so no page
            // loads unprotected. Cached rules are ready within milliseconds;
            // the first launch after the lists change compiles for up to a
            // minute while the shield says "starting".
            // Deleted containers' data goes now, before any tab could be
            // using their stores (decision 38).
            crate::services::web_view_configuration::remove_deleted_container_stores(mtm);
            content_blocking::start(mtm, BrowserWindowController::protection_ready);
            crate::ui::extensions::start(mtm);
            start_session_autosave();
            start_tab_sleep_checks();
            // Screen lock, sleep and switching user lock the password
            // manager at once (decision 80, 2A).
            crate::services::passwords::lock_events::start(mtm);
        }

        #[unsafe(method(applicationDidFinishLaunching:))]
        fn application_did_finish_launching(&self, _notification: &NSNotification) {
            let mtm = self.mtm();
            // `wong apple.com example.org` opens each address in its own
            // tab, which also makes the app scriptable from a terminal.
            let initial_inputs: Vec<String> = std::env::args()
                .skip(1)
                // Finder passes "-psn_..." to apps started by double-click
                // on older systems; it is not an address.
                .filter(|argument| !argument.starts_with("-psn_"))
                // A debug build's test switch is not an address.
                .filter(|argument| !is_test_switch(argument))
                .map(|argument| absolute_if_file(&argument))
                .collect();
            // Addresses given at launch win; otherwise the windows open at
            // the last quit come back.
            let saved = session_store::load(&session_store::default_path());
            // A window that is open already shows the link that started
            // wong.
            let opened_by_a_link = BrowserWindowController::standard_windows();
            match session::windows_at_launch(
                !initial_inputs.is_empty(),
                !saved.is_empty(),
                !opened_by_a_link.is_empty(),
            ) {
                session::LaunchWindows::OpenAddresses | session::LaunchWindows::OpenEmpty => {
                    BrowserWindowController::open(BrowsingMode::Standard, &initial_inputs, mtm);
                }
                session::LaunchWindows::Restore => {
                    BrowserWindowController::restore_session(&saved, mtm);
                    // The link is what was asked for: its window goes
                    // back in front of the restored ones.
                    for window in &opened_by_a_link {
                        window.bring_to_front();
                    }
                }
                session::LaunchWindows::KeepOpen => {}
            }
            // Icons kept for bookmarks and tabs that are gone since the
            // last run are removed (decision 55); the windows are open, so
            // the session says which tabs there are.
            prune_site_icons();
            // The first launch shows a short tour (decision 42).
            crate::ui::welcome_window::show_once(mtm);
            NSApplication::sharedApplication(mtm).activate();
            crate::services::crash_journal::offer_after_crash(mtm);
        }

        /// Quitting with running or paused downloads asks first, once
        /// (decision 57): they cannot go on in the next run, because
        /// what resumes a download is never written to disk. On "Quit"
        /// they are stopped and their unfinished files removed.
        #[unsafe(method(applicationShouldTerminate:))]
        fn application_should_terminate(&self, _application: &NSApplication) -> objc2_app_kit::NSApplicationTerminateReply {
            let mtm = self.mtm();
            let unfinished = downloads::unfinished_count(mtm);
            if unfinished == 0 {
                return objc2_app_kit::NSApplicationTerminateReply::TerminateNow;
            }
            if !download_dialogs::confirm_quit_with_downloads(unfinished, mtm) {
                return objc2_app_kit::NSApplicationTerminateReply::TerminateCancel;
            }
            downloads::stop_all(mtm);
            objc2_app_kit::NSApplicationTerminateReply::TerminateNow
        }

        /// Saves the open standard windows for the next launch and
        /// removes the site icons no bookmark or saved tab uses.
        #[unsafe(method(applicationWillTerminate:))]
        fn application_will_terminate(&self, _notification: &NSNotification) {
            crate::services::passwords::lock_now();
            crate::services::passwords::clipboard::clear_on_quit();
            save_session(PruneIcons::Always);
        }

        /// Links opened from other apps when wong is the default browser,
        /// and files opened with wong from Finder or the Dock (decision 48).
        /// They open as tabs in the frontmost window, or a new window.
        /// `file:` addresses always open as files, never as a search
        /// (`address_input::resolve`).
        #[unsafe(method(application:openURLs:))]
        fn application_open_urls(&self, _application: &NSApplication, urls: &NSArray<NSURL>) {
            open_urls(&urls.to_vec(), self.mtm());
        }

        /// Clicking the Dock icon with every window closed opens a new one,
        /// like Safari.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn application_should_handle_reopen(&self, _application: &NSApplication, has_visible_windows: bool) -> bool {
            if !has_visible_windows {
                BrowserWindowController::open(BrowsingMode::Standard, &[], self.mtm());
            }
            true
        }
    }

    unsafe impl NSMenuDelegate for AppDelegate {
        /// Fills the History and Bookmarks menus right before they open.
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            library_menus::update(menu, self.mtm());
        }
    }

    impl AppDelegate {
        /// File > New Window (⌘N).
        #[unsafe(method(newWindow:))]
        fn new_window(&self, _sender: Option<&AnyObject>) {
            BrowserWindowController::open(BrowsingMode::Standard, &[], self.mtm());
        }

        /// File > Open File… (⌘O): local files, each in its own tab.
        #[unsafe(method(openFile:))]
        fn open_file(&self, _sender: Option<&AnyObject>) {
            let panel = objc2_app_kit::NSOpenPanel::openPanel(self.mtm());
            panel.setCanChooseFiles(true);
            panel.setCanChooseDirectories(false);
            panel.setAllowsMultipleSelection(true);
            if panel.runModal() == objc2_app_kit::NSModalResponseOK {
                open_urls(&panel.URLs().to_vec(), self.mtm());
            }
        }

        /// File > New Private Window (⇧⌘N).
        #[unsafe(method(newPrivateWindow:))]
        fn new_private_window(&self, _sender: Option<&AnyObject>) {
            BrowserWindowController::open(BrowsingMode::Private, &[], self.mtm());
        }

        /// File > New Tab (⌘T) when no browser window is focused.
        #[unsafe(method(newTab:))]
        fn new_tab(&self, _sender: Option<&AnyObject>) {
            BrowserWindowController::open(BrowsingMode::Standard, &[], self.mtm());
        }

        /// A History or Bookmarks menu item chosen with no window open.
        #[unsafe(method(openURLFromMenu:))]
        fn open_url_from_menu(&self, sender: &NSMenuItem) {
            if let Some(url) = represented_url(sender) {
                BrowserWindowController::open(BrowsingMode::Standard, &[url], self.mtm());
            }
        }

        /// History > Show All History (⌘Y) with no window open.
        #[unsafe(method(showHistory:))]
        fn show_history(&self, _sender: Option<&AnyObject>) {
            let url = internal_pages::HISTORY_URL.to_string();
            BrowserWindowController::open(BrowsingMode::Standard, &[url], self.mtm());
        }

        /// Bookmarks > Show All Bookmarks (⌥⌘B) with no window open.
        #[unsafe(method(showBookmarks:))]
        fn show_bookmarks(&self, _sender: Option<&AnyObject>) {
            let url = internal_pages::BOOKMARKS_URL.to_string();
            BrowserWindowController::open(BrowsingMode::Standard, &[url], self.mtm());
        }

        /// File > Close Tab (⌘W) while a window without tabs is in front
        /// (Settings, Welcome): closes that window, as ⌘W does everywhere
        /// on the Mac.
        #[unsafe(method(closeTab:))]
        fn close_front_window(&self, sender: Option<&AnyObject>) {
            if let Some(window) = NSApplication::sharedApplication(self.mtm()).keyWindow() {
                window.performClose(sender);
            }
        }

        /// Help > Keyboard Shortcuts: Settings on the Shortcuts pane.
        #[unsafe(method(showKeyboardShortcuts:))]
        fn show_keyboard_shortcuts(&self, _sender: Option<&AnyObject>) {
            crate::ui::settings_window::show_shortcuts(self.mtm());
        }

        /// Help > Show Crash Logs (temporary, decision 71).
        #[unsafe(method(showCrashLogs:))]
        fn show_crash_logs(&self, _sender: Option<&AnyObject>) {
            crate::services::crash_journal::show_folder();
        }

        /// wong > Welcome to wong….
        #[unsafe(method(showWelcome:))]
        fn show_welcome(&self, _sender: Option<&AnyObject>) {
            crate::ui::welcome_window::show(self.mtm());
        }

        /// wong > Settings… (⌘,).
        #[unsafe(method(showSettings:))]
        fn show_settings(&self, _sender: Option<&AnyObject>) {
            crate::ui::settings_window::show(self.mtm());
        }

        /// File > Reopen Closed Tab (⇧⌘T) with no window open.
        #[unsafe(method(reopenClosedTab:))]
        fn reopen_closed_tab(&self, _sender: Option<&AnyObject>) {
            if let Some(address) = BrowserWindowController::pop_closed_tab() {
                BrowserWindowController::open(BrowsingMode::Standard, &[address], self.mtm());
            }
        }

        /// Bookmarks > Import Bookmarks….
        #[unsafe(method(importBookmarks:))]
        fn import_bookmarks(&self, _sender: Option<&AnyObject>) {
            library_dialogs::run_import_bookmarks(self.mtm());
        }

        /// Bookmarks > Export Bookmarks….
        #[unsafe(method(exportBookmarks:))]
        fn export_bookmarks(&self, _sender: Option<&AnyObject>) {
            library_dialogs::run_export_bookmarks(self.mtm());
        }

        /// History > Clear History….
        #[unsafe(method(clearHistory:))]
        fn clear_history(&self, _sender: Option<&AnyObject>) {
            library_dialogs::run_clear_history_alert(self.mtm());
        }

        /// View > Tabs on Top.
        #[unsafe(method(showTabsOnTop:))]
        fn show_tabs_on_top(&self, _sender: Option<&AnyObject>) {
            settings::set_tab_layout(TabLayout::Top);
            BrowserWindowController::apply_settings_to_all_windows();
        }

        /// View > Tabs in Sidebar.
        #[unsafe(method(showTabsInSidebar:))]
        fn show_tabs_in_sidebar(&self, _sender: Option<&AnyObject>) {
            settings::set_tab_layout(TabLayout::Sidebar);
            BrowserWindowController::apply_settings_to_all_windows();
        }

        /// wong > Language > (System or a language). The item's tag says
        /// which; see `main_menu::language_tag`.
        #[unsafe(method(setLanguage:))]
        fn set_language(&self, sender: &NSMenuItem) {
            let preference = language_for_tag(sender.tag())
                .map_or(LanguagePreference::System, LanguagePreference::Fixed);
            settings::set_language_preference(preference);
            apply_language(self, self.mtm());
            crate::ui::settings_window::refresh_if_created();
            BrowserWindowController::apply_settings_to_all_windows();
        }

        /// Puts check marks next to the active tab layout and language.
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            update_check_mark(item);
            is_enabled_without_window(item)
        }
    }
);

impl AppDelegate {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        SHARED_DELEGATE.with(|cell| {
            let _ = cell.set(this.clone());
        });
        this
    }
}

thread_local! {
    /// The application delegate, kept so code outside it can rebuild the
    /// menu bar (it fills the History and Bookmarks menus).
    static SHARED_DELEGATE: std::cell::OnceCell<Retained<AppDelegate>> = const { std::cell::OnceCell::new() };
}

/// Re-activates the language from the settings and rebuilds the menu bar;
/// used by the settings window.
pub fn reapply_language(mtm: MainThreadMarker) {
    if let Some(delegate) = SHARED_DELEGATE.with(|cell| cell.get().cloned()) {
        apply_language(&delegate, mtm);
    }
}

/// Activates the language from the settings and rebuilds the menu bar in it.
/// The delegate fills the History and Bookmarks menus.
pub fn apply_language(delegate: &AppDelegate, mtm: MainThreadMarker) {
    localization::set_active_language(settings::resolved_language());
    main_menu::install(ProtocolObject::from_ref(delegate), mtm);
}

/// The URL a generated History or Bookmarks menu item carries.
pub fn represented_url(item: &NSMenuItem) -> Option<String> {
    let object = item.representedObject()?;
    let url = object.downcast_ref::<objc2_foundation::NSString>()?;
    Some(url.to_string())
}

/// When saving the session also tidies the site icons on disk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PruneIcons {
    /// When tabs came or went, or an icon was written since the last
    /// tidying (the autosave).
    WhenDue,
    /// In any case (at quit).
    Always,
}

/// Saves the open standard windows if they changed since the last save.
/// The session is put together once and also says which site icons may
/// stay on disk; it used to be built a second time for that.
fn save_session(prune: PruneIcons) {
    use crate::services::site_icon_store;
    let current = BrowserWindowController::current_session();
    let saved = session_store::save_if_changed(&session_store::default_path(), &current);
    if let Err(error) = &saved {
        eprintln!("wong: could not save the session: {error}");
    }
    // Tabs came or went, or an icon was kept for a tab that may have
    // closed again since: icons of sites no tab is on any more go too.
    let due = saved.is_ok_and(|written| written) || site_icon_store::wrote_since_prune();
    if due || prune == PruneIcons::Always {
        site_icon_store::prune_to(&site_icon_store::cacheable_hosts(&current));
    }
}

/// Removes the site icons on disk that no bookmark and no saved tab uses
/// any more (decision 55, `services::site_icon_store`).
fn prune_site_icons() {
    crate::services::site_icon_store::prune_to(&BrowserWindowController::icon_cacheable_hosts());
}

/// Saves the session every `AUTOSAVE_INTERVAL_SECONDS` while wong runs.
fn start_session_autosave() {
    let tick = block2::RcBlock::new(|_timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
        save_session(PruneIcons::WhenDue)
    });
    let timer = unsafe {
        objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            session::AUTOSAVE_INTERVAL_SECONDS,
            true,
            &tick,
        )
    };
    // A scheduled timer is retained by the run loop and repeats until wong
    // quits; this handle is not needed.
    drop(timer);
}

/// Checks every minute for idle tabs to put to sleep, for tabs whose
/// sound ended unnoticed and for live folders due a refresh (decision 39).
fn start_tab_sleep_checks() {
    let tick = block2::RcBlock::new(|_timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
        BrowserWindowController::check_playing_tabs();
        BrowserWindowController::sleep_idle_tabs();
        prune_history_once_a_day();
        crate::services::live_folder_fetch::refresh_due(
            &crate::services::settings::live_folders().list,
        );
    });
    let timer = unsafe {
        objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(60.0, true, &tick)
    };
    // Retained by the run loop until wong quits.
    drop(timer);
}

/// Applies the history retention the user chose, once a day while wong
/// runs. It used to be applied at launch only, so a wong that ran for
/// weeks kept visits long past their time.
fn prune_history_once_a_day() {
    const DAY_SECONDS: i64 = 24 * 60 * 60;
    thread_local! {
        /// When the retention was last applied; the launch counts.
        static LAST_PRUNED_AT: std::cell::Cell<i64> = std::cell::Cell::new(crate::services::library::now());
    }
    let now = crate::services::library::now();
    // A clock that was set back counts as a day gone by.
    let since_last = now - LAST_PRUNED_AT.get();
    if !(0..DAY_SECONDS).contains(&since_last) {
        LAST_PRUNED_AT.set(now);
        crate::services::library::prune_history();
    }
}

/// Whether a menu item works with no browser window focused: adding a
/// bookmark needs a page (windows enable it themselves), reopening a tab
/// needs a closed tab.
fn is_enabled_without_window(item: &NSMenuItem) -> bool {
    match item.action() {
        Some(action) if action == sel!(reopenClosedTab:) => {
            BrowserWindowController::has_closed_tabs()
        }
        Some(action) => action != sel!(addBookmark:),
        None => true,
    }
}

/// Sets the check mark of tab layout and language items; other items are
/// left alone.
fn update_check_mark(item: &NSMenuItem) {
    let Some(action) = item.action() else { return };
    let checked = if action == sel!(showTabsOnTop:) {
        settings::tab_layout() == TabLayout::Top
    } else if action == sel!(showTabsInSidebar:) {
        settings::tab_layout() == TabLayout::Sidebar
    } else if action == sel!(setLanguage:) {
        match settings::language_preference() {
            LanguagePreference::System => item.tag() == main_menu::LANGUAGE_SYSTEM_TAG,
            LanguagePreference::Fixed(language) => item.tag() == main_menu::language_tag(language),
        }
    } else {
        return;
    };
    item.setState(if checked {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
}

fn language_for_tag(tag: isize) -> Option<Language> {
    Language::ALL
        .into_iter()
        .find(|language| main_menu::language_tag(*language) == tag)
}

/// Forwards a service's change notice to the windows that show it
/// (see `services::change_notices`).
fn forward_change(change: Change) {
    match change {
        Change::Library => {
            BrowserWindowController::library_did_change();
            // A bookmark may be gone, and its site's icon with it.
            prune_site_icons();
        }
        Change::HistoryCleared => BrowserWindowController::forget_closed_tabs(),
        Change::LiveFolders => BrowserWindowController::live_folders_changed(),
        Change::Account => crate::ui::settings_window::refresh_if_created(),
        Change::SiteIconsRemoved => BrowserWindowController::site_icons_removed(),
        Change::Passwords => crate::ui::settings_window::refresh_if_created(),
        Change::PasswordsLocked => crate::ui::settings_window::passwords_locked(),
    }
}

/// Opens `urls` as tabs in the front window (or a new one).
fn open_urls(urls: &[Retained<NSURL>], mtm: MainThreadMarker) {
    let addresses: Vec<String> = urls
        .iter()
        .filter_map(|url| url.absoluteString().map(|address| address.to_string()))
        // Addresses handed over by other apps never open wong's own pages.
        .filter(|address| !internal_pages::is_internal_address(address))
        .collect();
    if !addresses.is_empty() {
        BrowserWindowController::open_in_front_window(&addresses, mtm);
    }
}

/// What every debug-only test switch starts with.
#[cfg(debug_assertions)]
const TEST_SWITCH_PREFIX: &str = "--wong-test-";

/// Whether `argument` is a switch for test runs that only debug builds
/// know (every `--wong-test-` argument: the test authenticator, the test
/// certificate, the panel answer; ADR 0048). Such an argument is never
/// opened as an address, so it can never become a search; release builds
/// have none.
fn is_test_switch(argument: &str) -> bool {
    #[cfg(debug_assertions)]
    if argument.starts_with(TEST_SWITCH_PREFIX) {
        return true;
    }
    let _ = argument;
    false
}

/// A launch argument naming an existing file (`wong notes.html`) becomes
/// its absolute path, which the address field rules open as a file; any
/// other argument is kept as typed.
fn absolute_if_file(argument: &str) -> String {
    let path = std::path::Path::new(argument);
    if !path.is_file() {
        return argument.to_string();
    }
    std::fs::canonicalize(path)
        .map(|absolute| absolute.to_string_lossy().into_owned())
        .unwrap_or_else(|_| argument.to_string())
}

/// Sets the interface density from the saved setting (decision 50).
pub fn apply_density() {
    use crate::ui::design::density::{self, Density};
    density::set(if settings::compact_density() {
        Density::Compact
    } else {
        Density::Airy
    });
}
