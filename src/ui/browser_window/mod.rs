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
//! How the code is split: this file holds the class itself (every
//! Objective-C method, which stay short and call into the rest); its state
//! is `window_state`. The controller's plain Rust methods live in topic
//! files, each an `impl BrowserWindowController` block that shares this
//! file's imports (`use super::*`):
//!
//! - setting up and refreshing: `window_setup`, `window_state`,
//!   `window_session`, `window_refresh`, `window_layout`, `toolbar`,
//!   `toolbar_state`, `sidebar_controls`, `control_helpers` (menu item
//!   text and check marks, the clipboard, the reload and reader looks)
//! - delegate bodies: `web_view_events` (navigation decisions and
//!   milestones, observed web view properties), `text_field_events`
//!   (editing in the window's fields)
//! - tabs: `tab_lifecycle`, `tab_views/`, `tab_icons`, `tab_audio`,
//!   `tab_capture` (camera and microphone in use), `tab_sleeping`,
//!   `tab_selection`, `tab_rename`, `tab_switcher`, `essentials`,
//!   `folder_*`, `live_folder_views`, `split_view`, `tab_moving` (a tab
//!   into another window), `tab_preview` (the hover card)
//! - pages: `navigation`, `page_facts` (a tab's title, site and origin;
//!   what kind of navigation or response this is), `modified_clicks` (a
//!   ⌘-click the page's script follows), `page_requests`, `page_security`, `page_zoom`,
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
//! - workspaces and panels: `workspace_*` (`workspace_actions`: creating,
//!   editing and deleting workspaces, site routes), `floating_panel` (how a panel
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
mod control_helpers;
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
mod window_state;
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
mod page_facts;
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
mod text_field_events;
mod theme_panel;
mod toolbar;
mod waiting_view;
mod web_view_events;
mod window_layout;
mod workspace_actions;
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

use self::control_helpers::{
    copy_to_clipboard, reader_look, reload_look, represented_text, set_checked,
};
use self::local_files::{load_request, load_url};
use self::page_facts::{
    is_main_frame_navigation, opens_glance, opens_in_background_tab, origin_of, origin_of_url,
    page_key, should_download, shows_youtube, site_of, tab_title, unwrap_forwarding_proxy,
    url_response_of, web_page_url,
};
use self::tab_views::{TabSidebar, TabStrip, TabSummary};
use self::window_state::{BrowserWindowState, GeneratedPages};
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
            self.text_editing_ended(notification)
        }

        /// ↑ ↓ move through suggestions, Enter opens the highlighted one,
        /// Esc closes the list. Returns whether the key was handled here.
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn control_do_command(&self, control: &NSControl, _text_view: &NSTextView, command: Sel) -> bool {
            self.text_field_command(control, command)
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
            self.answer_navigation_action(web_view, action, preferences, decision_handler)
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
            self.main_frame_committed(web_view, navigation)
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
            self.answer_navigation_response(web_view, response, decision_handler)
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
            self.navigation_failed(web_view, error)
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
            self.navigation_finished(web_view)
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
            self.observed_value_changed(key_path, object)
        }

        /// Runs the refresh queued by `schedule_refresh` or
        /// `schedule_refresh_soon`.
        #[unsafe(method(performScheduledRefresh))]
        fn perform_scheduled_refresh(&self) {
            self.run_scheduled_refresh()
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
            self.close_tab_with_shortcut()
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
            self.reopen_last_closed_tab()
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
            self.select_tab_from_menu_item(sender)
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
            self.toggle_protection_for_selected_site()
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
            self.toggle_compact_sidebar()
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
            self.create_workspace()
        }

        /// Window > Edit Workspace… (name and icon of the shown one).
        #[unsafe(method(editWorkspace:))]
        fn edit_workspace(&self, _sender: Option<&AnyObject>) {
            self.edit_shown_workspace()
        }

        /// Window > Delete Workspace…: the shown one, after asking; its
        /// tabs close in every window. The last workspace cannot go.
        #[unsafe(method(deleteWorkspace:))]
        fn delete_workspace(&self, _sender: Option<&AnyObject>) {
            self.delete_shown_workspace()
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
            self.route_site_from_menu_item(sender)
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
            self.menu_item_is_enabled(item)
        }

        /// Enables toolbar buttons only when they can act (back, forward).
        #[unsafe(method(validateToolbarItem:))]
        fn validate_toolbar_item(&self, item: &NSToolbarItem) -> bool {
            self.can_perform(item.action())
        }
    }
);
