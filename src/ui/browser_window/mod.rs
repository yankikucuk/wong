//! One browser window: its tabs, toolbar, address field and the web view of
//! the selected tab.
//!
//! `BrowserWindowController` is an Objective-C class defined in Rust. It is
//! the window delegate (so it sits in the responder chain and receives menu
//! actions such as ⌘T, ⌘L and ⌘W), the toolbar delegate, and the navigation
//! and UI delegate of every web view in the window.
//!
//! View structure (`window_layout`):
//!
//! ```text
//! NSWindow (full-size content; a toolbar only with tabs on top)
//! └─ content view      the window's ground and the workspace's tint
//!    ├─ sidebar        header, address field, tab list, footer (sidebar layout)
//!    └─ page card      the selected tab's WKWebView, or its split group
//! titlebar accessory   tab strip                               (top layout)
//! ```
//!
//! Lifetime: AppKit and WebKit keep only weak references to delegates, so open
//! controllers are held in `OPEN_WINDOWS` until their window closes, and every
//! delegate and observer is detached before a web view or window goes away.
//!
//! How the code is split: this file holds the class itself (its state and
//! every Objective-C method, which stay short and call into the rest). The
//! controller's plain Rust methods live in topic files, each an
//! `impl BrowserWindowController` block that shares this file's imports
//! (`use super::*`):
//!
//! - setting up and refreshing: `window_setup`, `window_session`,
//!   `window_refresh`, `window_layout`, `toolbar`, `toolbar_state`,
//!   `sidebar_controls`
//! - tabs: `tab_lifecycle`, `tab_views/`, `tab_icons`, `tab_audio`,
//!   `tab_capture` (camera and microphone in use), `tab_sleeping`,
//!   `tab_selection`, `tab_rename`, `tab_switcher`, `essentials`,
//!   `folder_*`, `live_folder_views`, `split_view`, `tab_moving` (a tab
//!   into another window), `tab_preview` (the hover card)
//! - pages: `navigation`, `modified_clicks` (a ⌘-click the page's script
//!   follows), `page_requests`, `page_security`, `page_zoom`,
//!   `site_settings_views` (pop-ups, autoplay and JavaScript per site),
//!   `page_overrides`, `page_dialogs`, `page_menu` (the context menu),
//!   `page_sharing` (the share picker), `developer_tools` (inspectable
//!   pages, View Page Source), `password_fill`, `password_bar` and
//!   `code_fill` (saving and filling logins and codes, ADR 0048, 0049),
//!   `reader_view`, `reader_detection`, `find_bar`, `find_in_page`,
//!   `json_viewer`, `local_files`, `printing`, `error_page`,
//!   `waiting_view`, `glance`, `modified_clicks` (⌘-clicks a page's
//!   script follows)
//! - address: `address_bar`, `address_field`, `address_palette`,
//!   `address_suggestions`
//! - workspaces and panels: `workspace_*`, `floating_panel` (how a panel
//!   is shown), `site_panel`, `site_style_views`, `theme_panel`,
//!   `certificate_panel`, `downloads_panel`, `library_panel`, `share_actions`,
//!   `extension_bridge`
//! - look and motion: `page_card`, `page_scroll`, `page_theme`,
//!   `sidebar_metrics`, `motion`, `focus_mode`, `download_animation`,
//!   `media_card`, `keyboard_commands`, `keyboard_focus`

mod address_bar;
mod address_field;
mod address_palette;
mod address_suggestions;
mod certificate_panel;
mod code_fill;
mod developer_tools;
mod download_animation;
mod downloads_panel;
mod error_page;
mod essentials;
mod extension_bridge;
mod find_bar;
mod find_in_page;
mod floating_panel;
mod focus_mode;
mod folder_actions;
mod folder_views;
mod library_panel;
mod live_folder_views;
mod local_files;
mod navigation;
mod page_requests;
mod page_security;
mod page_sharing;
mod page_theme;
mod page_zoom;
mod password_bar;
mod password_fill;
mod reader_detection;
mod reader_view;
mod share_actions;
mod site_panel;
mod site_settings_views;
mod site_style_views;
mod tab_icons;
mod tab_lifecycle;
mod tab_moving;
mod toolbar_state;
mod window_refresh;
mod window_session;
mod window_setup;
pub use live_folder_views::remove_live_folder;
pub use site_settings_views::{choice_name, setting_name};
pub use site_style_views::styles_changed;
mod glance;
mod json_viewer;
mod keyboard_commands;
mod keyboard_focus;
mod media_card;
mod modified_clicks;
mod motion;
mod page_card;
mod page_dialogs;
mod page_menu;
mod page_overrides;
mod page_scroll;
mod printing;
mod sidebar_controls;
mod sidebar_metrics;
mod split_view;
mod tab_audio;
mod tab_capture;
mod tab_preview;
mod tab_rename;
mod tab_selection;
mod tab_sleeping;
mod tab_switcher;
mod tab_views;
mod theme_panel;
mod toolbar;
mod waiting_view;
mod window_layout;
mod workspace_swipe;
mod workspace_tabs;

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::ptr;

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSBeep, NSButton, NSControl, NSControlTextEditingDelegate,
    NSImage, NSMenuItem, NSSearchFieldDelegate, NSTextField, NSTextFieldDelegate, NSTextView,
    NSToolbar, NSToolbarDelegate, NSToolbarItem, NSUserInterfaceLayoutOrientation, NSView,
    NSWindow, NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility, NSWindowToolbarStyle,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSDictionary, NSError, NSKeyValueChangeKey,
    NSKeyValueObservingOptions, NSNotification, NSObjectNSKeyValueObserverRegistration, NSPoint,
    NSRect, NSSize, NSString, NSURL, NSURLAuthenticationChallenge,
    NSURLAuthenticationMethodDefault, NSURLAuthenticationMethodHTTPBasic,
    NSURLAuthenticationMethodHTTPDigest, NSURLAuthenticationMethodNTLM, NSURLCredential,
    NSURLCredentialPersistence, NSURLRequest, NSURLSessionAuthChallengeDisposition,
};
use objc2_web_kit::{
    WKDownload, WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction,
    WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse,
    WKNavigationResponsePolicy, WKNavigationType, WKOpenPanelParameters, WKPermissionDecision,
    WKSecurityOrigin, WKUIDelegate, WKUserContentController, WKWebExtensionContext,
    WKWebExtensionTab, WKWebExtensionWindow, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
    WKWindowFeatures,
};

use crate::localization::{Text, text};
use crate::model::address_input;
use crate::model::session;
use crate::model::site_permissions::{self, Capability, Decision};
use crate::model::tab_list::{AfterClose, ClearPlan, CloseShortcut, TabList};
use crate::model::zoom;
use crate::services::content_blocking;
use crate::services::downloads;
use crate::services::internal_pages::{self, TrustedInternalLoads, absolute_address};
use crate::services::library;
use crate::services::reader;
use crate::services::settings::{self, TabLayout};
use crate::services::site_icons;
use crate::services::web_view_configuration::{self, BrowsingMode};
use crate::ui::dialogs::library_dialogs;
use crate::ui::dialogs::workspace_dialogs;
use crate::ui::extensions;
use objc2_app_kit::NSUserInterfaceItemIdentification;

use self::local_files::{load_request, load_url};
use self::tab_views::{TabSidebar, TabStrip, TabSummary};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{self, space, symbol_size, type_size};

/// The size of the first window, before the user ever resized one
/// (`window_setup::opening_window_size`).
const INITIAL_WINDOW_SIZE: NSSize = NSSize::new(1280.0, 820.0);
/// The smallest a window can be made; below it the sidebar and the page
/// no longer both fit.
const MINIMUM_WINDOW_SIZE: NSSize = NSSize::new(640.0, 420.0);
/// The address field's width in the toolbar (tabs on top): never
/// narrower than the minimum, the preferred width when there is room.
const ADDRESS_FIELD_MINIMUM_WIDTH: f64 = 240.0;
const ADDRESS_FIELD_PREFERRED_WIDTH: f64 = 560.0;

/// `WKWebView` properties observed to keep tab titles and the address field
/// current, including changes made by page script without a navigation,
/// and to show when a page starts or stops using the camera or the
/// microphone (`tab_capture`).
const OBSERVED_KEY_PATHS: [&str; 6] = [
    "title",
    "URL",
    "estimatedProgress",
    "loading",
    "cameraCaptureState",
    "microphoneCaptureState",
];

/// `buttonNumber` WebKit reports for the middle mouse button.
const MIDDLE_MOUSE_BUTTON: isize = 2;

/// How many closed tabs ⇧⌘T can bring back. Enough for a workspace
/// emptied with "Clear" (decision 55) to come back whole; 20 before.
const MAXIMUM_CLOSED_TABS: usize = 100;

thread_local! {
    /// Addresses of recently closed tabs in standard windows, newest last.
    /// In memory only: nothing about closed tabs is written to disk.
    static CLOSED_TABS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };

    /// The standard window closed last, with the tabs of all its
    /// workspaces. It is what the session holds while no open window has
    /// anything to save (`current_session`), so closing the last window
    /// and quitting brings that window back at the next launch instead of
    /// nothing (ADR 0035, F02). Forgotten with the closed tabs when the
    /// history is cleared.
    static LAST_CLOSED_WINDOW: RefCell<Option<session::WindowSession>> = const { RefCell::new(None) };

    /// Page loads requested while the blocking rules were still compiling,
    /// replayed by `protection_ready`.
    static HELD_LOADS: RefCell<Vec<(Retained<WKWebView>, Retained<NSURLRequest>)>> = const { RefCell::new(Vec::new()) };

    /// The hosts the user allowed over plain http with "Open Anyway" in
    /// standard windows (`model::https_only`). In memory only, so the list
    /// ends when wong quits; a private window keeps its own.
    static STANDARD_HTTP_HOSTS: RefCell<crate::model::https_only::SessionHosts> = RefCell::new(crate::model::https_only::SessionHosts::default());

    /// Strong references to every open window controller. AppKit is
    /// main-thread only, so a thread-local is the natural owner.
    static OPEN_WINDOWS: RefCell<Vec<Retained<BrowserWindowController>>> = const { RefCell::new(Vec::new()) };
}

/// The tabs of a window that show a page wong generated (the reader, an
/// error page), each with the address it stands for and, while the page
/// is on its way, the navigation that loads it (`page_overrides`).
type GeneratedPages = page_overrides::PageOverrides<Retained<NSURL>, Retained<WKNavigation>>;

/// Instance variables of `BrowserWindowController`. Views are created after
/// the controller because they need it as target and delegate, hence
/// `OnceCell`.
pub struct BrowserWindowState {
    /// Standard or private; fixed for the window's lifetime.
    mode: BrowsingMode,
    /// The downloads this window lists (`services::downloads`): the list
    /// all standard windows share, or this private window's own.
    download_list: downloads::DownloadList,
    /// Set while the window is being torn down, so web extensions are
    /// told that its tabs close with their window.
    window_is_closing: Cell<bool>,
    /// Shared by every tab of this window (one private session per window).
    data_store: Retained<WKWebsiteDataStore>,
    /// The shown workspace's tabs, their order, pins and selection.
    tabs: RefCell<TabList<Retained<WKWebView>>>,
    /// Tabs on top or in the sidebar (Settings), as last applied.
    layout: Cell<TabLayout>,
    /// Set while a deferred refresh is queued, so bursts of changes cause
    /// one rebuild.
    refresh_scheduled: Cell<bool>,
    /// Whether the controls currently show the selected tab as loading, so
    /// progress updates only redraw them when that flips.
    controls_show_loading: Cell<bool>,
    /// Whether the sidebar has the keyboard (F6; `keyboard_focus`).
    sidebar_has_keyboard: Cell<bool>,
    /// Whether `sidebar_bookmarks` must be read from the library again.
    bookmarks_stale: Cell<bool>,
    /// The enabled menu commands while the address field is being edited
    /// (`command_suggestions`).
    command_entries: RefCell<Option<Vec<crate::app::menu_shortcuts::Entry>>>,
    /// Set right before wong itself loads a `wong://` page (address field,
    /// menu), so `decide_navigation` can tell it from a website trying to
    /// open one. Kept per tab and address, so a page in another tab cannot
    /// use it (decision 53d).
    trusted_internal_loads: RefCell<TrustedInternalLoads>,
    /// The window this controller is the delegate of.
    window: OnceCell<Retained<NSWindow>>,
    /// Site icons by host, as this window loaded them (`site_icons`);
    /// `None` marks a host that was tried without success. Icons of
    /// bookmarks and saved tabs are also kept on disk (`site_icon_store`).
    site_icons: RefCell<std::collections::HashMap<String, Option<Retained<NSImage>>>>,
    /// The address palette (⌘L, ⌘T); see `address_palette`.
    address_palette: OnceCell<address_palette::AddressPalette>,
    /// Background, sidebar and page card (the window's content view).
    window_layout: OnceCell<window_layout::WindowLayout>,
    /// The workspace whose tabs `tabs` holds (decision 37); empty in
    /// private windows, which have no workspaces.
    workspace: RefCell<String>,
    /// The tabs of this window's other workspaces; see `workspace_tabs`.
    waiting_workspaces: RefCell<Vec<workspace_tabs::WaitingWorkspace>>,
    /// Tabs shown side by side (decision 37); see `split_view`.
    split_group: RefCell<Vec<Retained<WKWebView>>>,
    /// The web views last placed on the card, in order (`split_view`).
    placed_web_views: RefCell<Vec<Retained<WKWebView>>>,
    /// Names users gave tabs, and the open rename field (`tab_rename`).
    custom_titles: RefCell<tab_rename::CustomTitles>,
    renaming: RefCell<Option<tab_rename::Renaming>>,
    /// Page keys, most recently shown first, and the open ⌃Tab list
    /// (`tab_switcher`).
    recent_tabs: RefCell<Vec<usize>>,
    tab_switcher: RefCell<Option<tab_switcher::TabSwitcher>>,
    /// Page keys of tabs selected together (⌘/⇧-click) and the split hint
    /// shown while a tab is dragged over the page (`tab_selection`).
    multi_selection: RefCell<Vec<usize>>,
    split_hint: RefCell<Option<Retained<NSView>>>,
    /// Tab folders of all of the window's workspaces (`folder_actions`).
    folders: RefCell<crate::model::tab_folders::Folders>,
    /// The site the Boost editor is open for (`site_style_views`).
    boost_site: RefCell<Option<String>>,
    /// Essentials and pinned tabs' homes (`essentials`).
    pinned_book: RefCell<essentials::PinnedBook>,
    /// The open workspace theme panel (`theme_panel`).
    theme_panel: RefCell<Option<theme_panel::ThemePanel>>,
    /// The library, while the sidebar shows it instead of the tabs
    /// (`library_panel`).
    library_panel: RefCell<Option<library_panel::LibraryPanel>>,
    /// The panel shown over the page card, while one is open
    /// (`floating_panel`): site information, Boost, theme or downloads.
    open_panel: RefCell<Option<floating_panel::OpenPanel>>,
    /// Tabs whose page reads like an article (`reader_detection`).
    readable_pages: RefCell<std::collections::HashSet<usize>>,
    /// The shield badge inside the address field (decision 43).
    address_shield: OnceCell<Retained<NSButton>>,
    /// The camera and microphone indicator inside the address field,
    /// shown while the selected tab's page holds one (`tab_capture`).
    address_capture_badge: OnceCell<Retained<NSButton>>,
    /// Tabs whose page is scrolled away from its top, and the shade along
    /// the card's top edge that shows it (`page_scroll`).
    scrolled_pages: RefCell<std::collections::HashSet<usize>>,
    scroll_edge: OnceCell<Retained<NSView>>,
    /// Tabs listed at the last rebuild, so new rows can fade in (`motion`).
    listed_rows: RefCell<std::collections::HashSet<usize>>,
    /// Focus mode, and whether the sidebar was shown before it (`focus_mode`).
    focus_mode: Cell<bool>,
    sidebar_before_focus: Cell<bool>,
    /// The tab the sidebar's media card shows (`media_card`).
    media: RefCell<Option<media_card::MediaSession>>,
    /// A trackpad swipe over the sidebar in progress (`workspace_swipe`).
    swipe: RefCell<workspace_swipe::Swipe>,
    /// Sleeping tabs and idle times (`tab_sleeping`).
    sleep: RefCell<tab_sleeping::SleepBook>,
    /// A link previewed over the page (⌥-click); see `glance`.
    glance: RefCell<Option<glance::Glance>>,
    /// Whether the sidebar is shown in the sidebar layout (View > Show or
    /// Hide Sidebar).
    sidebar_shown: Cell<bool>,
    /// The tab list of each layout; both are built, the layout shows one.
    sidebar: OnceCell<TabSidebar>,
    tab_strip: OnceCell<TabStrip>,
    /// Inside of the page card: web views, waiting note, loading line,
    /// find bar.
    page_container: OnceCell<Retained<NSView>>,
    /// The address field's minimum and preferred widths, which only apply
    /// in the toolbar; in the sidebar the field fills its row.
    address_width_constraints: OnceCell<[Retained<objc2_app_kit::NSLayoutConstraint>; 2]>,
    /// The sidebar's downloads button, present once something was
    /// downloaded (sidebar layout only).
    sidebar_downloads_button: RefCell<Option<Retained<NSButton>>>,
    /// Covers the page while it waits for the blocking rules.
    waiting_view: OnceCell<waiting_view::WaitingView>,
    /// The one address field (an `address_field::AddressField`), moved
    /// between toolbar, sidebar and the address palette.
    address_field: OnceCell<Retained<NSTextField>>,
    /// Recreated with the toolbar; shows whether the tab is in reader view.
    reader_item: RefCell<Option<Retained<NSToolbarItem>>>,
    /// Recreated with the toolbar; present while downloads exist.
    downloads_item: RefCell<Option<Retained<NSToolbarItem>>>,
    /// Tabs showing the reader view, with the article's original address.
    reader_pages: RefCell<GeneratedPages>,
    /// Tabs showing an error page, with the address that failed.
    error_pages: RefCell<GeneratedPages>,
    /// What was set per site in this private window (decision 57): kept
    /// here until the window closes, never stored. Unused in a standard
    /// window, which reads and writes the stored choices.
    private_site_choices: RefCell<crate::model::site_settings::SiteChoicesBook>,
    /// Tabs whose page came from a submitted form (a request that was
    /// not a plain GET); wong does not load those again by itself.
    posted_pages: RefCell<std::collections::HashSet<usize>>,
    /// Whether the "may this site open a pop-up window?" question is on
    /// screen; further windows are dropped until it is answered.
    pop_up_question_open: Cell<bool>,
    /// The right click the page's context menu was last built for
    /// (`page_menu`); its commands act on it.
    page_menu_click: RefCell<Option<page_menu::MenuClick>>,
    /// The share picker shown last, kept alive with its delegate
    /// (`page_sharing`).
    share_picker: RefCell<Option<page_sharing::OpenSharePicker>>,
    /// The secure connections that failed, by the tab that shows the
    /// explanation, and the connection the certificate panel shows while
    /// it is open (`certificate_panel`).
    failed_connections:
        RefCell<std::collections::HashMap<usize, certificate_panel::ShownConnection>>,
    shown_connection: RefCell<Option<certificate_panel::ShownConnection>>,
    /// The address of the generated page each tab was last told to load
    /// and WebKit has not asked about yet (`navigation`): that one
    /// question is not a navigation to the site.
    generated_page_loads: RefCell<std::collections::HashMap<usize, String>>,
    /// The hosts allowed over plain http in this private window; unused
    /// in a standard window, which shares `STANDARD_HTTP_HOSTS`.
    private_http_hosts: RefCell<crate::model::https_only::SessionHosts>,
    /// The address field with the "Not Secure" badge in front of it.
    address_container: OnceCell<Retained<objc2_app_kit::NSStackView>>,
    /// Insecure (http) pages found to contain a password field.
    password_pages: RefCell<std::collections::HashSet<usize>>,
    /// Whether the "Allow downloads from this site?" question is on
    /// screen; further downloads are refused until it is answered.
    download_question_open: Cell<bool>,
    /// The hover preview of a tab, waiting or on screen (`tab_preview`).
    tab_preview: RefCell<Option<tab_preview::TabPreview>>,
    /// Set when the layout changed: the next scheduled refresh lines the
    /// sidebar's navigation row up with the window buttons once more.
    navigation_alignment_due: Cell<bool>,
    /// Web extension toolbar buttons by extension id (popups anchor here).
    extension_buttons: RefCell<std::collections::HashMap<String, Retained<NSButton>>>,
    /// Find in page (⌘F).
    find_bar: OnceCell<find_bar::FindBar>,
    /// The "Save password?" bar over the page (decision 80).
    password_bar: OnceCell<password_bar::PasswordBar>,
    /// The bar's pending offer, the login field each tab focused last and
    /// the field menu on its way (`password_fill`).
    passwords: RefCell<password_fill::PasswordState>,
    /// The thin progress bar over the top of the page and its width.
    loading_bar: OnceCell<(
        Retained<objc2_app_kit::NSBox>,
        Retained<objc2_app_kit::NSLayoutConstraint>,
    )>,
    /// Recreated with the toolbar; turns into Stop while a page loads.
    reload_item: RefCell<Option<Retained<NSToolbarItem>>>,
    /// Top-level bookmarks the sidebar shows, looked up by the row tag.
    sidebar_bookmarks: RefCell<Vec<library::BookmarkNode>>,
    /// What the sidebar's bookmark rows and its workspace header and
    /// marks were last built from (`fingerprint_of`); they are built
    /// again only when that changed.
    built_bookmarks: Cell<Option<u64>>,
    built_workspaces: Cell<Option<u64>>,
    /// Set while a refresh is queued for a little later
    /// (`schedule_refresh_soon`).
    later_refresh_scheduled: Cell<bool>,
    /// The list under the address field while typing.
    suggestions: RefCell<Option<address_suggestions::AddressSuggestions>>,
    /// Which tabs are muted or playing sound, and their reporting frames.
    tab_audio: RefCell<tab_audio::TabAudio<Retained<objc2_web_kit::WKFrameInfo>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the controller
    // does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongBrowserWindowController"]
    #[ivars = BrowserWindowState]
    pub struct BrowserWindowController;

    unsafe impl NSObjectProtocol for BrowserWindowController {}

    unsafe impl NSWindowDelegate for BrowserWindowController {
        /// Tells web extensions which window is in front.
        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            if self.ivars().mode == BrowsingMode::Standard {
                extensions::window_focused(self);
            }
        }

        /// The list is placed for the old size; close it. A size set in
        /// one step (zoom, an extension) is stored now; one dragged by
        /// the user is stored once, when the drag ends
        /// (`windowDidEndLiveResize:`), not for every frame of it.
        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            self.hide_suggestions();
            let dragging = self.ivars().window.get().is_some_and(|window| window.inLiveResize());
            if !dragging {
                self.remember_window_size();
            }
        }

        /// The user let go of the window's edge: its size is the one to
        /// open the next window at.
        #[unsafe(method(windowDidEndLiveResize:))]
        fn window_did_end_live_resize(&self, _notification: &NSNotification) {
            self.remember_window_size();
        }

        /// Everything that points back at the controller is detached
        /// (`tear_down`).
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.hide_suggestions();
            self.tear_down();
        }
    }

    unsafe impl NSToolbarDelegate for BrowserWindowController {
        /// Builds the top layout's toolbar items (`make_toolbar_item`).
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn toolbar_item(
            &self,
            _toolbar: &NSToolbar,
            identifier: &NSString,
            _will_be_inserted: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            self.make_toolbar_item(identifier)
        }

        /// The items of the top layout's toolbar (`toolbar::item_identifiers`).
        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn toolbar_default_item_identifiers(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar::item_identifiers(self.shows_downloads(), &self.extension_ids(), self.is_private())
        }

        /// The same items: the toolbar cannot be customised.
        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn toolbar_allowed_item_identifiers(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar::item_identifiers(self.shows_downloads(), &self.extension_ids(), self.is_private())
        }
    }

    unsafe impl NSControlTextEditingDelegate for BrowserWindowController {
        /// Typing in the address field: refresh the suggestion list.
        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, notification: &NSNotification) {
            if self.is_find_field(notification) {
                self.find(false);
            } else {
                self.update_suggestions();
            }
        }

        /// Editing ended in the rename field (the name is kept) or the
        /// address field (the suggestions and the palette go).
        #[unsafe(method(controlTextDidEndEditing:))]
        fn control_text_did_end_editing(&self, notification: &NSNotification) {
            if self.notification_is_rename_field(notification) {
                // Enter or leaving the field keeps the name.
                self.finish_renaming(true);
                return;
            }
            if !self.is_find_field(notification) {
                self.hide_suggestions();
                // Decided on the next pass: focusing the field again (⌘L
                // while already typing) ends and restarts editing, and the
                // palette must stay open then.
                let none: Option<&AnyObject> = None;
                unsafe {
                    let _: () = msg_send![
                        self,
                        performSelector: sel!(closeAddressPaletteIfIdle:),
                        withObject: none,
                        afterDelay: 0.0f64
                    ];
                }
                // The floating sidebar stayed open for typing; now it may go.
                self.conceal_floating_sidebar_when_idle();
            }
        }

        /// ↑ ↓ move through suggestions, Enter opens the highlighted one,
        /// Esc closes the list. Returns whether the key was handled here.
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn control_do_command(&self, control: &NSControl, _text_view: &NSTextView, command: Sel) -> bool {
            let in_find_field = self
                .ivars()
                .find_bar
                .get()
                .is_some_and(|bar| ptr::eq(&**bar.field as &NSControl, control));
            if let Some(handled) = self.handle_library_field_command(control, command) {
                handled
            } else if self.is_rename_field(control) {
                self.handle_rename_field_command(command)
            } else if in_find_field {
                self.handle_find_field_command(command)
            } else if self.handle_address_field_command(command) {
                true
            } else {
                self.leave_floating_address_field(command)
            }
        }
    }

    unsafe impl NSTextFieldDelegate for BrowserWindowController {}

    /// A browser window as WebKit's extension API sees it.
    unsafe impl WKWebExtensionWindow for BrowserWindowController {
        /// The shown workspace's tabs.
        #[unsafe(method_id(tabsForWebExtensionContext:))]
        fn extension_tabs(&self, _context: &WKWebExtensionContext) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionTab>>> {
            let tabs: Vec<Retained<WKWebView>> = self.ivars().tabs.borrow().iter().cloned().collect();
            let objects: Vec<Retained<ProtocolObject<dyn WKWebExtensionTab>>> = tabs
                .iter()
                .map(|web_view| ProtocolObject::from_retained(extensions::tab_for(web_view, self)))
                .collect();
            NSArray::from_retained_slice(&objects)
        }

        /// The selected tab.
        #[unsafe(method_id(activeTabForWebExtensionContext:))]
        fn extension_active_tab(&self, _context: &WKWebExtensionContext) -> Option<Retained<ProtocolObject<dyn WKWebExtensionTab>>> {
            self.selected_web_view()
                .map(|web_view| ProtocolObject::from_retained(extensions::tab_for(&web_view, self)))
        }

        /// Extensions never see private windows (`standard_windows`);
        /// answered for completeness.
        #[unsafe(method(isPrivateForWebExtensionContext:))]
        fn extension_is_private(&self, _context: &WKWebExtensionContext) -> bool {
            self.ivars().mode == BrowsingMode::Private
        }

        /// Every browser window is a normal one; wong has no pop-up
        /// window type.
        #[unsafe(method(windowTypeForWebExtensionContext:))]
        fn extension_window_type(&self, _context: &WKWebExtensionContext) -> objc2_web_kit::WKWebExtensionWindowType {
            objc2_web_kit::WKWebExtensionWindowType::Normal
        }

        /// Normal, minimised, maximised or full screen.
        #[unsafe(method(windowStateForWebExtensionContext:))]
        fn extension_window_state(&self, _context: &WKWebExtensionContext) -> objc2_web_kit::WKWebExtensionWindowState {
            self.current_extension_window_state()
        }

        /// `windows.update({state})`.
        #[unsafe(method(setWindowState:forWebExtensionContext:completionHandler:))]
        fn extension_set_window_state(&self, state: objc2_web_kit::WKWebExtensionWindowState, _context: &WKWebExtensionContext, completion: &DynBlock<dyn Fn(*mut NSError)>) {
            self.set_extension_window_state(state);
            completion.call((ptr::null_mut(),));
        }

        /// The frame of the screen the window is on, which WebKit needs to
        /// turn AppKit's bottom-up coordinates into the top-down ones
        /// extensions use.
        #[unsafe(method(screenFrameForWebExtensionContext:))]
        fn extension_screen_frame(&self, _context: &WKWebExtensionContext) -> NSRect {
            self.ivars()
                .window
                .get()
                .and_then(|window| window.screen())
                .map_or(NSRect::ZERO, |screen| screen.frame())
        }

        /// The window's frame in screen coordinates (`windows.Window`'s
        /// left, top, width and height).
        #[unsafe(method(frameForWebExtensionContext:))]
        fn extension_frame(&self, _context: &WKWebExtensionContext) -> NSRect {
            self.ivars().window.get().map_or(NSRect::ZERO, |window| window.frame())
        }

        /// `windows.update({left, top, width, height})`.
        #[unsafe(method(setFrame:forWebExtensionContext:completionHandler:))]
        fn extension_set_frame(&self, frame: NSRect, _context: &WKWebExtensionContext, completion: &DynBlock<dyn Fn(*mut NSError)>) {
            if let Some(window) = self.ivars().window.get() {
                window.setFrame_display(frame, true);
            }
            completion.call((ptr::null_mut(),));
        }

        /// `windows.update({focused: true})`.
        #[unsafe(method(focusForWebExtensionContext:completionHandler:))]
        fn extension_focus(&self, _context: &WKWebExtensionContext, completion: &DynBlock<dyn Fn(*mut NSError)>) {
            if let Some(window) = self.ivars().window.get() {
                window.makeKeyAndOrderFront(None);
            }
            completion.call((ptr::null_mut(),));
        }

        /// `windows.remove`: closes the window as its close button does.
        #[unsafe(method(closeForWebExtensionContext:completionHandler:))]
        fn extension_close(&self, _context: &WKWebExtensionContext, completion: &DynBlock<dyn Fn(*mut NSError)>) {
            if let Some(window) = self.ivars().window.get() {
                window.performClose(None);
            }
            completion.call((ptr::null_mut(),));
        }
    }

    unsafe impl NSSearchFieldDelegate for BrowserWindowController {}

    unsafe impl WKNavigationDelegate for BrowserWindowController {
        /// ⌘-click and middle-click on a link open it in a background tab
        /// next to the current one; everything else navigates normally.
        /// `preferences` are the page's own: JavaScript is switched off
        /// in them for a site the user set so (decision 57).
        #[unsafe(method(webView:decidePolicyForNavigationAction:preferences:decisionHandler:))]
        fn web_view_decide_policy(
            &self,
            web_view: &WKWebView,
            action: &WKNavigationAction,
            preferences: &objc2_web_kit::WKWebpagePreferences,
            decision_handler: &DynBlock<dyn Fn(WKNavigationActionPolicy, ptr::NonNull<objc2_web_kit::WKWebpagePreferences>)>,
        ) {
            let policy = self.decide_navigation(web_view, action);
            self.note_navigation_action(action, policy);
            // Which page asked, for auto-fill's rules (`password_fill`).
            self.note_password_navigation(web_view, action, policy);
            self.apply_script_rule(action, preferences);
            if policy != WKNavigationActionPolicy::Download {
                return decision_handler.call((policy, ptr::NonNull::from(preferences)));
            }
            // The site must be allowed to download first (decision 53b).
            let decision_handler = decision_handler.copy();
            let preferences = preferences.retain();
            let file = unsafe { action.request() }.URL();
            self.ask_before_download(web_view, file.as_deref(), move |allowed| {
                let policy = if allowed {
                    WKNavigationActionPolicy::Download
                } else {
                    WKNavigationActionPolicy::Cancel
                };
                decision_handler.call((policy, ptr::NonNull::from(&*preferences)));
            });
        }

        /// A main-frame navigation started: auto-fill's trail begins.
        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn web_view_did_start_provisional(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.password_navigation_started(web_view);
        }

        /// The server redirected the main frame: auto-fill's trail notes
        /// where to.
        #[unsafe(method(webView:didReceiveServerRedirectForProvisionalNavigation:))]
        fn web_view_did_redirect(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.password_navigation_redirected(web_view);
        }

        /// The main frame committed a new page: what the window kept
        /// about the old one goes, and the new page gets its zoom, font
        /// size, Boosts and sound rule.
        #[unsafe(method(webView:didCommitNavigation:))]
        fn web_view_did_commit_navigation(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>) {
            self.update_page_overrides_on_commit(web_view, navigation);
            self.password_navigation_committed(web_view);
            // Whatever committed, no generated page is on its way any more.
            self.ivars().generated_page_loads.borrow_mut().remove(&page_key(web_view));
            // The page with the password field is gone. Cleared only when
            // the next page finished, the red badge stayed on that page
            // while it loaded.
            self.ivars().password_pages.borrow_mut().remove(&page_key(web_view));
            self.ivars().tab_audio.borrow_mut().page_changed(page_key(web_view));
            self.report_tab_changed(web_view);
            self.apply_saved_zoom(web_view);
            self.apply_minimum_font_size(web_view);
            self.forget_readable(web_view);
            // A new page starts at its top.
            self.ivars().scrolled_pages.borrow_mut().remove(&page_key(web_view));
            self.refresh_scroll_edge();
            // Boosts and Zaps as they are now (`site_style_views`).
            self.restyle_page(web_view);
            // A site with its own autoplay rule gets a web view made for it.
            self.match_sound_rule(web_view);
            self.schedule_refresh();
        }

        /// Responses the tab cannot show, or that ask to be saved, become
        /// downloads.
        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn web_view_decide_response_policy(
            &self,
            web_view: &WKWebView,
            response: &WKNavigationResponse,
            decision_handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            crate::services::crash_journal::note(format!(
                "navigation response: {} ({})",
                crate::services::crash_journal::site_of_url(url_response_of(response).and_then(|answer| answer.URL()).as_deref(), self.is_private()),
                if unsafe { response.isForMainFrame() } { "main frame" } else { "subframe" }
            ));
            // A local file WebKit cannot show is not copied into Downloads
            // as a web download would be; the tab explains it instead.
            // Without a response there is nothing to decide on; WebKit's
            // own handling goes on (see `url_response_of`).
            let Some(url_response) = url_response_of(response) else {
                return decision_handler.call((WKNavigationResponsePolicy::Allow,));
            };
            let local_file = url_response.URL().filter(|url| url.isFileURL());
            let shown = unsafe { response.canShowMIMEType() }
                && !url_response
                    .MIMEType()
                    .is_some_and(|mime| local_files::is_unplayable_media(&mime.to_string()));
            if let (Some(file), false) = (local_file, shown) {
                decision_handler.call((WKNavigationResponsePolicy::Cancel,));
                self.show_unsupported_file(web_view, &file);
                return;
            }
            if !should_download(response, &url_response) {
                return decision_handler.call((WKNavigationResponsePolicy::Allow,));
            }
            // The site must be allowed to download first (decision 53b).
            let decision_handler = decision_handler.copy();
            let file = url_response.URL();
            self.ask_before_download(web_view, file.as_deref(), move |allowed| {
                decision_handler.call((if allowed {
                    WKNavigationResponsePolicy::Download
                } else {
                    WKNavigationResponsePolicy::Cancel
                },));
            });
        }

        /// A link or form became a download (decision 53b allowed it).
        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn web_view_action_became_download(&self, web_view: &WKWebView, _action: &WKNavigationAction, download: &WKDownload) {
            self.download_began(web_view, download);
        }

        /// A response became a download (`should_download`).
        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn web_view_response_became_download(&self, web_view: &WKWebView, _response: &WKNavigationResponse, download: &WKDownload) {
            self.download_began(web_view, download);
        }

        /// A site asks for a user name and password (HTTP authentication).
        /// Everything else (certificates, server trust) keeps WebKit's
        /// default handling.
        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn web_view_authentication_challenge(
            &self,
            web_view: &WKWebView,
            challenge: &NSURLAuthenticationChallenge,
            completion_handler: &DynBlock<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>,
        ) {
            self.answer_authentication_challenge(web_view, challenge, completion_handler.copy());
        }

        /// The page could not be reached (offline, unknown site, timeout,
        /// insecure connection, blocked address).
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn web_view_did_fail_provisional(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            crate::services::crash_journal::note(format!(
                "navigation failed: {} (main frame, {} {})",
                crate::services::crash_journal::site_of_url(unsafe { web_view.URL() }.as_deref(), self.is_private()),
                error.domain(),
                error.code()
            ));
            // The rules were set for the page that did not come; the one
            // still shown gets its own back (ADR 0035, F05).
            // An error page follows at once and is configured itself.
            let _ = self.apply_blocking_for_shown_page(web_view);
            self.show_failure(web_view, error);
            self.schedule_refresh();
        }

        /// The page's web content process ended (a crash, or the system
        /// took it down): the tab explains it and offers Reload.
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_view_process_did_terminate(&self, web_view: &WKWebView) {
            crate::services::crash_journal::note(format!(
                "web content process terminated: {}",
                crate::services::crash_journal::site_of_url(unsafe { web_view.URL() }.as_deref(), self.is_private())
            ));
            self.page_process_ended(web_view);
        }

        /// The main frame finished loading: the visit is recorded and the
        /// page is looked at (password field, site icon, reader, Boosts).
        #[unsafe(method(webView:didFinishNavigation:))]
        fn web_view_did_finish_navigation(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            crate::services::crash_journal::note(format!(
                "navigation finished: {} (main frame)",
                crate::services::crash_journal::site_of_url(unsafe { web_view.URL() }.as_deref(), self.is_private())
            ));
            self.record_visit(web_view);
            self.check_insecure_password_field(web_view);
            self.load_site_icon(web_view);
            self.check_readable(web_view);
            self.restyle_page(web_view);
            self.report_tab_changed(web_view);
            self.schedule_refresh();
        }
    }

    unsafe impl WKUIDelegate for BrowserWindowController {
        /// Links with `target="_blank"` and `window.open` from a click open
        /// as a new tab next to the opener; a site set to "ask" about
        /// pop-up windows is asked first (`open_requested_window`).
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn web_view_create_web_view(
            &self,
            web_view: &WKWebView,
            configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            self.open_requested_window(web_view, configuration, action)
        }

        /// A page asks for the camera and/or microphone.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn web_view_media_permission(
            &self,
            _web_view: &WKWebView,
            origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            kind: WKMediaCaptureType,
            decision_handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            self.decide_media_permission(origin, kind, decision_handler.copy());
        }

        /// A page asks for the location (WebKit's public delegate, macOS 27).
        /// Refused unless the user allowed asking in Settings.
        #[unsafe(method(webView:requestGeolocationPermissionForOrigin:initiatedByFrame:decisionHandler:))]
        fn web_view_location_permission(
            &self,
            _web_view: &WKWebView,
            origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            decision_handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            self.decide_location_permission(origin, decision_handler.copy());
        }

        /// `<input type="file">`: lets the user pick files to upload.
        /// Without this WebKit on macOS behaves as if Cancel was pressed.
        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn web_view_open_panel(
            &self,
            _web_view: &WKWebView,
            parameters: &WKOpenPanelParameters,
            _frame: &WKFrameInfo,
            completion_handler: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>,
        ) {
            self.choose_files_for_upload(parameters, completion_handler.copy());
        }

        /// `alert()` from a page.
        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn web_view_alert(&self, _web_view: &WKWebView, message: &NSString, frame: &WKFrameInfo, completion: &DynBlock<dyn Fn()>) {
            match self.ivars().window.get() {
                Some(window) => page_dialogs::show_alert(window, frame, message, completion.copy(), self.mtm()),
                None => completion.call(()),
            }
        }

        /// `confirm()` from a page.
        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn web_view_confirm(&self, _web_view: &WKWebView, message: &NSString, frame: &WKFrameInfo, completion: &DynBlock<dyn Fn(Bool)>) {
            match self.ivars().window.get() {
                Some(window) => page_dialogs::show_confirm(window, frame, message, completion.copy(), self.mtm()),
                None => completion.call((Bool::NO,)),
            }
        }

        /// `prompt()` from a page.
        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn web_view_prompt(
            &self,
            _web_view: &WKWebView,
            prompt: &NSString,
            default_text: Option<&NSString>,
            frame: &WKFrameInfo,
            completion: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            match self.ivars().window.get() {
                Some(window) => {
                    page_dialogs::show_prompt(window, frame, prompt, default_text, completion.copy(), self.mtm())
                }
                None => completion.call((std::ptr::null_mut(),)),
            }
        }

        /// Page script called `window.close()`.
        #[unsafe(method(webViewDidClose:))]
        fn web_view_did_close(&self, web_view: &WKWebView) {
            let index = self.ivars().tabs.borrow().position(|tab| ptr::eq(&**tab, web_view));
            if let Some(index) = index {
                self.close_tab_at(index);
            }
        }
    }

    impl BrowserWindowController {
        /// Key-value observation callback for `OBSERVED_KEY_PATHS`.
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            key_path: Option<&NSString>,
            object: Option<&AnyObject>,
            _change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _context: *mut c_void,
        ) {
            let key_path = key_path.map(|key_path| key_path.to_string()).unwrap_or_default();
            if key_path == "estimatedProgress" || key_path == "loading" {
                // Many times a second while pages load; only the selected
                // tab's bar and buttons show it (see `progress_changed`).
                if let Some(web_view) = object.and_then(|object| object.downcast_ref::<WKWebView>()) {
                    self.progress_changed(web_view);
                }
                return;
            }
            let web_view = object.and_then(|object| object.downcast_ref::<WKWebView>());
            let is_title = key_path == "title";
            if let (true, Some(web_view)) = (is_title, web_view) {
                self.record_title(web_view);
            }
            // Tabs waiting in another workspace are not on screen; their
            // changes show when that workspace is shown again.
            let is_listed = web_view.is_none_or(|web_view| self.index_of_web_view(web_view).is_some());
            if !is_listed {
                return;
            }
            // A background tab's new title can wait a moment: a page
            // that keeps changing its title then costs a few refreshes
            // a second, not one per change (ADR 0035, F17). The shown
            // tab's title is also the window's and shows at once.
            let in_background = web_view.is_some_and(|web_view| !self.is_selected_web_view(web_view));
            if is_title && in_background {
                self.schedule_refresh_soon();
            } else {
                self.schedule_refresh();
            }
        }

        /// Runs the refresh queued by `schedule_refresh` or
        /// `schedule_refresh_soon`.
        #[unsafe(method(performScheduledRefresh))]
        fn perform_scheduled_refresh(&self) {
            self.ivars().refresh_scheduled.set(false);
            if self.ivars().later_refresh_scheduled.replace(false) {
                // This refresh does the later one's work too.
                unsafe {
                    let none: Option<&AnyObject> = None;
                    let _: () = msg_send![
                        objc2::class!(NSObject),
                        cancelPreviousPerformRequestsWithTarget: self,
                        selector: sel!(performScheduledRefresh),
                        object: none
                    ];
                }
            }
            self.refresh_now();
            if self.ivars().navigation_alignment_due.replace(false) {
                self.align_navigation_row();
            }
        }

        /// Enter in the address field.
        #[unsafe(method(navigateFromAddressField:))]
        fn navigate_from_address_field(&self, sender: &NSTextField) {
            let typed = sender.stringValue().to_string();
            if let Some(url) = address_input::resolve(&typed, &self.search_engines()) {
                self.open_from_address_field(&url);
            }
        }

        /// A click on the page dimmed behind the floating address bar
        /// closes the bar, as Esc does (decision 50).
        #[unsafe(method(dismissAddressPalette:))]
        fn dismiss_address_palette(&self, _sender: Option<&AnyObject>) {
            self.hide_suggestions();
            self.give_page_focus();
        }

        /// A row of the suggestion list was clicked; its tag is the index.
        #[unsafe(method(pickSuggestion:))]
        fn pick_suggestion(&self, sender: &NSButton) {
            let item = usize::try_from(sender.tag()).ok().and_then(|index| {
                self.ivars().suggestions.borrow().as_ref()?.item(index).cloned()
            });
            if let Some(item) = item {
                self.choose_suggestion(&item);
            }
        }

        /// A bookmark row in the sidebar: opens the bookmark, or shows a
        /// folder's contents as a menu under the row.
        #[unsafe(method(openSidebarBookmark:))]
        fn open_sidebar_bookmark(&self, sender: &NSButton) {
            self.open_sidebar_bookmark_node(sender);
        }

        /// File > Open Location (⌘L).
        #[unsafe(method(focusAddressField:))]
        fn focus_address_field(&self, _sender: Option<&AnyObject>) {
            self.focus_address();
        }

        /// File > New Tab (⌘T) and the toolbar / sidebar buttons.
        #[unsafe(method(newTab:))]
        fn new_tab(&self, _sender: Option<&AnyObject>) {
            self.open_new_tab(None);
        }

        /// File > Close Tab (⌘W). A pinned tab is kept and the first
        /// unpinned tab is shown instead (Safari's behaviour; ADR 0010).
        #[unsafe(method(closeTab:))]
        fn close_tab(&self, _sender: Option<&AnyObject>) {
            let shortcut = self.ivars().tabs.borrow().close_shortcut();
            match shortcut {
                Some(CloseShortcut::Close(index)) => self.close_tab_at(index),
                Some(CloseShortcut::Select(index)) => {
                    self.ivars().tabs.borrow_mut().select(index);
                    self.show_selected_tab();
                }
                Some(CloseShortcut::Stay) | None => {}
            }
        }

        /// Close Tab in a tab's context menu; closes pinned tabs too. The
        /// tag is the tab index.
        #[unsafe(method(closeTabFromMenu:))]
        fn close_tab_from_menu(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.close_tab_at(index);
            }
        }

        /// Pin Tab / Unpin Tab in a tab's context menu (tag: tab index).
        #[unsafe(method(togglePinFromTab:))]
        fn toggle_pin_from_tab(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.toggle_pinned(index);
            }
        }

        /// The speaker on a tab, or Mute Tab / Unmute Tab in its context
        /// menu. Both carry the tab index in their tag.
        #[unsafe(method(toggleMuteFromTab:))]
        fn toggle_mute_from_tab(&self, sender: &AnyObject) {
            let tag: isize = unsafe { msg_send![sender, tag] };
            if let Ok(index) = usize::try_from(tag) {
                self.toggle_muted(index);
            }
        }

        /// The camera and microphone indicator on a tab: stops what the
        /// tab's page holds. The tag is the tab index.
        #[unsafe(method(stopCaptureFromTab:))]
        fn stop_capture_from_tab(&self, sender: &AnyObject) {
            let tag: isize = unsafe { msg_send![sender, tag] };
            if let Ok(index) = usize::try_from(tag) {
                self.stop_capture_at(index, None);
            }
        }

        /// Stop Camera in a tab's context menu (tag: tab index).
        #[unsafe(method(stopCameraFromTab:))]
        fn stop_camera_from_tab(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.stop_capture_at(index, Some(&[crate::model::media_capture::Device::Camera]));
            }
        }

        /// Stop Microphone in a tab's context menu (tag: tab index).
        #[unsafe(method(stopMicrophoneFromTab:))]
        fn stop_microphone_from_tab(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.stop_capture_at(index, Some(&[crate::model::media_capture::Device::Microphone]));
            }
        }

        /// The camera and microphone indicator in the address field.
        #[unsafe(method(stopCaptureOfSelectedTab:))]
        fn stop_capture_of_selected_tab_action(&self, _sender: Option<&AnyObject>) {
            self.stop_capture_of_selected_tab();
        }

        /// Window > Pin Tab / Unpin Tab, for the selected tab.
        #[unsafe(method(togglePinSelectedTab:))]
        fn toggle_pin_selected_tab(&self, _sender: Option<&AnyObject>) {
            let selected = self.ivars().tabs.borrow().selected_index();
            if let Some(index) = selected {
                self.toggle_pinned(index);
            }
        }

        /// Window > Mute Tab / Unmute Tab, for the selected tab.
        #[unsafe(method(toggleMuteSelectedTab:))]
        fn toggle_mute_selected_tab(&self, _sender: Option<&AnyObject>) {
            let selected = self.ivars().tabs.borrow().selected_index();
            if let Some(index) = selected {
                self.toggle_muted(index);
            }
        }

        /// A tab pill was clicked; its tag is the tab index.
        #[unsafe(method(selectTabFromButton:))]
        fn select_tab_from_button(&self, sender: &NSButton) {
            // A plain click ends a ⌘/⇧-click selection.
            self.clear_multi_selection();
            let selected = usize::try_from(sender.tag())
                .is_ok_and(|index| self.ivars().tabs.borrow_mut().select(index));
            if selected {
                self.show_selected_tab();
            }
        }

        /// File > Reopen Closed Tab (⇧⌘T).
        #[unsafe(method(reopenClosedTab:))]
        fn reopen_closed_tab(&self, _sender: Option<&AnyObject>) {
            if let Some(address) = Self::pop_closed_tab() {
                self.open_new_tab(Some(&address));
                // The floating address bar of the tab being left (an empty
                // new tab keeps it open for typing) must not stay over the
                // page that comes back: the page takes the keyboard, which
                // ends the editing and puts the bar away.
                self.give_page_focus();
            }
        }

        /// The pointer entered a tab's row (`tab_preview`).
        #[unsafe(method(tabHoverBegan:))]
        fn tab_hover_began_action(&self, row: &tab_views::TabRow) {
            self.tab_hover_began(row.ivars().tab_index);
        }

        /// The pointer left a tab's row.
        #[unsafe(method(tabHoverEnded:))]
        fn tab_hover_ended_action(&self, row: &tab_views::TabRow) {
            self.tab_hover_ended(row.ivars().tab_index);
        }

        /// A dragged tab was let go outside this window, at a point in
        /// screen coordinates (`tab_moving`).
        #[unsafe(method(tabDroppedOutsideFrom:at:))]
        fn tab_dropped_outside_action(&self, index: isize, screen_point: NSPoint) {
            if let Ok(index) = usize::try_from(index) {
                self.tab_dropped_outside(index, screen_point);
            }
        }

        /// Window > Move Tab to New Window: the shown tab.
        #[unsafe(method(moveTabToNewWindow:))]
        fn move_tab_to_new_window_action(&self, _sender: Option<&AnyObject>) {
            let selected = self.ivars().tabs.borrow().selected_index();
            if let Some(index) = selected {
                self.move_tab_to_new_window(index, None);
            }
        }

        /// A tab's menu > Move to New Window; the tag is the tab index.
        #[unsafe(method(moveTabToNewWindowFromMenu:))]
        fn move_tab_to_new_window_from_menu(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.move_tab_to_new_window(index, None);
            }
        }

        /// A tab title was dragged from position `from` to `to`.
        #[unsafe(method(moveTabFrom:to:))]
        fn move_tab_from_to(&self, from: isize, to: isize) {
            if let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) {
                self.move_tab_and_report(from, to);
                self.schedule_refresh();
            }
        }

        /// Window > Tab 1…8 (⌘1…⌘8) and last tab (⌘9); the tag is the number.
        #[unsafe(method(selectTabByNumber:))]
        fn select_tab_by_number(&self, sender: &NSMenuItem) {
            let index = usize::try_from(sender.tag())
                .ok()
                .and_then(|number| self.ivars().tabs.borrow().index_for_shortcut(number));
            if let Some(index) = index {
                self.ivars().tabs.borrow_mut().select(index);
                self.show_selected_tab();
            }
        }

        /// A tab pill's close button was clicked; its tag is the tab index.
        #[unsafe(method(closeTabFromButton:))]
        fn close_tab_from_button(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.close_tab_at(index);
            }
        }

        /// View > Click with the Keyboard (⌃⌥F): link hints.
        #[unsafe(method(showLinkHints:))]
        fn show_link_hints_action(&self, _sender: Option<&AnyObject>) {
            self.show_link_hints();
        }

        /// Window > Move Focus to Next Area (F6).
        #[unsafe(method(focusNextArea:))]
        fn focus_next_area(&self, _sender: Option<&AnyObject>) {
            self.move_focus_between_areas(false);
        }

        /// Window > Move Focus to Previous Area (⇧F6).
        #[unsafe(method(focusPreviousArea:))]
        fn focus_previous_area(&self, _sender: Option<&AnyObject>) {
            self.move_focus_between_areas(true);
        }

        /// The sidebar's "Clear" and Window > Clear Tabs.
        #[unsafe(method(clearWorkspaceTabs:))]
        fn clear_workspace_tabs_action(&self, _sender: Option<&AnyObject>) {
            self.clear_workspace_tabs();
        }

        /// File > Close Other Tabs (⌥⌘W).
        #[unsafe(method(closeOtherTabs:))]
        fn close_other_tabs_action(&self, _sender: Option<&AnyObject>) {
            self.close_other_tabs();
        }

        /// Window > Move Tab Left (⌃⇧⇞).
        #[unsafe(method(moveTabLeft:))]
        fn move_tab_left(&self, _sender: Option<&AnyObject>) {
            self.move_selected_tab(-1);
        }

        /// Window > Move Tab Right (⌃⇧⇟).
        #[unsafe(method(moveTabRight:))]
        fn move_tab_right(&self, _sender: Option<&AnyObject>) {
            self.move_selected_tab(1);
        }

        /// Window > Search Tabs… (⇧⌘A).
        #[unsafe(method(searchTabs:))]
        fn search_tabs(&self, _sender: Option<&AnyObject>) {
            self.open_scoped_address_bar(keyboard_commands::TAB_SCOPE);
        }

        /// View > Commands… (⌘K).
        #[unsafe(method(showCommands:))]
        fn show_commands(&self, _sender: Option<&AnyObject>) {
            self.open_scoped_address_bar(keyboard_commands::COMMAND_SCOPE);
        }

        /// Edit > Use Selection for Find (⌘E).
        #[unsafe(method(useSelectionForFind:))]
        fn use_selection_for_find_action(&self, _sender: Option<&AnyObject>) {
            self.use_selection_for_find();
        }

        /// View > Reload From Origin (⌥⌘R).
        #[unsafe(method(reloadFromOrigin:))]
        fn reload_from_origin_action(&self, _sender: Option<&AnyObject>) {
            self.reload_from_origin();
        }

        /// View > Start Page (⇧⌘H).
        #[unsafe(method(goToStartPage:))]
        fn go_to_start_page_action(&self, _sender: Option<&AnyObject>) {
            self.go_to_start_page();
        }

        /// ⌃1…⌃9: a workspace by its place; the item's tag is the number.
        #[unsafe(method(selectWorkspaceByNumber:))]
        fn select_workspace_by_number(&self, sender: &NSMenuItem) {
            if let Ok(number) = usize::try_from(sender.tag()) {
                self.select_workspace_number(number);
            }
        }

        /// View > Split With Previous Tab (⌃⇧=).
        #[unsafe(method(splitWithPreviousTab:))]
        fn split_with_previous_tab_action(&self, _sender: Option<&AnyObject>) {
            self.split_with_previous_tab();
        }

        /// View > Next Pane (⌃⇧]).
        #[unsafe(method(focusNextPane:))]
        fn focus_next_pane(&self, _sender: Option<&AnyObject>) {
            self.focus_neighbour_pane(1);
        }

        /// View > Previous Pane (⌃⇧[).
        #[unsafe(method(focusPreviousPane:))]
        fn focus_previous_pane(&self, _sender: Option<&AnyObject>) {
            self.focus_neighbour_pane(-1);
        }

        /// Window > Show Next Tab (⇧⌘]).
        #[unsafe(method(selectNextTab:))]
        fn select_next_tab(&self, _sender: Option<&AnyObject>) {
            self.ivars().tabs.borrow_mut().select_next();
            self.show_selected_tab();
        }

        /// Window > Show Previous Tab (⇧⌘[).
        #[unsafe(method(selectPreviousTab:))]
        fn select_previous_tab(&self, _sender: Option<&AnyObject>) {
            self.ivars().tabs.borrow_mut().select_previous();
            self.show_selected_tab();
        }

        /// History > Back (⌘[) and the toolbar button.
        #[unsafe(method(goBack:))]
        fn go_back(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.selected_web_view() {
                unsafe { web_view.goBack() };
            }
        }

        /// History > Forward (⌘]) and the toolbar button.
        #[unsafe(method(goForward:))]
        fn go_forward(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.selected_web_view() {
                unsafe { web_view.goForward() };
            }
        }

        /// View > Reload Page (⌘R) and the toolbar button.
        #[unsafe(method(reloadPage:))]
        fn reload_page(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.selected_web_view() {
                self.reload_tab(&web_view);
            }
        }

        /// View > Stop (⌘.) and the toolbar button while a page loads.
        #[unsafe(method(stopLoading:))]
        fn stop_loading(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.selected_web_view() {
                unsafe { web_view.stopLoading() };
            }
        }

        /// Protection menu > Turn Off / Turn On for the selected tab's site.
        /// Reloads the page so the change takes effect at once.
        #[unsafe(method(toggleProtectionForSite:))]
        fn toggle_protection_for_site(&self, _sender: Option<&AnyObject>) {
            let Some(web_view) = self.selected_web_view() else { return };
            let Some(site) = site_of(&web_view) else { return };
            let disable = !settings::is_protection_disabled_for(&site);
            settings::set_protection_disabled_for(&site, disable);
            unsafe { web_view.reload() };
            Self::apply_settings_to_all_windows();
            // The site panel's switch sends this too; its list follows.
            self.refresh_site_panel();
        }

        /// A History or Bookmarks menu item: opens its URL in the current tab.
        #[unsafe(method(openURLFromMenu:))]
        fn open_url_from_menu(&self, sender: &NSMenuItem) {
            if let Some(url) = crate::app::app_delegate::represented_url(sender) {
                self.load_in_selected_tab(&url);
            }
        }

        /// History > Show All History (⌘Y).
        #[unsafe(method(showHistory:))]
        fn show_history(&self, _sender: Option<&AnyObject>) {
            self.show_internal_page(internal_pages::HISTORY_URL);
        }

        /// Bookmarks > Show All Bookmarks (⌥⌘B).
        #[unsafe(method(showBookmarks:))]
        fn show_bookmarks(&self, _sender: Option<&AnyObject>) {
            self.show_internal_page(internal_pages::BOOKMARKS_URL);
        }

        /// Bookmarks > Add Bookmark… (⌘D) for the selected tab's page.
        #[unsafe(method(addBookmark:))]
        fn add_bookmark(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.selected_web_view() {
                self.bookmark_page(&web_view);
            }
        }

        /// An item wong added to a page's context menu (`page_menu`).
        #[unsafe(method(pageMenuCommand:))]
        fn page_menu_command(&self, sender: &NSMenuItem) {
            self.perform_page_menu_command(sender);
        }

        /// View > Show Reader (⇧⌘R) and the toolbar button.
        #[unsafe(method(toggleReader:))]
        fn toggle_reader(&self, _sender: Option<&AnyObject>) {
            self.toggle_reader_for_selected_tab();
        }

        /// "Show Downloads Folder" in the downloads panel and the library.
        #[unsafe(method(showDownloadsFolder:))]
        fn show_downloads_folder(&self, _sender: Option<&AnyObject>) {
            downloads::show_downloads_folder();
        }

        /// "Clear" in the downloads panel: forgets finished downloads.
        #[unsafe(method(clearDownloads:))]
        fn clear_downloads(&self, _sender: Option<&AnyObject>) {
            downloads::clear_finished(self.download_list(), self.mtm());
        }

        /// Shield menu > Turn On Protection, while protection is off.
        #[unsafe(method(turnProtectionOn:))]
        fn turn_protection_on(&self, _sender: Option<&AnyObject>) {
            Self::set_protection_enabled(true);
        }

        /// A button that opens a menu (the shield in the address field):
        /// the menu drops down under the button.
        #[unsafe(method(showButtonMenu:))]
        fn show_button_menu(&self, sender: &NSButton) {
            if let Some(menu) = sender.menu() {
                let below = NSPoint::new(0.0, sender.bounds().size.height + 4.0);
                menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(sender));
            }
        }

        /// View > Show or Hide Sidebar (⇧⌘L), sidebar layout only: hiding
        /// it is compact mode. Its own selector, because NSWindow answers
        /// the standard `toggleSidebar:` itself before the delegate sees it.
        #[unsafe(method(toggleCompactSidebar:))]
        fn toggle_sidebar(&self, _sender: Option<&AnyObject>) {
            let ivars = self.ivars();
            if ivars.layout.get() != TabLayout::Sidebar {
                return;
            }
            // In focus mode the shortcut brings the sidebar over the page.
            if self.is_focus_mode() {
                self.reveal_floating_sidebar();
                return;
            }
            // The icon rail instead of hiding (decision 50), when chosen in
            // Settings, or to get back from the rail.
            let in_rail = ivars.sidebar.get().is_some_and(|sidebar| sidebar.rail.get());
            if in_rail || (ivars.sidebar_shown.get() && settings::sidebar_hides_to_rail()) {
                self.set_rail(!in_rail);
                return;
            }
            ivars.sidebar_shown.set(!ivars.sidebar_shown.get());
            if let (Some(window_layout), Some(window)) = (ivars.window_layout.get(), ivars.window.get()) {
                window_layout.apply(TabLayout::Sidebar, ivars.sidebar_shown.get(), window);
            }
        }

        /// Closes the floating address bar unless the field is being edited
        /// again (see `controlTextDidEndEditing:`).
        #[unsafe(method(closeAddressPaletteIfIdle:))]
        fn close_address_palette_if_idle(&self, _sender: Option<&AnyObject>) {
            let editing = self
                .ivars()
                .address_field
                .get()
                .is_some_and(|field| field.currentEditor().is_some());
            if !editing {
                self.close_address_palette();
            }
        }

        /// Window > New Workspace… and the sidebar's "+": names it, then
        /// shows it in this window.
        #[unsafe(method(newWorkspace:))]
        fn new_workspace(&self, _sender: Option<&AnyObject>) {
            let Some(details) = workspace_dialogs::ask_details(None, self.mtm()) else { return };
            let mut workspaces = settings::workspaces();
            let id = workspaces.add(&details.name, &details.symbol);
            workspaces.set_container(&id, &details.container);
            workspaces.set_color(&id, &details.color);
            settings::set_workspaces(&workspaces);
            Self::workspaces_changed();
            self.switch_workspace(&id);
        }

        /// Window > Edit Workspace… (name and icon of the shown one).
        #[unsafe(method(editWorkspace:))]
        fn edit_workspace(&self, _sender: Option<&AnyObject>) {
            let mut workspaces = settings::workspaces();
            let id = self.workspace_id();
            let Some(current) = workspaces.get(&id).cloned() else { return };
            let Some(details) = workspace_dialogs::ask_details(Some(&current), self.mtm()) else { return };
            workspaces.edit(&id, &details.name, &details.symbol);
            // Tabs already open keep their store; new tabs use this one.
            workspaces.set_container(&id, &details.container);
            workspaces.set_color(&id, &details.color);
            settings::set_workspaces(&workspaces);
            Self::workspaces_changed();
        }

        /// Window > Delete Workspace…: the shown one, after asking; its
        /// tabs close in every window. The last workspace cannot go.
        #[unsafe(method(deleteWorkspace:))]
        fn delete_workspace(&self, _sender: Option<&AnyObject>) {
            let mut workspaces = settings::workspaces();
            let id = self.workspace_id();
            let Some(current) = workspaces.get(&id).cloned() else { return };
            if workspaces.list.len() <= 1 || !workspace_dialogs::confirm_delete(&current, self.mtm()) {
                return;
            }
            let replacement = workspaces.neighbour(&id, -1).to_string();
            workspaces.remove(&id);
            settings::set_workspaces(&workspaces);
            let mut routes = settings::site_routes();
            routes.forget_workspace(&id);
            settings::set_site_routes(&routes);
            let mut live_folders = settings::live_folders();
            live_folders.forget_workspace(&id);
            settings::set_live_folders(&live_folders);
            Self::workspace_deleted(&id, &replacement);
        }

        /// Window > Next Workspace (⌃⌘]).
        #[unsafe(method(nextWorkspace:))]
        fn next_workspace(&self, _sender: Option<&AnyObject>) {
            self.switch_to_neighbour_workspace(1);
        }

        /// Window > Previous Workspace (⌃⌘[).
        #[unsafe(method(previousWorkspace:))]
        fn previous_workspace(&self, _sender: Option<&AnyObject>) {
            self.switch_to_neighbour_workspace(-1);
        }

        /// A workspace button at the bottom of the sidebar; its identifier
        /// is the workspace id.
        #[unsafe(method(switchWorkspaceFromButton:))]
        fn switch_workspace_from_button(&self, sender: &NSButton) {
            if let Some(id) = sender.identifier() {
                self.switch_workspace(&id.to_string());
            }
        }

        /// Tab menu > Move to Workspace > …: the tag is the tab index, the
        /// identifier the workspace id.
        #[unsafe(method(moveTabToWorkspace:))]
        fn move_tab_to_workspace_from_menu(&self, sender: &NSMenuItem) {
            let (Ok(index), Some(id)) = (usize::try_from(sender.tag()), sender.identifier()) else { return };
            if self.multi_selected_indices().contains(&index) {
                self.move_multi_selection(&id.to_string());
            } else {
                self.move_tab_to_workspace(index, &id.to_string());
            }
        }

        /// ⌘-click on a tab's title.
        #[unsafe(method(toggleTabSelectionFromButton:))]
        fn toggle_tab_selection_from_button(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.toggle_in_selection(index);
            }
        }

        /// ⇧-click on a tab's title.
        #[unsafe(method(extendTabSelectionFromButton:))]
        fn extend_tab_selection_from_button(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.extend_selection(index);
            }
        }

        /// Tab menu > Add to Folder > New Folder… (or New Folder with N
        /// Tabs); the tag is the tab index.
        #[unsafe(method(newFolderFromTab:))]
        fn new_folder_from_tab_menu(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.new_folder_from_tab(index);
            }
        }

        /// Tab menu > Add to Folder > (folder): the identifier is its id.
        #[unsafe(method(addTabToFolder:))]
        fn add_tab_to_folder_menu(&self, sender: &NSMenuItem) {
            if let (Ok(index), Some(id)) = (usize::try_from(sender.tag()), sender.identifier()) {
                self.add_tab_to_folder(index, &id.to_string());
            }
        }

        /// Tab menu > Remove from Folder; the tag is the tab index.
        #[unsafe(method(removeTabFromFolder:))]
        fn remove_tab_from_folder_menu(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.remove_tab_from_folder(index);
            }
        }

        /// A folder's header was clicked; its identifier is the folder id.
        #[unsafe(method(toggleFolderFromHeader:))]
        fn toggle_folder_from_header(&self, sender: &NSButton) {
            if let Some(id) = sender.identifier() {
                self.toggle_folder(&id.to_string());
            }
        }

        /// Folder menu > Rename Folder…; the identifier is the folder id.
        #[unsafe(method(renameFolderFromMenu:))]
        fn rename_folder_from_menu(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.rename_folder(&id.to_string());
            }
        }

        /// Folder menu > Remove Folder; the identifier is the folder id.
        #[unsafe(method(removeFolderFromMenu:))]
        fn remove_folder_from_menu(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.remove_folder(&id.to_string());
            }
        }

        /// Folder menu > Close Tabs in Folder; the identifier is the
        /// folder id.
        #[unsafe(method(closeFolderTabsFromMenu:))]
        fn close_folder_tabs_from_menu(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.close_folder_tabs(&id.to_string());
            }
        }

        /// Window > Export Workspace….
        #[unsafe(method(exportWorkspace:))]
        fn export_workspace_action(&self, _sender: Option<&AnyObject>) {
            self.export_workspace();
        }

        /// A folder's Export Folder…; the identifier is the folder id.
        #[unsafe(method(exportFolderFromMenu:))]
        fn export_folder_action(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.export_folder(&id.to_string());
            }
        }

        /// View > Export Split View….
        #[unsafe(method(exportSplitView:))]
        fn export_split_view_action(&self, _sender: Option<&AnyObject>) {
            self.export_split_view();
        }

        /// The Boost editor's Export….
        #[unsafe(method(exportBoost:))]
        fn export_boost_action(&self, _sender: Option<&AnyObject>) {
            self.export_boost();
        }

        /// File > Import….
        #[unsafe(method(importShared:))]
        fn import_shared_action(&self, _sender: Option<&AnyObject>) {
            self.import_shared();
        }

        /// View > Site Information… and the shield menu's Site Settings….
        #[unsafe(method(showSiteInformation:))]
        fn show_site_information(&self, _sender: Option<&AnyObject>) {
            self.show_site_panel();
        }

        /// "Show Certificate…" in the site information panel.
        #[unsafe(method(showCertificate:))]
        fn show_certificate(&self, _sender: Option<&AnyObject>) {
            self.show_certificate_panel();
        }

        /// A certificate of the chain in the certificate panel; the
        /// row's tag is its place in the chain.
        #[unsafe(method(selectCertificate:))]
        fn select_certificate_action(&self, sender: &NSButton) {
            if let Ok(position) = usize::try_from(sender.tag()) {
                self.select_certificate(position);
            }
        }

        /// The value of a per-site setting in the site information
        /// panel: opens the menu of its choices.
        #[unsafe(method(showSiteSettingMenu:))]
        fn show_site_setting_menu_action(&self, sender: &NSButton) {
            self.show_site_setting_menu(sender);
        }

        /// An item of that menu; its identifier names setting and choice.
        #[unsafe(method(siteSettingChosen:))]
        fn site_setting_chosen_action(&self, sender: &NSMenuItem) {
            if let Some(identifier) = sender.identifier() {
                self.site_setting_chosen(&identifier.to_string());
            }
        }

        /// The site information panel's JavaScript switch.
        #[unsafe(method(toggleSiteJavaScript:))]
        fn toggle_site_javascript_action(&self, sender: &NSButton) {
            self.toggle_site_javascript(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// Forget next to a remembered answer; the identifier names it.
        #[unsafe(method(forgetSiteAnswer:))]
        fn forget_site_answer_action(&self, sender: &NSButton) {
            if let Some(code) = sender.identifier() {
                self.forget_site_answer(&code.to_string());
            }
        }

        /// The site information panel's reset of the site's zoom.
        #[unsafe(method(resetSiteZoom:))]
        fn reset_site_zoom_action(&self, _sender: Option<&AnyObject>) {
            self.reset_site_zoom();
        }

        /// The site information panel's removal of the site's data.
        #[unsafe(method(removeSiteData:))]
        fn remove_site_data_action(&self, _sender: Option<&AnyObject>) {
            self.remove_site_data();
        }

        /// View > Show Library (⌥⌘L) and the footer's library button.
        #[unsafe(method(toggleLibrary:))]
        fn toggle_library_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_library();
        }

        /// A segment of the library's picker; its tag is its position.
        #[unsafe(method(librarySectionChanged:))]
        fn library_section_changed_action(&self, sender: &NSButton) {
            if let Ok(position) = usize::try_from(sender.tag()) {
                self.library_section_changed(position);
            }
        }

        /// The library's history search field changed.
        #[unsafe(method(librarySearchChanged:))]
        fn library_search_changed_action(&self, _sender: Option<&AnyObject>) {
            self.refresh_library();
        }

        /// A history or bookmark row; its identifier is the address.
        #[unsafe(method(openLibraryPage:))]
        fn open_library_page_action(&self, sender: &NSButton) {
            if let Some(address) = sender.identifier() {
                self.open_library_page(&address.to_string());
            }
        }

        /// A finished download row; its tag is the download's index.
        #[unsafe(method(revealLibraryDownload:))]
        fn reveal_library_download_action(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                downloads::reveal(index, self.mtm());
            }
        }

        /// Window > Workspace Theme….
        #[unsafe(method(editWorkspaceTheme:))]
        fn edit_workspace_theme(&self, _sender: Option<&AnyObject>) {
            self.show_theme_panel();
        }

        /// A ready-made gradient in the theme panel; the tag is its index.
        #[unsafe(method(themePresetChosen:))]
        fn theme_preset_chosen_action(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.theme_preset_chosen(index);
            }
        }

        /// The theme panel's colour count, a colour well or its strength.
        #[unsafe(method(themeControlsChanged:))]
        fn theme_controls_changed_action(&self, _sender: Option<&AnyObject>) {
            self.theme_controls_changed();
        }

        /// The theme panel's No Theme.
        #[unsafe(method(clearWorkspaceTheme:))]
        fn clear_workspace_theme_action(&self, _sender: Option<&AnyObject>) {
            self.clear_theme();
        }

        /// Tab menu > Add to Essentials / Remove from Essentials.
        #[unsafe(method(toggleEssentialFromTab:))]
        fn toggle_essential_from_tab(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.toggle_essential(index);
            }
        }

        /// Tab menu > Back to Pinned Page.
        #[unsafe(method(goToPinnedHome:))]
        fn go_to_pinned_home(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.go_home(index);
            }
        }

        /// View > Zap Elements….
        #[unsafe(method(zapElements:))]
        fn zap_elements_action(&self, _sender: Option<&AnyObject>) {
            self.start_zapping();
        }

        /// View > Show Hidden Elements.
        #[unsafe(method(showZappedElements:))]
        fn show_zapped_elements_action(&self, _sender: Option<&AnyObject>) {
            self.clear_zaps();
        }

        /// View > Boost Site….
        #[unsafe(method(boostSite:))]
        fn boost_site_action(&self, _sender: Option<&AnyObject>) {
            self.show_boost_editor();
        }

        /// The Boost editor's font menu.
        #[unsafe(method(boostFontChanged:))]
        fn boost_font_changed_action(&self, sender: &objc2_app_kit::NSPopUpButton) {
            self.boost_font_changed(sender.indexOfSelectedItem());
        }

        /// A Boost slider; its tag says which adjustment.
        #[unsafe(method(boostSliderChanged:))]
        fn boost_slider_changed_action(&self, sender: &objc2_app_kit::NSSlider) {
            self.boost_slider_changed(sender.tag(), sender.doubleValue().round() as i32);
        }

        /// The Boost editor's Invert switch.
        #[unsafe(method(boostInvertToggled:))]
        fn boost_invert_toggled_action(&self, sender: &NSButton) {
            self.boost_invert_toggled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// The Boost editor's own style sheet field.
        #[unsafe(method(boostCssChanged:))]
        fn boost_css_changed_action(&self, sender: &NSTextField) {
            self.boost_css_changed(sender.stringValue().to_string());
        }

        /// The Boost editor's Reset.
        #[unsafe(method(resetBoost:))]
        fn reset_boost_action(&self, _sender: Option<&AnyObject>) {
            self.reset_boost();
        }

        /// A click beside the open panel (`floating_panel`).
        #[unsafe(method(dismissPanel:))]
        fn dismiss_panel_action(&self, _sender: Option<&AnyObject>) {
            self.dismiss_panel();
        }

        /// The downloads button of the sidebar and of the toolbar.
        #[unsafe(method(showDownloads:))]
        fn show_downloads_action(&self, _sender: Option<&AnyObject>) {
            self.show_downloads_panel();
        }

        /// A download's stop button in the downloads panel and the
        /// library; its tag is the download's index.
        #[unsafe(method(cancelDownloadFromRow:))]
        fn cancel_download_from_row_action(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                downloads::cancel(index, self.mtm());
            }
        }

        /// A running download's pause button; its tag is the download's
        /// index.
        #[unsafe(method(pauseDownloadFromRow:))]
        fn pause_download_from_row_action(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                downloads::pause(index, self.mtm());
            }
        }

        /// A paused download's resume button; its tag is the download's
        /// index. The download goes on in the web view it started in;
        /// when that tab is closed, in this window's shown tab.
        #[unsafe(method(resumeDownloadFromRow:))]
        fn resume_download_from_row_action(&self, sender: &NSButton) {
            if let (Ok(index), Some(web_view)) = (usize::try_from(sender.tag()), self.selected_web_view()) {
                downloads::resume(index, &web_view, self.mtm());
            }
        }

        /// Window > New Live Folder….
        #[unsafe(method(newLiveFolder:))]
        fn new_live_folder_action(&self, _sender: Option<&AnyObject>) {
            self.new_live_folder();
        }

        /// A live folder's header; its identifier is the folder id.
        #[unsafe(method(toggleLiveFolder:))]
        fn toggle_live_folder_action(&self, sender: &NSButton) {
            if let Some(id) = sender.identifier() {
                self.toggle_live_folder(&id.to_string());
            }
        }

        /// A live folder's menu > Refresh; the identifier is its id.
        #[unsafe(method(refreshLiveFolder:))]
        fn refresh_live_folder_action(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.refresh_live_folder(&id.to_string());
            }
        }

        /// A live folder's menu > Rename…; the identifier is its id.
        #[unsafe(method(renameLiveFolder:))]
        fn rename_live_folder_action(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.rename_live_folder(&id.to_string());
            }
        }

        /// A live folder's menu > Remove; the identifier is its id.
        #[unsafe(method(removeLiveFolder:))]
        fn remove_live_folder_action(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.remove_live_folder(&id.to_string());
            }
        }

        /// A live folder's entry: identifier the folder id, tag the entry.
        #[unsafe(method(openLiveFolderEntry:))]
        fn open_live_folder_entry_action(&self, sender: &NSButton) {
            if let (Some(id), Ok(index)) = (sender.identifier(), usize::try_from(sender.tag())) {
                self.open_live_folder_entry(&id.to_string(), index);
            }
        }

        /// Tab menu > Split N Tabs.
        #[unsafe(method(splitSelectedTabs:))]
        fn split_selected_tabs(&self, _sender: Option<&AnyObject>) {
            self.split_multi_selection();
        }

        /// Tab menu > Close N Tabs.
        #[unsafe(method(closeSelectedTabs:))]
        fn close_selected_tabs(&self, _sender: Option<&AnyObject>) {
            self.close_multi_selection();
        }

        /// A tab is being dragged; the point is in window coordinates.
        /// Returns whether it is over the page (a drop there splits).
        #[unsafe(method(tabDragMovedTo:))]
        fn tab_drag_moved_to(&self, point: NSPoint) -> bool {
            self.tab_drag_moved(point)
        }

        /// The drag of a tab ended, wherever it was let go.
        #[unsafe(method(tabDragFinished))]
        fn tab_drag_finished_action(&self) {
            self.tab_drag_finished();
        }

        /// A dragged tab was dropped on the page; its tag is the tab index.
        #[unsafe(method(splitTabFromDrag:))]
        fn split_tab_from_drag(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.open_in_split_view(index);
            }
        }

        /// Double-click on a tab's title: rename it in place.
        #[unsafe(method(renameTabFromButton:))]
        fn rename_tab_from_button(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.start_renaming(index, sender);
            }
        }

        /// Tab menu > Rename Tab; the tag is the tab index.
        #[unsafe(method(renameTabFromMenu:))]
        fn rename_tab_from_menu(&self, sender: &NSMenuItem) {
            let Ok(index) = usize::try_from(sender.tag()) else { return };
            if let Some(button) = self.tab_title_button(index) {
                self.start_renaming(index, &button);
            }
        }

        /// The rename field's action (Enter, or leaving it).
        #[unsafe(method(finishTabRename:))]
        fn finish_tab_rename(&self, _sender: Option<&AnyObject>) {
            self.finish_renaming(true);
        }

        /// Glance: the dimmed area or the Close button.
        #[unsafe(method(closeGlance:))]
        fn close_glance_action(&self, _sender: Option<&AnyObject>) {
            self.close_glance();
        }

        /// Glance: Open as Tab.
        #[unsafe(method(expandGlance:))]
        fn expand_glance_action(&self, _sender: Option<&AnyObject>) {
            self.expand_glance();
        }

        /// Glance: Open in Split View.
        #[unsafe(method(splitGlance:))]
        fn split_glance_action(&self, _sender: Option<&AnyObject>) {
            self.split_glance();
        }

        /// Media card: play or pause the tab playing in the background.
        #[unsafe(method(toggleMediaFromCard:))]
        fn toggle_media_from_card_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_media_from_card();
        }

        /// Media card ×: pause and hide the card.
        #[unsafe(method(closeMediaCard:))]
        fn close_media_card_action(&self, _sender: Option<&AnyObject>) {
            self.close_media_card();
        }

        /// Media card title: show the tab.
        #[unsafe(method(showMediaTab:))]
        fn show_media_tab_action(&self, _sender: Option<&AnyObject>) {
            self.show_media_tab();
        }

        /// Tab menu > Always Open This Site In > …: the tag is the tab
        /// index, the identifier the workspace id (empty: any workspace).
        #[unsafe(method(routeSiteFromMenu:))]
        fn route_site_from_menu(&self, sender: &NSMenuItem) {
            let Ok(index) = usize::try_from(sender.tag()) else { return };
            let workspace = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            let Some(web_view) = self.ivars().tabs.borrow().get(index).cloned() else { return };
            let Some(host) = self.page_url(&web_view).and_then(|url| url.host()) else { return };
            let mut routes = settings::site_routes();
            if workspace.is_empty() {
                routes.remove(&crate::model::site_routes::route_domain(&host.to_string()));
            } else {
                routes.set(&host.to_string(), &workspace);
            }
            settings::set_site_routes(&routes);
            Self::workspaces_changed();
        }

        /// Tab menu > Put Tab to Sleep; the tag is the tab index.
        #[unsafe(method(sleepTabFromMenu:))]
        fn sleep_tab_from_menu(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.sleep_tab_now(index);
            }
        }

        /// Tab menu > Open in Split View; the tag is the tab index.
        #[unsafe(method(openTabInSplitView:))]
        fn open_tab_in_split_view(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.open_in_split_view(index);
            }
        }

        /// View > Close Split View.
        #[unsafe(method(closeSplitView:))]
        fn close_split_view_action(&self, _sender: Option<&AnyObject>) {
            self.close_split_view();
        }

        /// Compact mode: the pointer reached the window's left edge.
        #[unsafe(method(revealCompactSidebar:))]
        fn reveal_compact_sidebar(&self, _sender: Option<&AnyObject>) {
            // In focus mode the pointer has to rest there first.
            self.edge_reached();
        }

        /// Focus mode: the wait at the left edge is over.
        #[unsafe(method(revealSidebarIfResting:))]
        fn reveal_sidebar_if_resting(&self, _sender: Option<&AnyObject>) {
            self.reveal_if_resting();
        }

        /// View > Focus Mode (⇧⌘F).
        #[unsafe(method(toggleFocusMode:))]
        fn toggle_focus_mode_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_focus_mode();
        }

        /// Compact mode: the pointer left the edge strip. The sidebar slid
        /// in under a resting pointer, so AppKit never reported the pointer
        /// entering it and would not report it leaving; check shortly after
        /// (once the slide is done) whether it is still over the sidebar.
        #[unsafe(method(compactEdgeExited:))]
        fn compact_edge_exited(&self, _sender: Option<&AnyObject>) {
            self.edge_left();
            let none: Option<&AnyObject> = None;
            unsafe {
                let _: () = msg_send![
                    self,
                    performSelector: sel!(concealCompactSidebarIfAway:),
                    withObject: none,
                    afterDelay: 0.35f64
                ];
            }
        }

        /// Compact mode: shortly after the pointer left the edge strip.
        #[unsafe(method(concealCompactSidebarIfAway:))]
        fn conceal_compact_sidebar_if_away(&self, _sender: Option<&AnyObject>) {
            self.conceal_floating_sidebar_when_idle();
        }

        /// Compact mode: the pointer entered the floating sidebar. The
        /// hover area reports entering too; only leaving matters.
        #[unsafe(method(compactSidebarEntered:))]
        fn compact_sidebar_entered(&self, _sender: Option<&AnyObject>) {}

        /// Compact mode: the pointer left the floating sidebar.
        #[unsafe(method(compactSidebarExited:))]
        fn compact_sidebar_exited(&self, _sender: Option<&AnyObject>) {
            self.conceal_floating_sidebar_when_idle();
        }

        /// A web extension's toolbar button; its identifier is the extension id.
        #[unsafe(method(extensionActionClicked:))]
        fn extension_action_clicked(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            let name = extensions::loaded().into_iter().find(|extension| extension.id == id).map_or_else(|| id.clone(), |extension| extension.name);
            crate::services::crash_journal::note(format!("extension action clicked: {name}"));
            if let Some(web_view) = self.selected_web_view() {
                extensions::perform_action(&id, &web_view, self);
            }
        }

        /// File > Print… (⌘P).
        #[unsafe(method(printPage:))]
        fn print_page(&self, _sender: Option<&AnyObject>) {
            if let (Some(window), Some(web_view)) = (self.ivars().window.get(), self.selected_web_view()) {
                printing::print_page(&web_view, window);
            }
        }

        /// File > Save Screenshot… (⇧⌘S): the visible part of the page.
        #[unsafe(method(saveScreenshot:))]
        fn save_screenshot(&self, _sender: Option<&AnyObject>) {
            if let (Some(window), Some(web_view)) = (self.ivars().window.get(), self.selected_web_view()) {
                printing::save_screenshot(&web_view, window, &tab_title(&web_view), false, self.mtm());
            }
        }

        /// File > Save Screenshot of Whole Page….
        #[unsafe(method(saveWholePageScreenshot:))]
        fn save_whole_page_screenshot(&self, _sender: Option<&AnyObject>) {
            if let (Some(window), Some(web_view)) = (self.ivars().window.get(), self.selected_web_view()) {
                printing::save_screenshot(&web_view, window, &tab_title(&web_view), true, self.mtm());
            }
        }

        /// Edit > Copy Address (⇧⌘C).
        #[unsafe(method(copyPageAddress:))]
        fn copy_page_address(&self, _sender: Option<&AnyObject>) {
            if let Some(url) = self.selected_web_view().and_then(|web_view| web_page_url(&web_view)) {
                copy_to_clipboard(&url);
            }
        }

        /// Edit > Copy Address as Markdown (⌥⇧⌘C): `[title](address)`.
        #[unsafe(method(copyPageAddressAsMarkdown:))]
        fn copy_page_address_as_markdown(&self, _sender: Option<&AnyObject>) {
            let Some(web_view) = self.selected_web_view() else { return };
            if let Some(url) = web_page_url(&web_view) {
                copy_to_clipboard(&crate::model::share_text::markdown_link(&tab_title(&web_view), &url));
            }
        }

        /// View > View Page Source (⌥⌘U): the selected tab's page as
        /// text, in a new tab (`developer_tools`).
        #[unsafe(method(viewPageSource:))]
        fn view_page_source_action(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.selected_web_view() {
                self.view_page_source(&web_view);
            }
        }

        /// File > Share…: the macOS share picker for the selected tab's
        /// page (`page_sharing`).
        #[unsafe(method(sharePage:))]
        fn share_page(&self, _sender: Option<&AnyObject>) {
            self.share_selected_page();
        }

        /// File > Export as PDF….
        #[unsafe(method(exportPDF:))]
        fn export_pdf(&self, _sender: Option<&AnyObject>) {
            if let (Some(window), Some(web_view)) = (self.ivars().window.get(), self.selected_web_view()) {
                printing::export_pdf(&web_view, window, &tab_title(&web_view), self.mtm());
            }
        }

        /// The insecure-page warning in the address field: explains what
        /// it means.
        #[unsafe(method(showSecurityInfo:))]
        fn show_security_info(&self, _sender: Option<&AnyObject>) {
            self.explain_insecure_page();
        }

        /// View > Zoom In (⌘+).
        #[unsafe(method(zoomIn:))]
        fn zoom_in_action(&self, _sender: Option<&AnyObject>) {
            self.change_zoom(zoom::zoom_in);
        }

        /// View > Zoom Out (⌘−).
        #[unsafe(method(zoomOut:))]
        fn zoom_out_action(&self, _sender: Option<&AnyObject>) {
            self.change_zoom(zoom::zoom_out);
        }

        /// View > Actual Size (⌘0).
        #[unsafe(method(actualSize:))]
        fn actual_size_action(&self, _sender: Option<&AnyObject>) {
            self.change_zoom(|_| zoom::ACTUAL_SIZE);
        }

        /// Edit > Find… (⌘F): shows the find bar with its text selected.
        #[unsafe(method(showFindBar:))]
        fn show_find_bar(&self, _sender: Option<&AnyObject>) {
            let (Some(window), Some(bar)) = (self.ivars().window.get(), self.ivars().find_bar.get()) else { return };
            bar.show();
            window.makeFirstResponder(Some(&bar.field));
            unsafe { bar.field.selectText(None) };
        }

        /// Edit > Find Next (⌘G) and the bar's down arrow.
        #[unsafe(method(findNext:))]
        fn find_next(&self, _sender: Option<&AnyObject>) {
            self.find(false);
        }

        /// Edit > Find Previous (⇧⌘G) and the bar's up arrow.
        #[unsafe(method(findPrevious:))]
        fn find_previous(&self, _sender: Option<&AnyObject>) {
            self.find(true);
        }

        /// The find bar's "Aa" option: matches the case of the text or
        /// not, and searches again.
        #[unsafe(method(toggleFindMatchCase:))]
        fn toggle_find_match_case(&self, _sender: Option<&AnyObject>) {
            self.toggle_find_case_sensitive();
        }

        /// The bar's Done button and Esc.
        #[unsafe(method(hideFindBar:))]
        fn hide_find_bar(&self, _sender: Option<&AnyObject>) {
            self.close_find_bar();
        }

        /// Edit > Fill Password (⌘\): the saved logins for the focused
        /// field or the page (decision 80, 3A).
        #[unsafe(method(fillPassword:))]
        fn fill_password(&self, _sender: Option<&AnyObject>) {
            self.fill_password_command();
        }

        /// The password bar's Save (or Update) button.
        #[unsafe(method(savePassword:))]
        fn save_password(&self, _sender: Option<&AnyObject>) {
            self.answer_password_bar(password_fill::BarAnswer::Save);
        }

        /// The password bar's Never button.
        #[unsafe(method(neverSavePassword:))]
        fn never_save_password(&self, _sender: Option<&AnyObject>) {
            self.answer_password_bar(password_fill::BarAnswer::Never);
        }

        /// The password bar's close button: not now.
        #[unsafe(method(dismissPasswordBar:))]
        fn dismiss_password_bar(&self, _sender: Option<&AnyObject>) {
            self.answer_password_bar(password_fill::BarAnswer::NotNow);
        }

        /// Drops the bar's offer when it waited too long.
        #[unsafe(method(expirePasswordOffer:))]
        fn expire_password_offer_action(&self, _sender: Option<&AnyObject>) {
            self.expire_password_offer();
        }

        /// Shows the field menu kept by `password_fill`.
        #[unsafe(method(showPasswordMenu:))]
        fn show_password_menu(&self, _sender: Option<&AnyObject>) {
            self.show_requested_password_menu();
        }

        /// A login in the field menu. The item carries its request's
        /// generation and the login's id (`field_menu::Choice`).
        #[unsafe(method(fillChosenLogin:))]
        fn fill_chosen_login_action(&self, sender: &NSMenuItem) {
            if let Some(choice) = represented_text(sender) {
                self.fill_chosen_login(&choice);
            }
        }

        /// A generator item of the field menu: Use Strong Password or
        /// Generate Another (`field_menu::GeneratorChoice`).
        #[unsafe(method(generatorItemChosen:))]
        fn generator_item_chosen(&self, sender: &NSMenuItem) {
            if let Some(choice) = represented_text(sender) {
                self.choose_generator_item(&choice);
            }
        }

        /// A verification code item of the field menu: fill a code or add
        /// one (`field_menu::CodeChoice`, ADR 0049).
        #[unsafe(method(codeItemChosen:))]
        fn code_item_chosen(&self, sender: &NSMenuItem) {
            if let Some(choice) = represented_text(sender) {
                self.choose_code_item(&choice);
            }
        }

        /// The field menu's Manage Passwords…: Settings > Passwords.
        #[unsafe(method(managePasswords:))]
        fn manage_passwords(&self, _sender: Option<&AnyObject>) {
            crate::ui::settings_window::show_passwords(self.mtm());
        }

        /// Enables menu items only when they can act.
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            self.update_reader_menu_title(item);
            self.update_tab_menu_titles(item);
            if item.action() == Some(sel!(toggleFocusMode:)) {
                set_checked(item, self.is_focus_mode());
            }
            if item.action() == Some(sel!(toggleLibrary:)) {
                // A check mark while the sidebar shows the library.
                set_checked(item, self.is_library_open());
            }
            if item.action() == Some(sel!(pageMenuCommand:)) {
                // An item of a page's context menu (`page_menu`).
                self.page_menu_item_is_enabled(item)
            } else {
                self.can_perform(item.action())
            }
        }

        /// Enables toolbar buttons only when they can act (back, forward).
        #[unsafe(method(validateToolbarItem:))]
        fn validate_toolbar_item(&self, item: &NSToolbarItem) -> bool {
            self.can_perform(item.action())
        }
    }
);

/// The string a field menu item carries as its represented object
/// (`field_menu` encodes each choice as text), or `None` for an item
/// without one.
fn represented_text(item: &NSMenuItem) -> Option<String> {
    item.representedObject()
        .and_then(|object| object.downcast::<NSString>().ok())
        .map(|text| text.to_string())
}

/// Shows or clears the check mark in front of a menu item.
fn set_checked(item: &NSMenuItem, checked: bool) {
    item.setState(if checked {
        objc2_app_kit::NSControlStateValueOn
    } else {
        objc2_app_kit::NSControlStateValueOff
    });
}

/// Replaces the clipboard's contents with `text`.
fn copy_to_clipboard(text: &str) {
    let pasteboard = objc2_app_kit::NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    unsafe {
        pasteboard.setString_forType(
            &NSString::from_str(text),
            objc2_app_kit::NSPasteboardTypeString,
        );
    }
}

impl BrowserWindowController {
    /// The workspace `url`'s site is routed to, when that is another
    /// workspace than the shown one (decision 39). Private windows have no
    /// workspaces and no routes.
    fn routed_workspace(&self, url: &str) -> Option<String> {
        if self.ivars().mode == BrowsingMode::Private {
            return None;
        }
        let host = NSURL::URLWithString(&NSString::from_str(url))?
            .host()?
            .to_string();
        let target = settings::site_routes().workspace_for(&host)?.to_string();
        (target != self.workspace_id() && settings::workspaces().get(&target).is_some())
            .then_some(target)
    }

    /// Opens `url` in its routed workspace, if it has one: switches there
    /// and opens it in a new tab. An empty new tab it was typed into goes
    /// away. Returns whether it was routed.
    fn open_in_routed_workspace(&self, url: &str) -> bool {
        let Some(target) = self.routed_workspace(url) else {
            return false;
        };
        let empty_tab = self.selected_web_view().filter(|web_view| {
            unsafe { web_view.URL() }.is_none_or(|page| internal_pages::is_start_page(&page))
                && !unsafe { web_view.canGoBack() }
        });
        if let Some(empty_tab) = empty_tab {
            let index = self
                .ivars()
                .tabs
                .borrow()
                .position(|tab| ptr::eq(&**tab, &*empty_tab));
            if let Some(index) = index {
                // Removed without closing the window, even if it was the
                // only tab: the workspace is left right after.
                let closed = self.ivars().tabs.borrow_mut().close(index);
                if let Some(AfterClose::Closed(web_view) | AfterClose::ClosedLast(web_view)) =
                    closed
                {
                    web_view.removeFromSuperview();
                    self.release_web_view(&web_view);
                }
            }
        }
        if !self.switch_workspace_opening(&target, Some(url)) {
            self.open_new_tab(Some(url));
        }
        self.give_page_focus();
        true
    }
}

impl BrowserWindowController {
    /// The title button of the tab at `index` in the shown tab list: the
    /// strip with tabs on top, the list and the pinned grid in the sidebar.
    fn tab_title_button(&self, index: usize) -> Option<Retained<NSButton>> {
        let ivars = self.ivars();
        let roots: Vec<Retained<NSView>> = match ivars.layout.get() {
            TabLayout::Top => ivars
                .tab_strip
                .get()
                .map(|strip| Retained::into_super(strip.stack.clone()))
                .into_iter()
                .collect(),
            TabLayout::Sidebar => ivars
                .sidebar
                .get()
                .map(|sidebar| {
                    vec![
                        Retained::into_super(sidebar.stack.clone()),
                        Retained::into_super(sidebar.pinned_grid.clone()),
                    ]
                })
                .unwrap_or_default(),
        };
        roots
            .iter()
            .find_map(|root| tab_views::find_title_button(root, index))
    }

    /// Esc in the rename field gives up the new name.
    fn handle_rename_field_command(&self, command: Sel) -> bool {
        let cancel = command == sel!(cancelOperation:);
        if cancel {
            self.finish_renaming(false);
        }
        cancel
    }

    /// Whether `notification` comes from the open rename field.
    fn notification_is_rename_field(&self, notification: &NSNotification) -> bool {
        notification
            .object()
            .and_then(|object| object.downcast::<NSView>().ok())
            .is_some_and(|view| self.is_rename_field(&view))
    }
}

/// The page title, the address while the title is empty, or "New Tab".
fn tab_title(web_view: &WKWebView) -> String {
    let title = unsafe { web_view.title() }
        .map(|title| title.to_string())
        .filter(|title| !title.trim().is_empty());
    // A site's host, or a local file's name (JSON and images have no
    // title of their own).
    let address = || {
        let url = unsafe { web_view.URL() }?;
        if url.isFileURL() {
            return url
                .absoluteString()
                .map(|address| address_input::display_form(&address.to_string()));
        }
        url.host().map(|host| host.to_string())
    };
    // A tab waiting for protection is named after the site it will open.
    let waiting_for = || {
        BrowserWindowController::held_address(web_view)
            .and_then(|address| NSURL::URLWithString(&NSString::from_str(&address)))
            .and_then(|url| url.host())
            .map(|host| host.to_string())
    };
    title
        .or_else(address)
        .or_else(waiting_for)
        .unwrap_or_else(|| text(Text::NewTabTitle).to_string())
}

/// A response becomes a download when the tab cannot display its type or
/// the server asks for it to be saved (`Content-Disposition: attachment`).
fn should_download(
    response: &WKNavigationResponse,
    url_response: &objc2_foundation::NSURLResponse,
) -> bool {
    if !unsafe { response.canShowMIMEType() } {
        return true;
    }
    url_response
        .downcast_ref::<objc2_foundation::NSHTTPURLResponse>()
        .and_then(|http| http.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition")))
        .is_some_and(|value| {
            value
                .to_string()
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("attachment")
        })
}

/// The URL response inside a navigation response, or `None` when WebKit
/// passes none. Apple's header and the objc2 binding declare it never nil,
/// so the generated getter panics on nil; WebKit did pass nil once and the
/// panic aborted the app (crash of build 212, 2026-11-18). Asking through
/// `msg_send!` with an optional result turns that case into `None`.
fn url_response_of(
    response: &WKNavigationResponse,
) -> Option<Retained<objc2_foundation::NSURLResponse>> {
    unsafe { msg_send![response, response] }
}

impl BrowserWindowController {
    /// A navigation of `web_view` turned into `download`: it is listed with
    /// this window's downloads, from the page that started it, and the
    /// download animation plays.
    fn download_began(&self, web_view: &WKWebView, download: &WKDownload) {
        downloads::attach(
            download,
            web_view,
            unsafe { web_view.URL() },
            self.download_list(),
            self.mtm(),
        );
        self.animate_download_start();
    }

    /// Stores the window's size for the next window to open at (see
    /// `window_setup::opening_window_size`). A full-screen window is the
    /// screen's size, not one the user chose, so it is not stored.
    fn remember_window_size(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return;
        }
        let size = window.frame().size;
        crate::services::settings::set_window_size(crate::model::window_size::WindowSize::new(
            size.width,
            size.height,
        ));
    }
}

/// Identifies a tab's web view in per-tab sets; valid while the tab is open.
fn page_key(web_view: &WKWebView) -> usize {
    web_view as *const WKWebView as usize
}

/// WebKit passes `WKNSURLAuthenticationChallenge`, an `NSProxy`-based
/// wrapper that forwards every message to a real challenge. objc2's debug
/// message checks only see methods the receiving class itself implements,
/// so they reject the forwarded ones. Asking the wrapper for its forwarding
/// target (a method it does implement) gives the real object, on which
/// typed calls work in every build.
fn unwrap_forwarding_proxy(
    challenge: &NSURLAuthenticationChallenge,
) -> Retained<NSURLAuthenticationChallenge> {
    let implements_directly = challenge
        .class()
        .instance_method(sel!(protectionSpace))
        .is_some();
    let forwarding_target = sel!(forwardingTargetForSelector:);
    if !implements_directly
        && challenge
            .class()
            .instance_method(forwarding_target)
            .is_some()
    {
        let target: Option<Retained<NSURLAuthenticationChallenge>> =
            unsafe { msg_send![challenge, forwardingTargetForSelector: sel!(protectionSpace)] };
        if let Some(target) = target {
            return target;
        }
    }
    challenge.retain()
}

/// The page's address when it is a website (http or https); `None` for
/// empty tabs and internal pages.
fn web_page_url(web_view: &WKWebView) -> Option<String> {
    let url = unsafe { web_view.URL() }?;
    let scheme = url.scheme()?.to_string().to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") {
        return None;
    }
    url.absoluteString().map(|url| url.to_string())
}

/// The protection settings key of the page a tab shows.
fn site_of(web_view: &WKWebView) -> Option<String> {
    let host = unsafe { web_view.URL() }?.host()?.to_string();
    Some(content_blocking::site_key(&host))
}

/// The origin of the tab's page as permission answers are kept for it
/// (`site_permissions::origin`); `None` for local files and wong's pages.
fn origin_of(web_view: &WKWebView) -> Option<String> {
    let url = unsafe { web_view.URL() }?;
    origin_of_url(&url)
}

/// The origin of `url` as permission answers are kept for it.
fn origin_of_url(url: &NSURL) -> Option<String> {
    let port = url
        .port()
        .and_then(|port| u16::try_from(port.integerValue()).ok());
    site_permissions::origin(&url.scheme()?.to_string(), &url.host()?.to_string(), port)
}

impl BrowserWindowController {
    /// Attaches or removes the blocking rules (and the YouTube script) for
    /// the page `web_view` shows now: after protection was switched, and
    /// after a navigation that set the rules for another site did not
    /// happen after all. A page wong generated on the site's address (an
    /// error page, the reader view) gets no script (review L2).
    pub(super) fn apply_blocking_for_shown_page(
        &self,
        web_view: &WKWebView,
    ) -> content_blocking::ScriptChange {
        let url = unsafe { web_view.URL() };
        let content_controller = unsafe { web_view.configuration().userContentController() };
        let source = if self.shows_generated_page(web_view) {
            content_blocking::PageSource::Generated
        } else {
            content_blocking::PageSource::Site
        };
        content_blocking::configure_for_page(&content_controller, url.as_deref(), source)
    }
}

/// Whether `web_view`'s page is on www.youtube.com or m.youtube.com, the
/// hosts of the "YouTube ads" script.
fn shows_youtube(web_view: &WKWebView) -> bool {
    unsafe { web_view.URL() }
        .and_then(|url| url.host())
        .is_some_and(|host| content_blocking::youtube_ads::is_youtube_host(&host.to_string()))
}

/// A navigation of the tab's top-level page (not an iframe).
fn is_main_frame_navigation(action: &WKNavigationAction) -> bool {
    unsafe { action.targetFrame() }.is_some_and(|frame| unsafe { frame.isMainFrame() })
}

/// ⌥-click on a link (Zen's Glance trigger; see `glance`).
fn opens_glance(action: &WKNavigationAction) -> bool {
    let is_link = unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
    let flags = unsafe { action.modifierFlags() };
    is_link
        && flags.contains(objc2_app_kit::NSEventModifierFlags::Option)
        && !flags.contains(objc2_app_kit::NSEventModifierFlags::Command)
}

/// ⌘-click or middle-click on a link.
fn opens_in_background_tab(action: &WKNavigationAction) -> bool {
    let is_link = unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
    let command_held =
        unsafe { action.modifierFlags() }.contains(objc2_app_kit::NSEventModifierFlags::Command);
    let middle_button = unsafe { action.buttonNumber() } == MIDDLE_MOUSE_BUTTON;
    is_link && (command_held || middle_button)
}

/// Reload, or Stop while the page loads: symbol, label and action.
fn reload_look(loading: bool) -> (&'static str, Text, objc2::runtime::Sel) {
    if loading {
        ("xmark", Text::MenuStop, sel!(stopLoading:))
    } else {
        ("arrow.clockwise", Text::ToolbarReload, sel!(reloadPage:))
    }
}

/// Filled page and "Hide Reader" while the reader view shows; outline and
/// "Show Reader" otherwise.
fn reader_look(active: bool) -> (&'static str, Text) {
    if active {
        ("doc.plaintext.fill", Text::MenuHideReader)
    } else {
        ("doc.plaintext", Text::MenuShowReader)
    }
}
