//! One browser window: its tabs, toolbar, address field and the web view of
//! the selected tab.
//!
//! `BrowserWindowController` is an Objective-C class defined in Rust. It is
//! the window delegate (so it sits in the responder chain and receives menu
//! actions such as ⌘T, ⌘L and ⌘W), the toolbar delegate, and the navigation
//! and UI delegate of every web view in the window.
//!
//! View structure:
//!
//! ```text
//! NSWindow (full-size content, glass toolbar)
//! └─ NSSplitViewController
//!    ├─ sidebar item   tab list            (sidebar layout only)
//!    └─ content item   page container      holds the selected tab's WKWebView
//! titlebar accessory   tab strip           (top layout only)
//! ```
//!
//! Lifetime: AppKit and WebKit keep only weak references to delegates, so open
//! controllers are held in `OPEN_WINDOWS` until their window closes, and every
//! delegate and observer is detached before a web view or window goes away.

mod address_field;
mod address_palette;
mod address_suggestions;
mod download_animation;
mod error_page;
mod essentials;
mod find_bar;
mod focus_mode;
mod folder_actions;
mod folder_views;
mod library_panel;
mod live_folder_views;
mod reader_detection;
mod share_actions;
mod site_panel;
mod site_style_views;
pub use live_folder_views::remove_live_folder;
pub use site_style_views::styles_changed;
mod glance;
mod media_card;
mod motion;
mod page_card;
mod page_dialogs;
mod page_overrides;
mod page_scroll;
mod printing;
mod sidebar_controls;
mod sidebar_metrics;
mod split_view;
mod tab_audio;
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
    WKSecurityOrigin, WKUIDelegate, WKWebExtensionContext, WKWebExtensionTab, WKWebExtensionWindow,
    WKWebView, WKWebViewConfiguration, WKWebsiteDataStore, WKWindowFeatures,
};

use crate::localization::{Text, text};
use crate::model::address_input;
use crate::model::session;
use crate::model::site_permissions::{self, Capability, Decision};
use crate::model::tab_list::{AfterClose, CloseShortcut, TabList};
use crate::model::zoom;
use crate::services::content_blocking;
use crate::services::downloads;
use crate::services::internal_pages;
use crate::services::library;
use crate::services::reader;
use crate::services::settings::{self, TabLayout};
use crate::services::site_icons;
use crate::services::web_view_configuration::{self, BrowsingMode};
use crate::ui::dialogs::library_dialogs;
use crate::ui::dialogs::workspace_dialogs;
use crate::ui::extensions;
use objc2_app_kit::NSUserInterfaceItemIdentification;

use self::tab_views::{TabSidebar, TabStrip, TabSummary};

const INITIAL_WINDOW_SIZE: NSSize = NSSize::new(1280.0, 820.0);
const MINIMUM_WINDOW_SIZE: NSSize = NSSize::new(640.0, 420.0);
const ADDRESS_FIELD_MINIMUM_WIDTH: f64 = 240.0;
const ADDRESS_FIELD_PREFERRED_WIDTH: f64 = 560.0;

/// `WKWebView` properties observed to keep tab titles and the address field
/// current, including changes made by page script without a navigation.
const OBSERVED_KEY_PATHS: [&str; 4] = ["title", "URL", "estimatedProgress", "loading"];

/// `buttonNumber` WebKit reports for the middle mouse button.
const MIDDLE_MOUSE_BUTTON: isize = 2;

/// How many closed tabs ⇧⌘T can bring back.
const MAXIMUM_CLOSED_TABS: usize = 20;

thread_local! {
    /// Addresses of recently closed tabs in standard windows, newest last.
    /// In memory only: nothing about closed tabs is written to disk.
    static CLOSED_TABS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };

    /// Page loads requested while the blocking rules were still compiling,
    /// replayed by `protection_ready`.
    static HELD_LOADS: RefCell<Vec<(Retained<WKWebView>, Retained<NSURLRequest>)>> = const { RefCell::new(Vec::new()) };

    /// Strong references to every open window controller. AppKit is
    /// main-thread only, so a thread-local is the natural owner.
    static OPEN_WINDOWS: RefCell<Vec<Retained<BrowserWindowController>>> = const { RefCell::new(Vec::new()) };
}

/// Instance variables of `BrowserWindowController`. Views are created after
/// the controller because they need it as target and delegate, hence
/// `OnceCell`.
pub struct BrowserWindowState {
    mode: BrowsingMode,
    /// Shared by every tab of this window (one private session per window).
    data_store: Retained<WKWebsiteDataStore>,
    tabs: RefCell<TabList<Retained<WKWebView>>>,
    layout: Cell<TabLayout>,
    /// Set while a deferred refresh is queued, so bursts of changes cause
    /// one rebuild.
    refresh_scheduled: Cell<bool>,
    /// Set right before wong itself loads a `wong://` page (address field,
    /// menu), so `decide_navigation` can tell it from a website trying to
    /// open one.
    trusted_internal_load: Cell<bool>,
    window: OnceCell<Retained<NSWindow>>,
    /// Site icons by host, loaded once per window and kept in memory only
    /// (`site_icons`). `None` marks a host that was tried without success.
    site_icons: RefCell<std::collections::HashMap<String, Option<Retained<NSImage>>>>,
    /// The floating address bar (⌘L, ⌘T); see `address_palette`.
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
    /// The library panel over the sidebar, when open (`library_panel`).
    library_panel: RefCell<Option<library_panel::LibraryPanel>>,
    /// The site information popover, while open (`site_panel`).
    site_panel: RefCell<Option<Retained<objc2_app_kit::NSPopover>>>,
    /// Tabs whose page reads like an article (`reader_detection`).
    readable_pages: RefCell<std::collections::HashSet<usize>>,
    /// The shield badge inside the address field (decision 43).
    address_shield: OnceCell<Retained<NSButton>>,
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
    address_field: OnceCell<Retained<NSTextField>>,
    /// Recreated with the toolbar; shows whether the tab is in reader view.
    reader_item: RefCell<Option<Retained<NSToolbarItem>>>,
    /// Recreated with the toolbar; present while downloads exist.
    downloads_item: RefCell<Option<Retained<objc2_app_kit::NSMenuToolbarItem>>>,
    /// Tabs showing the reader view, with the article's original address.
    reader_pages: RefCell<page_overrides::PageOverrides>,
    /// Tabs showing an error page, with the address that failed.
    error_pages: RefCell<page_overrides::PageOverrides>,
    /// The address field with the "Not Secure" badge in front of it.
    address_container: OnceCell<Retained<objc2_app_kit::NSStackView>>,
    security_badge: OnceCell<Retained<NSButton>>,
    /// Insecure (http) pages found to contain a password field.
    password_pages: RefCell<std::collections::HashSet<usize>>,
    /// Web extension toolbar buttons by extension id (popups anchor here).
    extension_buttons: RefCell<std::collections::HashMap<String, Retained<NSButton>>>,
    /// Find in page (⌘F).
    find_bar: OnceCell<find_bar::FindBar>,
    /// The thin progress bar over the top of the page and its width.
    loading_bar: OnceCell<(
        Retained<objc2_app_kit::NSBox>,
        Retained<objc2_app_kit::NSLayoutConstraint>,
    )>,
    /// Recreated with the toolbar; turns into Stop while a page loads.
    reload_item: RefCell<Option<Retained<NSToolbarItem>>>,
    /// Top-level bookmarks the sidebar shows, looked up by the row tag.
    sidebar_bookmarks: RefCell<Vec<library::BookmarkNode>>,
    /// The list under the address field while typing.
    suggestions: RefCell<Option<address_suggestions::AddressSuggestions>>,
    /// Recreated with the toolbar; see `toolbar_item`.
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

        /// The list is placed for the old size; close it.
        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            self.hide_suggestions();
        }

        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.hide_suggestions();
            self.tear_down();
        }
    }

    unsafe impl NSToolbarDelegate for BrowserWindowController {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn toolbar_item(
            &self,
            _toolbar: &NSToolbar,
            identifier: &NSString,
            _will_be_inserted: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            self.make_toolbar_item(identifier)
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn toolbar_default_item_identifiers(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar::item_identifiers(self.ivars().layout.get(), self.shows_downloads(), &self.extension_ids())
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn toolbar_allowed_item_identifiers(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar::item_identifiers(self.ivars().layout.get(), self.shows_downloads(), &self.extension_ids())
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
            if self.is_rename_field(control) {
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
        #[unsafe(method_id(tabsForWebExtensionContext:))]
        fn extension_tabs(&self, _context: &WKWebExtensionContext) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionTab>>> {
            let tabs: Vec<Retained<WKWebView>> = self.ivars().tabs.borrow().iter().cloned().collect();
            let objects: Vec<Retained<ProtocolObject<dyn WKWebExtensionTab>>> = tabs
                .iter()
                .map(|web_view| ProtocolObject::from_retained(extensions::tab_for(web_view, self)))
                .collect();
            NSArray::from_retained_slice(&objects)
        }

        #[unsafe(method_id(activeTabForWebExtensionContext:))]
        fn extension_active_tab(&self, _context: &WKWebExtensionContext) -> Option<Retained<ProtocolObject<dyn WKWebExtensionTab>>> {
            self.selected_web_view()
                .map(|web_view| ProtocolObject::from_retained(extensions::tab_for(&web_view, self)))
        }

        #[unsafe(method(isPrivateForWebExtensionContext:))]
        fn extension_is_private(&self, _context: &WKWebExtensionContext) -> bool {
            self.ivars().mode == BrowsingMode::Private
        }

        #[unsafe(method(focusForWebExtensionContext:completionHandler:))]
        fn extension_focus(&self, _context: &WKWebExtensionContext, completion: &DynBlock<dyn Fn(*mut NSError)>) {
            if let Some(window) = self.ivars().window.get() {
                window.makeKeyAndOrderFront(None);
            }
            completion.call((ptr::null_mut(),));
        }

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
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn web_view_decide_policy(
            &self,
            web_view: &WKWebView,
            action: &WKNavigationAction,
            decision_handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let policy = self.decide_navigation(web_view, action);
            decision_handler.call((policy,));
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn web_view_did_commit_navigation(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.update_page_overrides_on_commit(web_view);
            self.ivars().tab_audio.borrow_mut().page_changed(page_key(web_view));
            self.report_tab_changed(web_view);
            self.apply_saved_zoom(web_view);
            self.forget_readable(web_view);
            // A new page starts at its top.
            self.ivars().scrolled_pages.borrow_mut().remove(&page_key(web_view));
            self.refresh_scroll_edge();
            // Boosts and Zaps as they are now (`site_style_views`).
            site_style_views::restyle(web_view, &settings::site_styles(), self.mtm());
            self.schedule_refresh();
        }

        /// Responses the tab cannot show, or that ask to be saved, become
        /// downloads.
        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn web_view_decide_response_policy(
            &self,
            _web_view: &WKWebView,
            response: &WKNavigationResponse,
            decision_handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            let policy = if should_download(response) {
                WKNavigationResponsePolicy::Download
            } else {
                WKNavigationResponsePolicy::Allow
            };
            decision_handler.call((policy,));
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn web_view_action_became_download(&self, web_view: &WKWebView, _action: &WKNavigationAction, download: &WKDownload) {
            downloads::attach(download, unsafe { web_view.URL() }, self.mtm());
            self.animate_download_start();
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn web_view_response_became_download(&self, web_view: &WKWebView, _response: &WKNavigationResponse, download: &WKDownload) {
            downloads::attach(download, unsafe { web_view.URL() }, self.mtm());
            self.animate_download_start();
        }

        /// A site asks for a user name and password (HTTP authentication).
        /// Everything else (certificates, server trust) keeps WebKit's
        /// default handling.
        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn web_view_authentication_challenge(
            &self,
            _web_view: &WKWebView,
            challenge: &NSURLAuthenticationChallenge,
            completion_handler: &DynBlock<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>,
        ) {
            self.answer_authentication_challenge(challenge, completion_handler.copy());
        }

        /// The page could not be reached (offline, unknown site, timeout,
        /// insecure connection, blocked address).
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn web_view_did_fail_provisional(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            self.show_failure(web_view, error);
            self.schedule_refresh();
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn web_view_did_finish_navigation(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.record_visit(web_view);
            self.check_insecure_password_field(web_view);
            self.load_site_icon(web_view);
            self.check_readable(web_view);
            site_style_views::restyle(web_view, &settings::site_styles(), self.mtm());
            self.report_tab_changed(web_view);
            self.schedule_refresh();
        }
    }

    unsafe impl WKUIDelegate for BrowserWindowController {
        /// Links with `target="_blank"` and `window.open` from a click open
        /// as a new tab next to the opener. WebKit requires the returned web
        /// view to use the configuration it passes in.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn web_view_create_web_view(
            &self,
            _web_view: &WKWebView,
            configuration: &WKWebViewConfiguration,
            _action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            let tab = self.make_tab(Some(configuration));
            self.ivars().tabs.borrow_mut().insert_after_selected(tab.clone(), true);
            self.report_tab_opened(&tab);
            self.show_selected_tab();
            Some(tab)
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
                // Frequent while loading: update only the bar and button.
                self.refresh_loading_state();
                return;
            }
            let title_changed = key_path == "title";
            if let (true, Some(web_view)) = (title_changed, object.and_then(|object| object.downcast_ref::<WKWebView>())) {
                self.record_title(web_view);
            }
            self.schedule_refresh();
        }

        /// Runs the refresh queued by `schedule_refresh`.
        #[unsafe(method(performScheduledRefresh))]
        fn perform_scheduled_refresh(&self) {
            self.ivars().refresh_scheduled.set(false);
            self.refresh_now();
        }

        /// Enter in the address field.
        #[unsafe(method(navigateFromAddressField:))]
        fn navigate_from_address_field(&self, sender: &NSTextField) {
            let typed = sender.stringValue().to_string();
            if let Some(url) = address_input::resolve(&typed, settings::search_engine()) {
                self.open_from_address_field(&url);
            }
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
            }
        }

        /// A tab title was dragged from position `from` to `to`.
        #[unsafe(method(moveTabFrom:to:))]
        fn move_tab_from_to(&self, from: isize, to: isize) {
            if let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) {
                self.ivars().tabs.borrow_mut().move_tab(from, to);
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
                // An error page is retried by loading the address that failed.
                let failed = self.ivars().error_pages.borrow().original(&web_view);
                match failed {
                    Some(address) => unsafe {
                        web_view.loadRequest(&NSURLRequest::requestWithURL(&address));
                    },
                    None => unsafe {
                        web_view.reload();
                    },
                }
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
            let (Some(window), Some(web_view)) = (self.ivars().window.get(), self.selected_web_view()) else { return };
            let Some(url) = web_page_url(&web_view) else { return };
            library_dialogs::show_add_bookmark_sheet(window, &tab_title(&web_view), &url, self.mtm());
        }

        /// View > Show Reader (⇧⌘R) and the toolbar button.
        #[unsafe(method(toggleReader:))]
        fn toggle_reader(&self, _sender: Option<&AnyObject>) {
            self.toggle_reader_for_selected_tab();
        }

        /// Downloads menu: a finished download, shown in Finder.
        #[unsafe(method(revealDownload:))]
        fn reveal_download(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                downloads::reveal(index, self.mtm());
            }
        }

        /// Downloads menu: stop a running download.
        #[unsafe(method(cancelDownload:))]
        fn cancel_download(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                downloads::cancel(index, self.mtm());
            }
        }

        #[unsafe(method(showDownloadsFolder:))]
        fn show_downloads_folder(&self, _sender: Option<&AnyObject>) {
            downloads::show_downloads_folder();
        }

        #[unsafe(method(clearDownloads:))]
        fn clear_downloads(&self, _sender: Option<&AnyObject>) {
            downloads::clear_finished(self.mtm());
        }

        /// Shield menu > Turn On Protection, while protection is off.
        #[unsafe(method(turnProtectionOn:))]
        fn turn_protection_on(&self, _sender: Option<&AnyObject>) {
            Self::set_protection_enabled(true, self.mtm());
        }

        /// Sidebar buttons that open a menu (shield, downloads): the menu
        /// drops down under the button.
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

        #[unsafe(method(renameFolderFromMenu:))]
        fn rename_folder_from_menu(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.rename_folder(&id.to_string());
            }
        }

        #[unsafe(method(removeFolderFromMenu:))]
        fn remove_folder_from_menu(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.remove_folder(&id.to_string());
            }
        }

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

        /// Forget next to a remembered answer; the identifier names it.
        #[unsafe(method(forgetSiteAnswer:))]
        fn forget_site_answer_action(&self, sender: &NSButton) {
            if let Some(code) = sender.identifier() {
                self.forget_site_answer(&code.to_string());
            }
        }

        #[unsafe(method(resetSiteZoom:))]
        fn reset_site_zoom_action(&self, _sender: Option<&AnyObject>) {
            self.reset_site_zoom();
        }

        #[unsafe(method(removeSiteData:))]
        fn remove_site_data_action(&self, _sender: Option<&AnyObject>) {
            self.remove_site_data();
        }

        /// View > Show Library (⌥⌘L) and the library panel's ×.
        #[unsafe(method(toggleLibrary:))]
        fn toggle_library_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_library();
        }

        #[unsafe(method(librarySectionChanged:))]
        fn library_section_changed_action(&self, sender: &objc2_app_kit::NSSegmentedControl) {
            self.library_section_changed(sender.selectedSegment());
        }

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

        #[unsafe(method(themeControlsChanged:))]
        fn theme_controls_changed_action(&self, _sender: Option<&AnyObject>) {
            self.theme_controls_changed();
        }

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

        #[unsafe(method(boostFontChanged:))]
        fn boost_font_changed_action(&self, sender: &objc2_app_kit::NSPopUpButton) {
            self.boost_font_changed(sender.indexOfSelectedItem());
        }

        /// A Boost slider; its tag says which adjustment.
        #[unsafe(method(boostSliderChanged:))]
        fn boost_slider_changed_action(&self, sender: &objc2_app_kit::NSSlider) {
            self.boost_slider_changed(sender.tag(), sender.doubleValue().round() as i32);
        }

        #[unsafe(method(boostInvertToggled:))]
        fn boost_invert_toggled_action(&self, sender: &NSButton) {
            self.boost_invert_toggled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        #[unsafe(method(boostCssChanged:))]
        fn boost_css_changed_action(&self, sender: &NSTextField) {
            self.boost_css_changed(sender.stringValue().to_string());
        }

        /// The Boost editor's Reset; the button sits in the editor's row of
        /// buttons, so the editor is two levels up.
        #[unsafe(method(resetBoost:))]
        fn reset_boost_action(&self, sender: &NSButton) {
            let editor = unsafe { sender.superview() }.and_then(|row| unsafe { row.superview() });
            if let Some(editor) = editor {
                self.reset_boost(&editor);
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

        #[unsafe(method(refreshLiveFolder:))]
        fn refresh_live_folder_action(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.refresh_live_folder(&id.to_string());
            }
        }

        #[unsafe(method(renameLiveFolder:))]
        fn rename_live_folder_action(&self, sender: &NSMenuItem) {
            if let Some(id) = sender.identifier() {
                self.rename_live_folder(&id.to_string());
            }
        }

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

        #[unsafe(method(tabDragFinished))]
        fn tab_drag_finished_action(&self) {
            self.tab_drag_finished();
        }

        /// A dragged tab was dropped on the page; its tag is the tab index.
        #[unsafe(method(splitTabFromDrag:))]
        fn split_tab_from_drag(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.split_dropped_tab(index);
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

        #[unsafe(method(concealCompactSidebarIfAway:))]
        fn conceal_compact_sidebar_if_away(&self, _sender: Option<&AnyObject>) {
            self.conceal_floating_sidebar_when_idle();
        }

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

        /// File > Export as PDF….
        #[unsafe(method(exportPDF:))]
        fn export_pdf(&self, _sender: Option<&AnyObject>) {
            if let (Some(window), Some(web_view)) = (self.ivars().window.get(), self.selected_web_view()) {
                printing::export_pdf(&web_view, window, &tab_title(&web_view), self.mtm());
            }
        }

        /// The "Not Secure" badge: explains what it means.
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

        /// The bar's Done button and Esc.
        #[unsafe(method(hideFindBar:))]
        fn hide_find_bar(&self, _sender: Option<&AnyObject>) {
            self.close_find_bar();
        }

        /// Enables menu items only when they can act.
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            self.update_reader_menu_title(item);
            self.update_tab_menu_titles(item);
            if item.action() == Some(sel!(toggleFocusMode:)) {
                item.setState(if self.is_focus_mode() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if item.action() == Some(sel!(toggleLibrary:)) {
                // A check mark while the library panel is open.
                item.setState(if self.is_library_open() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            self.can_perform(item.action())
        }

        /// Enables toolbar buttons only when they can act (back, forward).
        #[unsafe(method(validateToolbarItem:))]
        fn validate_toolbar_item(&self, item: &NSToolbarItem) -> bool {
            self.can_perform(item.action())
        }
    }
);

impl BrowserWindowController {
    /// Opens a new browser window in the given mode and brings it to front.
    ///
    /// Each entry of `initial_inputs` opens in its own tab, resolved like
    /// typed address field text. With none, the window starts with one empty
    /// tab and the address field takes focus.
    pub fn open(mode: BrowsingMode, initial_inputs: &[String], mtm: MainThreadMarker) {
        Self::open_selecting(mode, initial_inputs, 0, None, mtm);
    }

    /// Recreates the windows of a saved session (standard windows only),
    /// with their pinned and muted tabs.
    pub fn restore_session(saved: &session::Session, mtm: MainThreadMarker) {
        for window in &saved.windows {
            let addresses: Vec<String> =
                window.tabs.iter().map(|tab| tab.address.clone()).collect();
            let controller = Self::open_selecting(
                BrowsingMode::Standard,
                &addresses,
                window.selected,
                Some(&window.workspace),
                mtm,
            );
            controller.keep_saved_workspaces(&window.other_workspaces);
            controller.restore_folders(&window.folders);
            controller.restore_tab_states(&window.tabs);
        }
    }

    /// Pins, mutes and splits restored tabs. The saved tabs are already in tab
    /// order (pinned first), so tab `index` belongs to `saved[index]`; if
    /// an address could not be opened the counts differ and nothing is
    /// applied rather than marking the wrong tabs.
    fn restore_tab_states(&self, saved: &[session::SavedTab]) {
        let web_views: Vec<Retained<WKWebView>> =
            self.ivars().tabs.borrow().iter().cloned().collect();
        if web_views.len() != saved.len() {
            return;
        }
        // The marked tabs form the split view again (decision 38).
        let split: Vec<Retained<WKWebView>> = web_views
            .iter()
            .zip(saved)
            .filter(|(_, tab)| tab.split)
            .map(|(web_view, _)| web_view.clone())
            .take(split_view::MAXIMUM_PANES)
            .collect();
        if split.len() > 1 {
            *self.ivars().split_group.borrow_mut() = split;
            self.show_selected_tab();
        }
        for (index, (web_view, tab)) in web_views.iter().zip(saved).enumerate() {
            if tab.pinned {
                self.ivars().tabs.borrow_mut().set_pinned(index, true);
            }
            if tab.muted {
                self.ivars()
                    .tab_audio
                    .borrow_mut()
                    .set_muted(page_key(web_view), true);
            }
            if !tab.title.is_empty() {
                self.set_custom_title(web_view, &tab.title);
            }
            self.restore_folder_membership(web_view, &tab.folder);
            self.restore_pinned_state(web_view, tab.essential, &tab.home);
        }
        self.schedule_refresh();
    }

    /// The open standard windows and their tabs, for saving at quit.
    /// Private windows are left out on purpose.
    pub fn current_session() -> session::Session {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        let windows = windows
            .iter()
            .filter(|controller| controller.ivars().mode == BrowsingMode::Standard)
            .filter_map(|controller| {
                let (saved, selected) = controller.saved_tabs(
                    &controller.ivars().tabs.borrow(),
                    &controller.ivars().split_group.borrow(),
                );
                (!saved.is_empty()).then(|| session::WindowSession {
                    tabs: saved,
                    selected,
                    workspace: controller.workspace_id(),
                    other_workspaces: controller.saved_waiting_workspaces(),
                    folders: controller.saved_folders(),
                })
            })
            .collect();
        session::Session { windows }
    }

    /// Takes the most recently closed tab's address (⇧⌘T).
    pub fn pop_closed_tab() -> Option<String> {
        CLOSED_TABS.with_borrow_mut(Vec::pop)
    }

    pub fn has_closed_tabs() -> bool {
        CLOSED_TABS.with_borrow(|closed| !closed.is_empty())
    }

    /// Opens a window whose tabs load `initial_inputs`, with tab `selected`
    /// in front.
    /// `workspace` is the workspace to show (a restored window's); `None`
    /// takes the front window's. It is set before any tab opens, because
    /// a workspace's container decides where its tabs keep their data.
    fn open_selecting(
        mode: BrowsingMode,
        initial_inputs: &[String],
        selected: usize,
        workspace: Option<&str>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        // New windows open in the workspace of the front window.
        let workspace = workspace.map(str::to_string).unwrap_or_else(|| {
            Self::front_standard_window()
                .map(|window| window.workspace_id())
                .unwrap_or_default()
        });
        let controller = Self::new(mode, mtm);
        controller.start_in_workspace(&workspace);
        controller.build_window(mtm);
        OPEN_WINDOWS.with_borrow_mut(|windows| windows.push(controller.clone()));
        if mode == BrowsingMode::Standard {
            extensions::window_opened(&controller);
        }
        if let Some(window) = controller.ivars().window.get() {
            window.makeKeyAndOrderFront(None);
        }
        let initial_urls: Vec<String> = initial_inputs
            .iter()
            .filter_map(|input| address_input::resolve(input, settings::search_engine()))
            .collect();
        if initial_urls.is_empty() {
            controller.open_new_tab(None);
        }
        for url in &initial_urls {
            controller.open_new_tab(Some(url));
        }
        if !initial_urls.is_empty() {
            // Show the first address (like opening several links at once),
            // or the tab that was selected when the session was saved.
            let mut tabs = controller.ivars().tabs.borrow_mut();
            if !tabs.select(selected) {
                tabs.select(0);
            }
            drop(tabs);
            controller.show_selected_tab();
        }
        controller
    }

    /// Opens `addresses` as new tabs in the frontmost browser window, or in
    /// a new window when none is open.
    pub fn open_in_front_window(addresses: &[String], mtm: MainThreadMarker) {
        let front = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| {
                    controller
                        .ivars()
                        .window
                        .get()
                        .is_some_and(|window| window.isKeyWindow())
                })
                .or_else(|| windows.last())
                .cloned()
        });
        match front {
            Some(controller) => {
                for address in addresses {
                    if let Some(url) = address_input::resolve(address, settings::search_engine()) {
                        let opened = controller.routed_workspace(&url).is_some_and(|target| {
                            controller.switch_workspace_opening(&target, Some(&url))
                        });
                        if !opened {
                            controller.open_new_tab(Some(&url));
                        }
                    }
                }
                if let Some(window) = controller.ivars().window.get() {
                    window.makeKeyAndOrderFront(None);
                }
            }
            None => Self::open(BrowsingMode::Standard, addresses, mtm),
        }
    }

    /// Called once the blocking rules are ready (or failed): loads the pages
    /// held back meanwhile and refreshes every shield.
    pub fn protection_ready() {
        let held = HELD_LOADS.with_borrow_mut(std::mem::take);
        for (web_view, request) in held {
            unsafe { web_view.loadRequest(&request) };
        }
        Self::library_did_change();
    }

    /// Turns tracker and ad blocking on or off everywhere (Settings, shield
    /// menu). Every open tab gets the new rules for its next page load;
    /// pages held back while protection started are released.
    pub fn set_protection_enabled(enabled: bool, mtm: MainThreadMarker) {
        content_blocking::set_enabled(enabled, mtm, Self::protection_ready);
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in &windows {
            let tabs: Vec<Retained<WKWebView>> =
                controller.ivars().tabs.borrow().iter().cloned().collect();
            for web_view in tabs {
                let host = unsafe { web_view.URL() }
                    .and_then(|url| url.host())
                    .map(|host| host.to_string());
                let content_controller =
                    unsafe { web_view.configuration().userContentController() };
                content_blocking::configure_for_host(&content_controller, host.as_deref());
            }
        }
        if !enabled {
            // Nothing to wait for any more.
            Self::protection_ready();
        }
        Self::library_did_change();
    }

    /// The address a tab is waiting to load while protection starts.
    fn held_address(web_view: &WKWebView) -> Option<String> {
        HELD_LOADS.with_borrow(|held| {
            held.iter()
                .find(|(tab, _)| ptr::eq(&**tab, web_view))
                .and_then(|(_, request)| request.URL())
                .and_then(|url| url.absoluteString())
                .map(|address| address.to_string())
        })
    }

    /// Re-applies the tab layout and language to every open window. Called
    /// after the user changes either setting.
    pub fn apply_settings_to_all_windows() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            controller.apply_settings();
        }
    }

    fn new(mode: BrowsingMode, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(BrowserWindowState {
            mode,
            data_store: web_view_configuration::make_data_store(mode, mtm),
            tabs: RefCell::new(TabList::new()),
            layout: Cell::new(settings::tab_layout()),
            refresh_scheduled: Cell::new(false),
            trusted_internal_load: Cell::new(false),
            window: OnceCell::new(),
            window_layout: OnceCell::new(),
            workspace: RefCell::new(String::new()),
            waiting_workspaces: RefCell::new(Vec::new()),
            split_group: RefCell::new(Vec::new()),
            placed_web_views: RefCell::new(Vec::new()),
            glance: RefCell::new(None),
            custom_titles: RefCell::new(std::collections::HashMap::new()),
            renaming: RefCell::new(None),
            recent_tabs: RefCell::new(Vec::new()),
            tab_switcher: RefCell::new(None),
            sleep: RefCell::new(tab_sleeping::SleepBook::default()),
            swipe: RefCell::new(workspace_swipe::Swipe::default()),
            media: RefCell::new(None),
            multi_selection: RefCell::new(Vec::new()),
            split_hint: RefCell::new(None),
            folders: RefCell::new(crate::model::tab_folders::Folders::default()),
            boost_site: RefCell::new(None),
            pinned_book: RefCell::new(essentials::PinnedBook::default()),
            theme_panel: RefCell::new(None),
            library_panel: RefCell::new(None),
            site_panel: RefCell::new(None),
            readable_pages: RefCell::new(std::collections::HashSet::new()),
            address_shield: OnceCell::new(),
            scrolled_pages: RefCell::new(std::collections::HashSet::new()),
            scroll_edge: OnceCell::new(),
            listed_rows: RefCell::new(std::collections::HashSet::new()),
            focus_mode: Cell::new(false),
            sidebar_before_focus: Cell::new(true),
            address_palette: OnceCell::new(),
            site_icons: RefCell::new(std::collections::HashMap::new()),
            sidebar_shown: Cell::new(true),
            sidebar: OnceCell::new(),
            tab_strip: OnceCell::new(),
            page_container: OnceCell::new(),
            address_width_constraints: OnceCell::new(),
            sidebar_downloads_button: RefCell::new(None),
            waiting_view: OnceCell::new(),
            address_field: OnceCell::new(),
            suggestions: RefCell::new(None),
            sidebar_bookmarks: RefCell::new(Vec::new()),
            downloads_item: RefCell::new(None),
            reader_item: RefCell::new(None),
            reader_pages: RefCell::new(page_overrides::PageOverrides::default()),
            error_pages: RefCell::new(page_overrides::PageOverrides::default()),
            loading_bar: OnceCell::new(),
            find_bar: OnceCell::new(),
            extension_buttons: RefCell::new(std::collections::HashMap::new()),
            address_container: OnceCell::new(),
            security_badge: OnceCell::new(),
            password_pages: RefCell::new(std::collections::HashSet::new()),
            reload_item: RefCell::new(None),
            tab_audio: RefCell::new(tab_audio::TabAudio::default()),
        });
        unsafe { msg_send![super(this), init] }
    }

    // MARK: Building the window

    fn build_window(&self, mtm: MainThreadMarker) {
        let ivars = self.ivars();
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), INITIAL_WINDOW_SIZE);
        // Full-size content lets the sidebar run under the glass toolbar.
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::FullSizeContentView;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        // The controller owns the window; AppKit must not free it on close.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setToolbarStyle(NSWindowToolbarStyle::Unified);
        window.setDelegate(Some(ProtocolObject::from_ref(self)));

        tab_switcher::install_monitor();
        workspace_swipe::install_monitor();
        let card = page_card::PageCard::new(mtm);
        let page_container = card.content.clone();
        // The soft top edge shown while a page is scrolled (decision 43).
        let scroll_edge = page_scroll::ScrollEdge::new(mtm);
        page_container.addSubview(&scroll_edge);
        for constraint in [
            scroll_edge
                .topAnchor()
                .constraintEqualToAnchor(&page_container.topAnchor()),
            scroll_edge
                .leadingAnchor()
                .constraintEqualToAnchor(&page_container.leadingAnchor()),
            scroll_edge
                .trailingAnchor()
                .constraintEqualToAnchor(&page_container.trailingAnchor()),
            scroll_edge
                .heightAnchor()
                .constraintEqualToConstant(page_scroll::EDGE_HEIGHT),
        ] {
            constraint.setActive(true);
        }
        let _ = ivars.scroll_edge.set(Retained::into_super(scroll_edge));
        let sidebar = tab_views::make_tab_sidebar(self, mtm);
        let layout_views = window_layout::WindowLayout::new(&sidebar.root, &card.frame, self, mtm);
        window.setContentView(Some(&layout_views.root));
        window.setMinSize(MINIMUM_WINDOW_SIZE);
        window.center();

        let address_field = self.make_address_field(mtm);
        let badge = unsafe {
            NSButton::buttonWithTitle_image_target_action(
                &NSString::from_str(text(Text::SecurityNotSecure)),
                &NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str("exclamationmark.triangle.fill"),
                    None,
                )
                .expect("SF Symbols ship with macOS"),
                Some(self),
                Some(sel!(showSecurityInfo:)),
                mtm,
            )
        };
        badge.setBordered(false);
        badge.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
        badge.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(11.0)));
        badge.setHidden(true);
        let container = objc2_app_kit::NSStackView::new(mtm);
        container.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        container.setSpacing(6.0);
        container.addArrangedSubview(&badge);
        container.addArrangedSubview(&address_field);
        let _ = ivars.address_field.set(address_field);
        let _ = ivars.security_badge.set(badge);
        let _ = ivars.address_container.set(container);
        *ivars.suggestions.borrow_mut() = Some(address_suggestions::AddressSuggestions::new(mtm));
        let waiting = waiting_view::WaitingView::new(mtm);
        let waiting_root = waiting.view();
        page_container.addSubview(&waiting_root);
        // The card is placed below any toolbar by `window_layout`, so its
        // contents start at its own top edge, not at a safe area.
        let card_top = page_container.topAnchor();
        for constraint in [
            waiting_root.topAnchor().constraintEqualToAnchor(&card_top),
            waiting_root
                .leadingAnchor()
                .constraintEqualToAnchor(&page_container.leadingAnchor()),
            waiting_root
                .trailingAnchor()
                .constraintEqualToAnchor(&page_container.trailingAnchor()),
            waiting_root
                .bottomAnchor()
                .constraintEqualToAnchor(&page_container.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        let _ = ivars.waiting_view.set(waiting);

        // A 2-point accent line along the top of the page while it loads.
        let bar = objc2_app_kit::NSBox::new(mtm);
        bar.setBoxType(objc2_app_kit::NSBoxType::Custom);
        bar.setBorderWidth(0.0);
        bar.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
        bar.setFillColor(&objc2_app_kit::NSColor::controlAccentColor());
        // Takes the workspace's colour with the tint (decision 43).
        bar.setTranslatesAutoresizingMaskIntoConstraints(false);
        bar.setHidden(true);
        page_container.addSubview(&bar);
        let bar_width = bar.widthAnchor().constraintEqualToConstant(0.0);
        for constraint in [
            bar.topAnchor().constraintEqualToAnchor(&card_top),
            bar.leadingAnchor()
                .constraintEqualToAnchor(&page_container.leadingAnchor()),
            bar.heightAnchor().constraintEqualToConstant(2.0),
            bar_width.clone(),
        ] {
            constraint.setActive(true);
        }
        let _ = ivars.loading_bar.set((bar, bar_width));

        let find = find_bar::FindBar::new(self, mtm);
        unsafe { find.field.setDelegate(Some(ProtocolObject::from_ref(self))) };
        page_container.addSubview(&find.root);
        for constraint in [
            find.root
                .topAnchor()
                .constraintEqualToAnchor_constant(&card_top, 10.0),
            find.root
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&page_container.trailingAnchor(), -14.0),
        ] {
            constraint.setActive(true);
        }
        let _ = ivars.find_bar.set(find);
        let _ = ivars.page_container.set(page_container);
        // Added last, so it floats above the card and the sidebar.
        let palette = address_palette::AddressPalette::new(&layout_views.root, &card.frame, mtm);
        let _ = ivars.address_palette.set(palette);
        let _ = ivars.window_layout.set(layout_views);
        let _ = ivars.sidebar.set(sidebar);
        let _ = ivars.tab_strip.set(tab_views::make_tab_strip(mtm));
        let _ = ivars.window.set(window);

        self.apply_layout(ivars.layout.get());
    }

    fn make_address_field(&self, mtm: MainThreadMarker) -> Retained<NSTextField> {
        // Shows the site only until focused, with the shield inside
        // (decision 43).
        let custom = address_field::AddressField::new(mtm);
        let shield = sidebar_controls::icon_button(
            "shield",
            Text::ToolbarProtection,
            sel!(showButtonMenu:),
            self,
            mtm,
        );
        shield.setBordered(false);
        custom.set_badge(&shield);
        let _ = self.ivars().address_shield.set(shield);
        let field = address_field::as_text_field(custom);
        field.setBezelStyle(objc2_app_kit::NSTextFieldBezelStyle::RoundedBezel);
        field.setAlignment(objc2_app_kit::NSTextAlignment::Center);
        unsafe {
            field.setTarget(Some(self));
            field.setAction(Some(sel!(navigateFromAddressField:)));
        }
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(self))) };
        // Only send the action on Enter, not when focus leaves the field.
        if let Some(cell) = field.cell() {
            cell.setSendsActionOnEndEditing(false);
        }

        let width = field.widthAnchor();
        let minimum = width.constraintGreaterThanOrEqualToConstant(ADDRESS_FIELD_MINIMUM_WIDTH);
        let preferred = width.constraintEqualToConstant(ADDRESS_FIELD_PREFERRED_WIDTH);
        // Lower than "required" so the field shrinks in narrow windows.
        preferred.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
        // `apply_layout` turns these on for the toolbar only.
        let _ = self
            .ivars()
            .address_width_constraints
            .set([minimum, preferred]);
        field
    }

    // MARK: Settings

    fn apply_settings(&self) {
        self.apply_layout(settings::tab_layout());
        if let Some(sidebar) = self.ivars().sidebar.get() {
            sidebar
                .new_tab_button
                .setTitle(&NSString::from_str(text(Text::MenuNewTab)));
        }
    }

    /// Shows the tabs on top or in the sidebar and rebuilds the toolbar (and
    /// with it every localized label).
    fn apply_layout(&self, layout: TabLayout) {
        let ivars = self.ivars();
        ivars.layout.set(layout);
        let (Some(window), Some(window_layout), Some(strip)) = (
            ivars.window.get(),
            ivars.window_layout.get(),
            ivars.tab_strip.get(),
        ) else {
            return;
        };

        let strip_is_shown = window
            .titlebarAccessoryViewControllers()
            .iter()
            .any(|accessory| ptr::eq(&*accessory, &*strip.accessory));
        match layout {
            TabLayout::Sidebar if strip_is_shown => {
                strip.accessory.removeFromParentViewController()
            }
            TabLayout::Top if !strip_is_shown => {
                window.addTitlebarAccessoryViewController(&strip.accessory)
            }
            _ => {}
        }
        window_layout.apply(layout, ivars.sidebar_shown.get(), window);
        self.align_navigation_row();
        // The address field moves between the toolbar and the sidebar, so
        // it leaves its current place before either is rebuilt.
        // Layout changes (also from settings and protection becoming ready)
        // must not interrupt typing in the floating address bar: note it,
        // rebuild, then float the field again.
        let was_floating = ivars
            .address_palette
            .get()
            .is_some_and(|palette| palette.is_open());
        let was_editing = ivars
            .address_field
            .get()
            .is_some_and(|field| field.currentEditor().is_some());
        if let Some(palette) = ivars.address_palette.get() {
            palette.close();
        }
        if let Some(container) = ivars.address_container.get() {
            container.removeFromSuperview();
        }
        let width_constraints_active = layout == TabLayout::Top;
        // Centred in the toolbar like Safari; left-aligned in the sidebar,
        // where the field is narrow and the start of the address matters.
        if let Some(field) = ivars.address_field.get() {
            field.setAlignment(if width_constraints_active {
                objc2_app_kit::NSTextAlignment::Center
            } else {
                objc2_app_kit::NSTextAlignment::Natural
            });
        }
        for constraint in ivars.address_width_constraints.get().into_iter().flatten() {
            constraint.setActive(width_constraints_active);
        }
        match layout {
            TabLayout::Top => {
                *ivars.sidebar_downloads_button.borrow_mut() = None;
                window.setTitlebarAppearsTransparent(false);
                window
                    .setTitlebarSeparatorStyle(objc2_app_kit::NSTitlebarSeparatorStyle::Automatic);
                let toolbar =
                    toolbar::make_toolbar(layout, ProtocolObject::from_ref(self), self.mtm());
                window.setToolbar(Some(&toolbar));
            }
            TabLayout::Sidebar => {
                // Single toolbar: the controls live in the sidebar and the
                // page card runs up to the top of the window.
                window.setToolbar(None);
                window.setTitlebarAppearsTransparent(true);
                window.setTitlebarSeparatorStyle(objc2_app_kit::NSTitlebarSeparatorStyle::None);
                self.install_sidebar_controls();
            }
        }
        if was_floating {
            self.open_address_palette();
            if was_editing && let Some(field) = ivars.address_field.get() {
                window.makeFirstResponder(Some(field));
                unsafe { field.selectText(None) };
            }
        }
        self.refresh_now();
    }

    // MARK: Tabs

    /// A tab whose data lives in `store` (a container's), set up like the
    /// window's own tabs.
    fn make_tab_in_store(&self, store: &objc2_web_kit::WKWebsiteDataStore) -> Retained<WKWebView> {
        let mtm = self.mtm();
        let configuration = web_view_configuration::make_configuration(store, mtm);
        tab_audio::install(&configuration, mtm);
        site_style_views::install(&configuration, mtm);
        page_scroll::install(&configuration, mtm);
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::attach(&configuration);
        }
        self.make_tab(Some(&configuration))
    }

    /// Creates a web view wired to this controller. `configuration` is set
    /// when WebKit supplies one (pages opening a new window); otherwise the
    /// window's privacy configuration is used.
    fn make_tab(&self, configuration: Option<&WKWebViewConfiguration>) -> Retained<WKWebView> {
        let mtm = self.mtm();
        let own_configuration;
        let configuration = match configuration {
            Some(configuration) => configuration,
            None => {
                // The shown workspace's container, or the window's store.
                let store = self.data_store_for_container(&self.workspace_container(None));
                own_configuration = web_view_configuration::make_configuration(&store, mtm);
                // Per-tab mute and the playing-sound speaker. Pop-ups get
                // the configuration of the tab that opened them, which
                // already has it.
                tab_audio::install(&own_configuration, mtm);
                // Boosts and Zaps (decision 39).
                site_style_views::install(&own_configuration, mtm);
                page_scroll::install(&own_configuration, mtm);
                // Web extensions run in standard windows only.
                if self.ivars().mode == BrowsingMode::Standard {
                    extensions::attach(&own_configuration);
                }
                &own_configuration
            }
        };
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), INITIAL_WINDOW_SIZE);
        let web_view = unsafe {
            WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, configuration)
        };
        unsafe {
            web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(self)));
            web_view.setUIDelegate(Some(ProtocolObject::from_ref(self)));
            web_view.setAllowsBackForwardNavigationGestures(true);
            web_view.setAllowsMagnification(true);
            // Safari's Web Inspector, only for development builds.
            web_view.setInspectable(cfg!(debug_assertions));
        }
        web_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        for key_path in OBSERVED_KEY_PATHS {
            unsafe {
                web_view.addObserver_forKeyPath_options_context(
                    self,
                    &NSString::from_str(key_path),
                    NSKeyValueObservingOptions::New,
                    ptr::null_mut(),
                );
            }
        }
        // Idle time for tab sleeping counts from here until first shown.
        self.stamp_left(page_key(&web_view));
        web_view
    }

    /// Adds a tab at the end, selects it and loads `url` or focuses the
    /// address field.
    fn open_new_tab(&self, url: Option<&str>) {
        let tab = self.make_tab(None);
        self.ivars().tabs.borrow_mut().push_and_select(tab.clone());
        self.report_tab_opened(&tab);
        self.show_selected_tab();
        match url {
            Some(url) => self.load_in_selected_tab(url),
            None => {
                // An empty tab shows the new tab page, with the cursor in
                // the address field ready for typing.
                let start = match self.ivars().mode {
                    BrowsingMode::Standard => internal_pages::START_URL,
                    BrowsingMode::Private => internal_pages::PRIVATE_START_URL,
                };
                self.load_in_selected_tab(start);
                self.focus_address();
            }
        }
    }

    fn close_tab_at(&self, index: usize) {
        let address = self
            .ivars()
            .tabs
            .borrow()
            .get(index)
            .and_then(|tab| self.address_to_keep(tab));
        if let Some(address) = address {
            self.remember_closed(address);
        }
        let closed = self.ivars().tabs.borrow_mut().close(index);
        match closed {
            Some(AfterClose::Closed(web_view)) => {
                self.release_web_view(&web_view);
                self.show_selected_tab();
            }
            Some(AfterClose::ClosedLast(web_view)) => {
                self.release_web_view(&web_view);
                // Closing the last tab closes the window, like Safari.
                if let Some(window) = self.ivars().window.get() {
                    window.close();
                }
            }
            None => {}
        }
    }

    /// Puts the selected tab's web view into the page container.
    fn show_selected_tab(&self) {
        // A preview belongs to the tab it was opened from.
        self.close_glance_if_tab_changed();
        self.refresh_scroll_edge();
        let ivars = self.ivars();
        let (Some(container), Some(selected)) =
            (ivars.page_container.get(), self.selected_web_view())
        else {
            return;
        };
        let already_shown =
            unsafe { selected.superview() }.is_some_and(|parent| ptr::eq(&*parent, &**container));
        if !already_shown {
            if let Some(bar) = ivars.find_bar.get() {
                bar.hide();
            }
            if ivars.mode == BrowsingMode::Standard {
                extensions::tab_activated(&selected, self);
            }
        }
        self.note_tab_shown(&selected);
        for shown in self.shown_web_views() {
            self.wake_if_asleep(&shown);
        }
        // The selected tab alone, or its split group; the waiting note
        // stays on top. The page fills the card; `window_layout` keeps the
        // card below the toolbar and tab strip.
        let waiting_note = ivars
            .waiting_view
            .get()
            .map(|waiting| -> &NSView { &waiting.root });
        self.place_web_views(container, &self.shown_web_views(), waiting_note);

        // Show this tab's address before the field may take focus: once it
        // is being edited, refreshing leaves the text alone, and switching
        // to an empty tab would keep the previous tab's address.
        self.refresh_address_field();
        if let Some(window) = ivars.window.get() {
            // The new tab page counts as empty: focus goes to the address.
            let has_page =
                unsafe { selected.URL() }.is_some_and(|url| !internal_pages::is_start_page(&url));
            if has_page {
                window.makeFirstResponder(Some(&selected));
            } else {
                self.focus_address();
            }
        }
        self.refresh_now();
    }

    /// Detaches everything that points back at this controller before the
    /// web view is released.
    fn release_web_view(&self, web_view: &WKWebView) {
        HELD_LOADS.with_borrow_mut(|held| held.retain(|(tab, _)| !ptr::eq(&**tab, web_view)));
        self.forget_in_split(web_view);
        self.forget_custom_title(web_view);
        self.forget_sleep(web_view);
        self.forget_folder_membership(web_view);
        self.forget_pinned_state(web_view);
        self.forget_readable(web_view);
        self.ivars()
            .scrolled_pages
            .borrow_mut()
            .remove(&page_key(web_view));
        self.ivars()
            .recent_tabs
            .borrow_mut()
            .retain(|key| *key != page_key(web_view));
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::tab_closed(web_view, false);
        }
        self.ivars().reader_pages.borrow_mut().forget(web_view);
        self.ivars()
            .password_pages
            .borrow_mut()
            .remove(&page_key(web_view));
        self.ivars().error_pages.borrow_mut().forget(web_view);
        self.ivars()
            .tab_audio
            .borrow_mut()
            .forget(page_key(web_view));
        for key_path in OBSERVED_KEY_PATHS {
            unsafe { web_view.removeObserver_forKeyPath(self, &NSString::from_str(key_path)) };
        }
        unsafe {
            web_view.stopLoading();
            web_view.setNavigationDelegate(None);
            web_view.setUIDelegate(None);
        }
        web_view.removeFromSuperview();
    }

    fn selected_web_view(&self) -> Option<Retained<WKWebView>> {
        self.ivars().tabs.borrow().selected().cloned()
    }

    // MARK: Navigation and address field

    /// Loads an already resolved URL string. Invalid URLs are ignored; the
    /// address field keeps what the user typed so they can fix it.
    fn load_in_selected_tab(&self, url: &str) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
            return;
        };
        // Loads started here come from the user (address field, menus,
        // launch arguments), so internal pages may open.
        self.ivars()
            .trusted_internal_load
            .set(internal_pages::is_internal_url(&url));
        unsafe { web_view.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    }

    fn open_sidebar_bookmark_node(&self, sender: &NSButton) {
        let id = sender.tag() as library::NodeId;
        let node = self
            .ivars()
            .sidebar_bookmarks
            .borrow()
            .iter()
            .find(|node| node.id == id)
            .cloned();
        let Some(node) = node else { return };
        match (&node.kind, &node.url) {
            (library::NodeKind::Bookmark, Some(url)) => self.load_in_selected_tab(url),
            _ => {
                let menu = crate::app::library_menus::menu_for_nodes(
                    &node.title,
                    &node.children,
                    self.mtm(),
                );
                let below_row = NSPoint::new(0.0, sender.bounds().size.height + 4.0);
                menu.popUpMenuPositioningItem_atLocation_inView(None, below_row, Some(sender));
            }
        }
    }

    /// Called after bookmarks or history change elsewhere (bookmarks page,
    /// Add Bookmark sheet) so every sidebar shows the new state.
    pub fn library_did_change() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            controller.schedule_refresh();
        }
    }

    // MARK: Reader

    fn shows_reader(&self, web_view: &WKWebView) -> bool {
        self.ivars().reader_pages.borrow().is_active(web_view)
    }

    fn toggle_reader_for_selected_tab(&self) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let original = self
            .ivars()
            .reader_pages
            .borrow_mut()
            .take_active(&web_view);
        if let Some(original) = original {
            reader::hide(&web_view, &original);
            return;
        }
        let Some(original) = (unsafe { web_view.URL() }) else {
            return;
        };
        let controller = self.retain();
        let target = web_view.clone();
        reader::show(
            &web_view,
            self.mtm(),
            move || {
                controller
                    .ivars()
                    .reader_pages
                    .borrow_mut()
                    .mark_pending(&target, original.clone());
            },
            || NSBeep(),
        );
    }

    /// "Show Reader" turns into "Hide Reader" while the tab shows it.
    fn update_reader_menu_title(&self, item: &NSMenuItem) {
        if item.action() != Some(sel!(toggleReader:)) {
            return;
        }
        let showing = self
            .selected_web_view()
            .is_some_and(|web_view| self.shows_reader(&web_view));
        let title = if showing {
            Text::MenuHideReader
        } else {
            Text::MenuShowReader
        };
        item.setTitle(&NSString::from_str(text(title)));
    }

    /// Generated pages (reader, error) that just committed become active;
    /// any other commit means the tab moved on.
    fn update_page_overrides_on_commit(&self, web_view: &WKWebView) {
        self.ivars()
            .reader_pages
            .borrow_mut()
            .navigation_committed(web_view);
        self.ivars()
            .error_pages
            .borrow_mut()
            .navigation_committed(web_view);
    }

    // MARK: Pinned and muted tabs

    /// Pins an unpinned tab or unpins a pinned one.
    fn toggle_pinned(&self, index: usize) {
        let mut tabs = self.ivars().tabs.borrow_mut();
        let pinned = tabs.is_pinned(index);
        let moved_to = tabs.set_pinned(index, !pinned);
        drop(tabs);
        if let Some(position) = moved_to {
            // Homes and Essentials follow the pin (decision 42).
            self.pin_changed(position);
        }
        self.schedule_refresh();
    }

    /// Mutes a tab or unmutes it, in every frame that reported so far;
    /// frames that appear later ask for the state themselves.
    fn toggle_muted(&self, index: usize) {
        let Some(web_view) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let key = page_key(&web_view);
        let muted = !self.ivars().tab_audio.borrow().is_muted(key);
        let frames = self.ivars().tab_audio.borrow_mut().set_muted(key, muted);
        let world = tab_audio::content_world(self.mtm());
        let call = NSString::from_str(&tab_audio::set_muted_call(muted));
        for frame in frames {
            unsafe {
                web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                    &call,
                    Some(&frame),
                    &world,
                    None,
                );
            }
        }
        self.schedule_refresh();
    }

    /// A frame of `web_view` reported whether it is audible. Returns whether
    /// its tab is muted, which the script applies. Called by the shared
    /// message handler in `tab_audio`.
    fn tab_audio_reported(
        web_view: &WKWebView,
        report: tab_audio::AudioReport,
        frame: Retained<objc2_web_kit::WKFrameInfo>,
    ) -> bool {
        let owner = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| controller.index_of_web_view(web_view).is_some())
                .cloned()
        });
        let Some(controller) = owner else {
            return false;
        };
        let key = page_key(web_view);
        let before = controller.ivars().tab_audio.borrow().indicator(key);
        let muted = controller
            .ivars()
            .tab_audio
            .borrow_mut()
            .report(key, report, frame);
        if controller.ivars().tab_audio.borrow().indicator(key) != before {
            controller.schedule_refresh();
        }
        muted
    }

    /// Window menu titles that follow the selected tab: Pin/Unpin and
    /// Mute/Unmute.
    fn update_tab_menu_titles(&self, item: &NSMenuItem) {
        let action = item.action();
        let tabs = self.ivars().tabs.borrow();
        let Some(index) = tabs.selected_index() else {
            return;
        };
        if action == Some(sel!(togglePinSelectedTab:)) {
            let title = if tabs.is_pinned(index) {
                Text::MenuUnpinTab
            } else {
                Text::MenuPinTab
            };
            item.setTitle(&NSString::from_str(text(title)));
        } else if action == Some(sel!(toggleMuteSelectedTab:)) {
            let muted = tabs.selected().is_some_and(|web_view| {
                self.ivars().tab_audio.borrow().is_muted(page_key(web_view))
            });
            let title = if muted {
                Text::MenuUnmuteTab
            } else {
                Text::MenuMuteTab
            };
            item.setTitle(&NSString::from_str(text(title)));
        }
    }

    // MARK: Closed tabs and sessions

    /// The address worth reopening for a tab: the article behind a reader
    /// view, the address behind an error page, a page still waiting for
    /// protection, or simply the page. `None` for empty tabs.
    fn address_to_keep(&self, web_view: &WKWebView) -> Option<String> {
        let original = self
            .ivars()
            .reader_pages
            .borrow()
            .original(web_view)
            .or_else(|| self.ivars().error_pages.borrow().original(web_view));
        original
            .or_else(|| {
                self.page_url(web_view)
                    .filter(|url| !internal_pages::is_start_page(url))
            })
            .and_then(|url| url.absoluteString())
            .map(|address| address.to_string())
            .or_else(|| Self::held_address(web_view))
            .filter(|address| address != "about:blank")
    }

    /// Adds a closed tab to ⇧⌘T's list; private windows never do.
    fn remember_closed(&self, address: String) {
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        CLOSED_TABS.with_borrow_mut(|closed| {
            closed.push(address);
            if closed.len() > MAXIMUM_CLOSED_TABS {
                closed.remove(0);
            }
        });
    }

    // MARK: Site permissions

    /// Answers a camera/microphone request from the remembered decision, or
    /// asks the user (project decision 30, 7g).
    fn decide_media_permission(
        &self,
        origin: &WKSecurityOrigin,
        kind: WKMediaCaptureType,
        decision_handler: block2::RcBlock<dyn Fn(WKPermissionDecision)>,
    ) {
        let host = unsafe { origin.host() }.to_string();
        let site = content_blocking::site_key(&host);
        let (capabilities, question): (&[Capability], Text) = if kind == WKMediaCaptureType::Camera
        {
            (&[Capability::Camera], Text::PermissionCamera)
        } else if kind == WKMediaCaptureType::Microphone {
            (&[Capability::Microphone], Text::PermissionMicrophone)
        } else {
            (
                &[Capability::Camera, Capability::Microphone],
                Text::PermissionCameraAndMicrophone,
            )
        };
        let saved: Vec<Option<Decision>> = capabilities
            .iter()
            .map(|capability| settings::media_permission(&site, *capability))
            .collect();
        match site_permissions::combined(&saved) {
            Some(Decision::Allow) => return decision_handler.call((WKPermissionDecision::Grant,)),
            Some(Decision::Deny) => return decision_handler.call((WKPermissionDecision::Deny,)),
            None => {}
        }
        let Some(window) = self.ivars().window.get() else {
            return decision_handler.call((WKPermissionDecision::Deny,));
        };
        let capabilities = capabilities.to_vec();
        let question = text(question).replace("{site}", &site);
        let can_remember = self.ivars().mode == BrowsingMode::Standard;
        page_dialogs::show_permission_request(
            window,
            &question,
            can_remember,
            move |allowed, remember| {
                let decision = if allowed {
                    Decision::Allow
                } else {
                    Decision::Deny
                };
                if remember {
                    for capability in &capabilities {
                        settings::set_media_permission(&site, *capability, Some(decision));
                    }
                }
                let answer = if allowed {
                    WKPermissionDecision::Grant
                } else {
                    WKPermissionDecision::Deny
                };
                decision_handler.call((answer,));
            },
            self.mtm(),
        );
    }

    /// Location requests: refused at once by default; with "Ask" in
    /// Settings they work like camera requests.
    fn decide_location_permission(
        &self,
        origin: &WKSecurityOrigin,
        decision_handler: block2::RcBlock<dyn Fn(WKPermissionDecision)>,
    ) {
        if !settings::location_requests_allowed() {
            return decision_handler.call((WKPermissionDecision::Deny,));
        }
        let site = content_blocking::site_key(&unsafe { origin.host() }.to_string());
        match settings::media_permission(&site, Capability::Location) {
            Some(Decision::Allow) => return decision_handler.call((WKPermissionDecision::Grant,)),
            Some(Decision::Deny) => return decision_handler.call((WKPermissionDecision::Deny,)),
            None => {}
        }
        let Some(window) = self.ivars().window.get() else {
            return decision_handler.call((WKPermissionDecision::Deny,));
        };
        let question = text(Text::PermissionLocation).replace("{site}", &site);
        let can_remember = self.ivars().mode == BrowsingMode::Standard;
        page_dialogs::show_permission_request(
            window,
            &question,
            can_remember,
            move |allowed, remember| {
                if remember {
                    let decision = if allowed {
                        Decision::Allow
                    } else {
                        Decision::Deny
                    };
                    settings::set_media_permission(&site, Capability::Location, Some(decision));
                }
                let answer = if allowed {
                    WKPermissionDecision::Grant
                } else {
                    WKPermissionDecision::Deny
                };
                decision_handler.call((answer,));
            },
            self.mtm(),
        );
    }

    // MARK: Site login

    /// Asks for credentials when a site uses HTTP Basic, Digest or NTLM
    /// authentication. Credentials last for this session only.
    fn answer_authentication_challenge(
        &self,
        challenge: &NSURLAuthenticationChallenge,
        completion_handler: block2::RcBlock<
            dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
        >,
    ) {
        let challenge = unwrap_forwarding_proxy(challenge);
        let space = challenge.protectionSpace();
        let previous_failures = challenge.previousFailureCount();
        let method = space.authenticationMethod();
        let asks_for_password = unsafe {
            [
                NSURLAuthenticationMethodHTTPBasic,
                NSURLAuthenticationMethodHTTPDigest,
                NSURLAuthenticationMethodNTLM,
                NSURLAuthenticationMethodDefault,
            ]
        }
        .iter()
        .any(|candidate| method.isEqualToString(candidate));
        let window = self.ivars().window.get();
        let (true, Some(window)) = (asks_for_password, window) else {
            return completion_handler.call((
                NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                ptr::null_mut(),
            ));
        };
        let request = page_dialogs::LoginRequest {
            site: space.host().to_string(),
            realm: space.realm().map(|realm| realm.to_string()),
            failed_before: previous_failures > 0,
            insecure: !space.receivesCredentialSecurely(),
        };
        page_dialogs::show_login(
            window,
            &request,
            move |answer| match answer {
                Some((user, password)) => {
                    let credential = NSURLCredential::credentialWithUser_password_persistence(
                        &NSString::from_str(&user),
                        &NSString::from_str(&password),
                        NSURLCredentialPersistence::ForSession,
                    );
                    completion_handler.call((
                        NSURLSessionAuthChallengeDisposition::UseCredential,
                        Retained::as_ptr(&credential).cast_mut(),
                    ));
                }
                // The site's own "unauthorised" page is shown.
                None => completion_handler.call((
                    NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                    ptr::null_mut(),
                )),
            },
            self.mtm(),
        );
    }

    // MARK: File upload

    /// Shows an open sheet for a file input and hands the chosen files to
    /// the page (nothing when cancelled).
    fn choose_files_for_upload(
        &self,
        parameters: &WKOpenPanelParameters,
        completion_handler: block2::RcBlock<dyn Fn(*mut NSArray<NSURL>)>,
    ) {
        let Some(window) = self.ivars().window.get() else {
            return completion_handler.call((ptr::null_mut(),));
        };
        let panel = objc2_app_kit::NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(unsafe { parameters.allowsDirectories() });
        panel.setAllowsMultipleSelection(unsafe { parameters.allowsMultipleSelection() });
        panel.setPrompt(Some(&NSString::from_str(text(Text::PanelChoose))));
        let chosen = panel.clone();
        let done = block2::RcBlock::new(move |response: isize| {
            if response == objc2_app_kit::NSModalResponseOK {
                let urls = chosen.URLs();
                completion_handler.call((Retained::as_ptr(&urls).cast_mut(),));
            } else {
                completion_handler.call((ptr::null_mut(),));
            }
        });
        panel.beginSheetModalForWindow_completionHandler(window, &done);
    }

    // MARK: Zoom

    /// Applies `step` to the selected tab's zoom and remembers the result
    /// for its site (standard windows only).
    fn change_zoom(&self, step: impl Fn(f64) -> f64) {
        let Some(web_view) = self.selected_web_view() else {
            return;
        };
        let level = step(unsafe { web_view.pageZoom() });
        unsafe { web_view.setPageZoom(level) };
        if self.ivars().mode == BrowsingMode::Standard
            && let Some(site) = site_of(&web_view)
        {
            settings::set_page_zoom(&site, level);
        }
    }

    /// Restores the saved zoom when a tab arrives on a site.
    fn apply_saved_zoom(&self, web_view: &WKWebView) {
        let level = site_of(web_view)
            .and_then(|site| settings::page_zoom(&site))
            .map_or(zoom::ACTUAL_SIZE, zoom::sanitize);
        if (unsafe { web_view.pageZoom() } - level).abs() > f64::EPSILON {
            unsafe { web_view.setPageZoom(level) };
        }
    }

    // MARK: Find in page

    fn is_find_field(&self, notification: &NSNotification) -> bool {
        let Some(bar) = self.ivars().find_bar.get() else {
            return false;
        };
        notification.object().is_some_and(|object| {
            let field: &AnyObject = &bar.field;
            ptr::eq(&*object, field)
        })
    }

    /// Searches the selected tab with the bar's text, opening the bar if
    /// needed (⌘G with the bar closed).
    fn find(&self, backwards: bool) {
        let (Some(bar), Some(web_view)) = (self.ivars().find_bar.get(), self.selected_web_view())
        else {
            return;
        };
        if !bar.is_visible() {
            bar.show();
        }
        bar.search(&web_view, backwards, self.mtm());
    }

    fn close_find_bar(&self) {
        let Some(bar) = self.ivars().find_bar.get() else {
            return;
        };
        bar.hide();
        if let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    /// Enter: next match; ⇧Enter: previous; Esc: close the bar.
    fn handle_find_field_command(&self, command: Sel) -> bool {
        if command == sel!(insertNewline:) {
            let shift_held = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .is_some_and(|event| {
                    event
                        .modifierFlags()
                        .contains(objc2_app_kit::NSEventModifierFlags::Shift)
                });
            self.find(shift_held);
            return true;
        }
        if command == sel!(cancelOperation:) {
            self.close_find_bar();
            return true;
        }
        false
    }

    // MARK: Loading and errors

    /// Shows an explanation page for a failed page load, unless the
    /// "failure" is a cancellation wong or the user caused.
    fn show_failure(&self, web_view: &WKWebView, error: &NSError) {
        let domain = error.domain().to_string();
        let handling = error_page::classify(&domain, error.code());
        let error_page::FailureHandling::ShowPage(kind) = handling else {
            return;
        };
        let failing = error
            .userInfo()
            .objectForKey(&NSString::from_str("NSErrorFailingURLKey"))
            .and_then(|object| object.downcast::<NSURL>().ok());
        let Some(failing) = failing else {
            return;
        };
        let address = failing
            .absoluteString()
            .map(|address| address.to_string())
            .unwrap_or_default();
        let host = failing
            .host()
            .map(|host| host.to_string())
            .unwrap_or_else(|| address.clone());
        let detail = error.localizedDescription().to_string();
        let html = error_page::render(kind, &address, &host, &detail);
        self.ivars()
            .error_pages
            .borrow_mut()
            .mark_pending(web_view, failing.clone());
        unsafe { web_view.loadHTMLString_baseURL(&NSString::from_str(&html), Some(&failing)) };
    }

    /// Updates the progress bar and the Reload/Stop button for the selected
    /// tab. Called often while a page loads, so it touches nothing else.
    fn refresh_loading_state(&self) {
        let selected = self.selected_web_view();
        let loading = selected
            .as_ref()
            .is_some_and(|web_view| unsafe { web_view.isLoading() });
        let progress = selected
            .as_ref()
            .map_or(0.0, |web_view| unsafe { web_view.estimatedProgress() });

        if let (Some((bar, width)), Some(container)) = (
            self.ivars().loading_bar.get(),
            self.ivars().page_container.get(),
        ) {
            bar.setHidden(!loading);
            // Never empty while loading, so the bar shows something at once.
            width.setConstant(container.bounds().size.width * progress.max(0.08));
        }

        self.refresh_sidebar_controls();
        if let Some(item) = self.ivars().reload_item.borrow().as_ref() {
            let (symbol, label, action) = reload_look(loading);
            let label = NSString::from_str(text(label));
            item.setToolTip(Some(&label));
            item.setImage(
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(symbol),
                    Some(&label),
                )
                .as_deref(),
            );
            unsafe { item.setAction(Some(action)) };
        }
    }

    // MARK: Address field suggestions

    /// Loads `url` in the selected tab, closes the suggestions and hands
    /// focus to the page so arrow keys and space scroll it.
    fn open_from_address_field(&self, url: &str) {
        self.hide_suggestions();
        if self.open_in_routed_workspace(url) {
            return;
        }
        self.load_in_selected_tab(url);
        if let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    fn update_suggestions(&self) {
        let (Some(window), Some(field)) =
            (self.ivars().window.get(), self.ivars().address_field.get())
        else {
            return;
        };
        let typed = field.stringValue().to_string();
        // Matching menu commands first (decision 42), then pages.
        let mut items = self.command_suggestions(&typed);
        let pages = library::with_library(|library| {
            library.suggestions(
                &typed,
                library::now(),
                address_suggestions::MAXIMUM_SUGGESTIONS,
            )
        })
        .unwrap_or_default();
        items.extend(pages);
        items.truncate(address_suggestions::MAXIMUM_SUGGESTIONS);
        if let Some(suggestions) = self.ivars().suggestions.borrow_mut().as_mut() {
            suggestions.show(items, field, window, self);
        }
    }

    /// Menu commands matching what was typed, as suggestions.
    fn command_suggestions(&self, typed: &str) -> Vec<library::Suggestion> {
        let entries: Vec<crate::app::menu_shortcuts::Entry> =
            crate::app::menu_shortcuts::entries(self.mtm())
                .into_iter()
                .filter(|entry| entry.enabled)
                .collect();
        let titles: Vec<String> = entries.iter().map(|entry| entry.title.clone()).collect();
        crate::model::command_palette::best_matches(typed, &titles)
            .into_iter()
            .map(|index| {
                let entry = &entries[index];
                let shortcut = entry
                    .current
                    .as_ref()
                    .map(|shortcut| format!("  {}", shortcut.display()))
                    .unwrap_or_default();
                library::Suggestion {
                    title: entry.title.clone(),
                    detail: format!("{}{shortcut}", entry.menu),
                    command: Some(entry.command.clone()),
                    ..library::Suggestion::default()
                }
            })
            .collect()
    }

    /// A suggestion was chosen: a page opens, a command runs (with the
    /// address field put back and the page focused, so the command acts
    /// on the window as a menu would).
    fn choose_suggestion(&self, item: &library::Suggestion) {
        let Some(command) = &item.command else {
            self.open_from_address_field(&item.url);
            return;
        };
        self.hide_suggestions();
        self.close_address_palette();
        self.refresh_address_field();
        if let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&web_view));
        }
        crate::app::menu_shortcuts::perform(command, self.mtm());
    }

    fn hide_suggestions(&self) {
        if let Some(suggestions) = self.ivars().suggestions.borrow_mut().as_mut() {
            suggestions.hide();
        }
    }

    fn handle_address_field_command(&self, command: Sel) -> bool {
        let visible = self
            .ivars()
            .suggestions
            .borrow()
            .as_ref()
            .is_some_and(|list| list.is_visible());
        if !visible {
            return false;
        }
        if command == sel!(moveDown:) || command == sel!(moveUp:) {
            let step = if command == sel!(moveDown:) { 1 } else { -1 };
            if let Some(suggestions) = self.ivars().suggestions.borrow_mut().as_mut() {
                suggestions.move_selection(step, self);
            }
            return true;
        }
        if command == sel!(insertNewline:) {
            let chosen = self
                .ivars()
                .suggestions
                .borrow()
                .as_ref()
                .and_then(|list| list.selected().cloned());
            if let Some(item) = chosen {
                self.choose_suggestion(&item);
                return true;
            }
            return false;
        }
        if command == sel!(cancelOperation:) {
            self.hide_suggestions();
            return true;
        }
        false
    }

    /// Switches to the tab already showing the internal page at `url`, or
    /// opens it in a new tab.
    fn show_internal_page(&self, url: &str) {
        let page_host = NSURL::URLWithString(&NSString::from_str(url)).and_then(|url| url.host());
        let existing = self.ivars().tabs.borrow().position(|web_view| {
            unsafe { web_view.URL() }.is_some_and(|shown| {
                internal_pages::is_internal_url(&shown) && shown.host() == page_host
            })
        });
        match existing {
            Some(index) => {
                self.ivars().tabs.borrow_mut().select(index);
                self.show_selected_tab();
                if let Some(web_view) = self.selected_web_view() {
                    unsafe { web_view.reload() };
                }
            }
            None => self.open_new_tab(Some(url)),
        }
    }

    /// Navigation policy for every request a tab makes:
    /// - attaches or drops the blocking rules for the destination site;
    /// - keeps websites from opening `wong://` pages;
    /// - sends ⌘-click and middle-click to a background tab.
    fn decide_navigation(
        &self,
        web_view: &WKWebView,
        action: &WKNavigationAction,
    ) -> WKNavigationActionPolicy {
        let request = unsafe { action.request() };
        let destination = request.URL();

        if destination
            .as_deref()
            .is_some_and(internal_pages::is_internal_url)
            && !self.may_open_internal_page(action)
        {
            return WKNavigationActionPolicy::Cancel;
        }
        // The new tab page's search field (decision 43): focus the real one.
        if destination
            .as_deref()
            .is_some_and(internal_pages::is_focus_address)
        {
            self.focus_address();
            return WKNavigationActionPolicy::Cancel;
        }
        // The empty new tab page's Import Bookmarks… (decision 45); the page
        // shows the new favourites afterwards.
        if destination
            .as_deref()
            .is_some_and(internal_pages::is_import_bookmarks)
        {
            crate::ui::dialogs::library_dialogs::run_import_bookmarks(self.mtm());
            unsafe { web_view.reload() };
            return WKNavigationActionPolicy::Cancel;
        }

        let is_web_page = destination
            .as_ref()
            .and_then(|url| url.scheme())
            .is_some_and(|scheme| {
                matches!(
                    scheme.to_string().to_ascii_lowercase().as_str(),
                    "http" | "https"
                )
            });
        if is_web_page
            && is_main_frame_navigation(action)
            && content_blocking::state() == content_blocking::ProtectionState::Starting
        {
            // Hold the page until blocking is ready instead of loading it
            // unprotected.
            HELD_LOADS.with_borrow_mut(|held| {
                held.retain(|(tab, _)| !ptr::eq(&**tab, web_view));
                held.push((web_view.retain(), request.clone()));
            });
            self.schedule_refresh();
            return WKNavigationActionPolicy::Cancel;
        }

        if is_main_frame_navigation(action) {
            // Before the page starts loading.
            let host = destination
                .as_ref()
                .and_then(|url| url.host())
                .map(|host| host.to_string());
            let controller = unsafe { web_view.configuration().userContentController() };
            content_blocking::configure_for_host(&controller, host.as_deref());
        }

        if unsafe { action.shouldPerformDownload() } {
            return WKNavigationActionPolicy::Download;
        }

        if opens_glance(action) {
            self.open_glance(&request);
            return WKNavigationActionPolicy::Cancel;
        }

        if opens_in_background_tab(action) {
            let tab = self.make_tab(None);
            unsafe { tab.loadRequest(&request) };
            self.ivars()
                .tabs
                .borrow_mut()
                .insert_after_selected(tab.clone(), false);
            self.report_tab_opened(&tab);
            self.schedule_refresh();
            return WKNavigationActionPolicy::Cancel;
        }
        WKNavigationActionPolicy::Allow
    }

    /// Internal pages open when wong asked for them, when moving through
    /// history, or from another internal page; never from a website.
    fn may_open_internal_page(&self, action: &WKNavigationAction) -> bool {
        if self.ivars().trusted_internal_load.replace(false) {
            return true;
        }
        let navigation_type = unsafe { action.navigationType() };
        if navigation_type == WKNavigationType::BackForward
            || navigation_type == WKNavigationType::Reload
        {
            return true;
        }
        unsafe { action.sourceFrame() }
            .and_then(|frame| unsafe { frame.request() }.URL())
            .is_some_and(|source| internal_pages::is_internal_url(&source))
    }

    // MARK: History

    /// Adds a finished page load to the history. Private windows and wong's
    /// own pages are never recorded.
    fn record_visit(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Private
            || self.shows_reader(web_view)
            || self.ivars().error_pages.borrow().is_active(web_view)
        {
            return;
        }
        let Some(url) = web_page_url(web_view) else {
            return;
        };
        let title = unsafe { web_view.title() }
            .map(|title| title.to_string())
            .unwrap_or_default();
        library::with_library(|library| library.record_visit(&url, &title, library::now()));
    }

    /// Keeps the latest visit's title current when a page changes it.
    fn record_title(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        let (Some(url), Some(title)) = (web_page_url(web_view), unsafe { web_view.title() }) else {
            return;
        };
        let title = title.to_string();
        if !title.trim().is_empty() {
            library::with_library(|library| library.update_latest_title(&url, &title));
        }
    }

    /// Moves keyboard focus to the address field and selects its text, so
    /// typing replaces the current address.
    /// ⌘L, new tabs: edit the address in the floating address bar.
    fn focus_address(&self) {
        self.open_address_palette();
        if let (Some(window), Some(field)) =
            (self.ivars().window.get(), self.ivars().address_field.get())
        {
            if let Some(address_field) = field.downcast_ref::<address_field::AddressField>() {
                address_field.show_full_form();
            }
            window.makeFirstResponder(Some(field));
            unsafe { field.selectText(None) };
        }
    }

    // MARK: Floating address bar

    fn open_address_palette(&self) {
        let ivars = self.ivars();
        let (Some(palette), Some(container), Some(field)) = (
            ivars.address_palette.get(),
            ivars.address_container.get(),
            ivars.address_field.get(),
        ) else {
            return;
        };
        if palette.is_open() {
            return;
        }
        for constraint in ivars.address_width_constraints.get().into_iter().flatten() {
            constraint.setActive(false);
        }
        palette.open(container);
        field.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(
            address_palette::FLOATING_FONT_SIZE,
        )));
        field.setAlignment(objc2_app_kit::NSTextAlignment::Natural);
    }

    /// Puts the address field back in the toolbar or sidebar after it
    /// floated. Called when editing ends.
    fn close_address_palette(&self) {
        let ivars = self.ivars();
        let (Some(palette), Some(container), Some(field)) = (
            ivars.address_palette.get(),
            ivars.address_container.get(),
            ivars.address_field.get(),
        ) else {
            return;
        };
        if !palette.is_open() {
            return;
        }
        palette.close();
        container.removeFromSuperview();
        field.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(
            objc2_app_kit::NSFont::systemFontSize(),
        )));
        match ivars.layout.get() {
            TabLayout::Sidebar => {
                if let Some(sidebar) = ivars.sidebar.get() {
                    sidebar
                        .controls
                        .address_row
                        .insertArrangedSubview_atIndex(container, 0);
                }
            }
            TabLayout::Top => {
                // Handing the view back to the existing toolbar item leaves
                // it blank; rebuilding the toolbar places it as at first.
                container.setTranslatesAutoresizingMaskIntoConstraints(true);
                self.apply_layout(TabLayout::Top);
            }
        }
        self.refresh_address_field();
    }

    // MARK: Compact mode

    fn reveal_floating_sidebar(&self) {
        if let (Some(window_layout), Some(window)) =
            (self.ivars().window_layout.get(), self.ivars().window.get())
        {
            window_layout.reveal_floating(window);
        }
        self.align_navigation_row();
    }

    /// Puts the sidebar's navigation row on the window buttons' centre
    /// line, a fixed gap right of the zoom button (decision 43), measured
    /// from the real buttons so it holds whatever size macOS gives them.
    fn align_navigation_row(&self) {
        const GAP_AFTER_WINDOW_BUTTONS: f64 = 12.0;
        let ivars = self.ivars();
        let (Some(window), Some(sidebar)) = (ivars.window.get(), ivars.sidebar.get()) else {
            return;
        };
        let Some(zoom) = window.standardWindowButton(objc2_app_kit::NSWindowButton::ZoomButton)
        else {
            return;
        };
        sidebar.root.layoutSubtreeIfNeeded();
        let in_window = zoom.convertRect_toView(zoom.bounds(), None);
        let in_sidebar = sidebar.root.convertRect_fromView(in_window, None);
        let centre_from_top = if sidebar.root.isFlipped() {
            in_sidebar.origin.y + in_sidebar.size.height / 2.0
        } else {
            sidebar.root.bounds().size.height - (in_sidebar.origin.y + in_sidebar.size.height / 2.0)
        };
        let leading = in_sidebar.origin.x + in_sidebar.size.width + GAP_AFTER_WINDOW_BUTTONS;
        // Sensible bounds, in case the buttons are hidden or not laid out.
        if (4.0..40.0).contains(&centre_from_top) && (40.0..140.0).contains(&leading) {
            sidebar
                .navigation_centre
                .setConstant(centre_from_top.round());
            sidebar.navigation_leading.setConstant(leading.round());
        }
    }

    /// Esc in the floating address bar, or in the address field of the
    /// floating sidebar (compact mode), with no suggestions open: gives the
    /// page the focus, which ends editing, puts the field back and lets the
    /// sidebar slide out.
    fn leave_floating_address_field(&self, command: Sel) -> bool {
        let ivars = self.ivars();
        let floating = ivars
            .window_layout
            .get()
            .is_some_and(|layout| layout.is_floating())
            || ivars
                .address_palette
                .get()
                .is_some_and(|palette| palette.is_open());
        if command != sel!(cancelOperation:) || !floating {
            return false;
        }
        if let (Some(window), Some(web_view)) = (ivars.window.get(), self.selected_web_view()) {
            window.makeFirstResponder(Some(&web_view));
        }
        true
    }

    /// Slides the floating sidebar out, unless the address field is being
    /// edited or the pointer is still over the sidebar.
    fn conceal_floating_sidebar_when_idle(&self) {
        let ivars = self.ivars();
        let (Some(window_layout), Some(window)) = (ivars.window_layout.get(), ivars.window.get())
        else {
            return;
        };
        let editing = ivars
            .address_field
            .get()
            .is_some_and(|field| field.currentEditor().is_some());
        if !editing && !window_layout.pointer_is_over_sidebar(window) {
            window_layout.conceal_floating(window);
        }
    }

    fn can_perform(&self, action: Option<objc2::runtime::Sel>) -> bool {
        let Some(action) = action else { return true };
        let selected = self.selected_web_view();
        if action == sel!(goBack:) {
            selected.is_some_and(|web_view| unsafe { web_view.canGoBack() })
        } else if action == sel!(goForward:) {
            selected.is_some_and(|web_view| unsafe { web_view.canGoForward() })
        } else if action == sel!(reopenClosedTab:) {
            Self::has_closed_tabs()
        } else if action == sel!(printPage:)
            || action == sel!(exportPDF:)
            || action == sel!(saveScreenshot:)
            || action == sel!(saveWholePageScreenshot:)
        {
            selected.is_some_and(|web_view| unsafe { web_view.URL() }.is_some())
        } else if action == sel!(stopLoading:) {
            selected.is_some_and(|web_view| unsafe { web_view.isLoading() })
        } else if action == sel!(toggleReader:) {
            selected.is_some_and(|web_view| web_page_url(&web_view).is_some())
        } else if action == sel!(addBookmark:)
            || action == sel!(copyPageAddress:)
            || action == sel!(copyPageAddressAsMarkdown:)
        {
            selected.is_some_and(|web_view| web_page_url(&web_view).is_some())
        } else if action == sel!(closeTab:) {
            // Off when ⌘W would do nothing: only pinned tabs are open.
            !matches!(
                self.ivars().tabs.borrow().close_shortcut(),
                Some(CloseShortcut::Stay) | None
            )
        } else if action == sel!(exportWorkspace:) {
            self.ivars().mode == BrowsingMode::Standard
        } else if action == sel!(exportSplitView:) {
            self.ivars().mode == BrowsingMode::Standard
                && self.ivars().split_group.borrow().len() > 1
        } else if action == sel!(showSiteInformation:) {
            selected.is_some_and(|web_view| site_of(&web_view).is_some())
        } else if action == sel!(toggleLibrary:) {
            self.ivars().layout.get() == TabLayout::Sidebar
        } else if action == sel!(showZappedElements:) {
            self.ivars().mode == BrowsingMode::Standard && self.has_zaps()
        } else if action == sel!(boostSite:) || action == sel!(zapElements:) {
            self.ivars().mode == BrowsingMode::Standard
                && self
                    .selected_web_view()
                    .and_then(|web_view| site_of(&web_view))
                    .is_some()
        } else if action == sel!(newWorkspace:)
            || action == sel!(editWorkspaceTheme:)
            || action == sel!(newLiveFolder:)
            || action == sel!(editWorkspace:)
            || action == sel!(nextWorkspace:)
            || action == sel!(previousWorkspace:)
        {
            self.ivars().mode == BrowsingMode::Standard
        } else if action == sel!(deleteWorkspace:) {
            self.ivars().mode == BrowsingMode::Standard && settings::workspaces().list.len() > 1
        } else if action == sel!(closeSplitView:) {
            self.shown_web_views().len() > 1
        } else if action == sel!(toggleCompactSidebar:) {
            self.ivars().layout.get() == TabLayout::Sidebar
        } else if action == sel!(selectNextTab:) || action == sel!(selectPreviousTab:) {
            self.ivars().tabs.borrow().len() > 1
        } else {
            true
        }
    }

    // MARK: Refreshing the interface

    /// Queues `refresh_now` for the next run loop pass. Used from delegate
    /// and observer callbacks, and so that a button is never removed while
    /// its own action is still running.
    fn schedule_refresh(&self) {
        if self.ivars().refresh_scheduled.replace(true) {
            return;
        }
        let none: Option<&AnyObject> = None;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(performScheduledRefresh),
                withObject: none,
                afterDelay: 0.0f64
            ];
        }
    }

    /// Brings tab pills, address field and window title in line with the
    /// tab list.
    fn refresh_now(&self) {
        let ivars = self.ivars();
        let workspaces = settings::workspaces();
        let shown_workspace = (ivars.mode == BrowsingMode::Standard).then(|| self.workspace_id());
        let move_targets: std::rc::Rc<Vec<(String, String)>> = std::rc::Rc::new(
            workspaces
                .list
                .iter()
                .filter(|workspace| Some(&workspace.id) != shown_workspace.as_ref())
                .filter(|_| shown_workspace.is_some())
                .map(|workspace| (workspace.id.clone(), workspace.name.clone()))
                .collect(),
        );
        let routes = settings::site_routes();
        // The shown workspace's theme or colour over the window background.
        if let Some(window_layout) = ivars.window_layout.get() {
            let tint = shown_workspace
                .as_deref()
                .and_then(|id| workspaces.get(id))
                .and_then(|workspace| match &workspace.theme {
                    Some(theme) => Some(window_layout::Tint::theme(theme)),
                    None if !workspace.color.is_empty() => Some(window_layout::Tint::single(
                        crate::ui::dialogs::container_ui::color(&workspace.color),
                        &workspace.color,
                    )),
                    None => None,
                });
            window_layout.set_tint(tint);
        }
        if let Some((bar, _)) = ivars.loading_bar.get() {
            bar.setFillColor(
                &self
                    .workspace_accent()
                    .unwrap_or_else(objc2_app_kit::NSColor::controlAccentColor),
            );
        }
        let route_choices: std::rc::Rc<Vec<(String, String)>> =
            std::rc::Rc::new(if shown_workspace.is_some() && workspaces.list.len() > 1 {
                workspaces
                    .list
                    .iter()
                    .map(|workspace| (workspace.id.clone(), workspace.name.clone()))
                    .collect()
            } else {
                Vec::new()
            });
        let multi_count = self.multi_selected_indices().len();
        let accent = self.workspace_accent();
        self.tidy_folders();
        let folder_summaries = self.folder_summaries();
        // Folders are drawn by the sidebar list only.
        let folder_choices = (ivars.layout.get() == TabLayout::Sidebar)
            .then(|| std::rc::Rc::new(self.shown_folder_choices()));
        let summaries: Vec<TabSummary> = {
            let tabs = ivars.tabs.borrow();
            let audio = ivars.tab_audio.borrow();
            let selected = tabs.selected_index();
            tabs.iter()
                .enumerate()
                .map(|(index, web_view)| {
                    let title = self.display_title(web_view);
                    let host = self
                        .page_url(web_view)
                        .and_then(|url| url.host())
                        .map(|host| host.to_string());
                    let folder_id = self.folder_id_of(web_view);
                    TabSummary {
                        folder: folder_summaries.get(&folder_id).cloned(),
                        folder_choices: folder_choices
                            .as_ref()
                            .filter(|_| !tabs.is_pinned(index))
                            .map(std::rc::Rc::clone),
                        selection_count: if self.is_multi_selected(web_view) {
                            multi_count
                        } else {
                            0
                        },
                        is_sleeping: self.is_asleep(web_view),
                        badge: tab_views::pinned_badge(host.as_deref(), &title),
                        title,
                        // Every pane of a shown split view looks selected.
                        is_selected: Some(index) == selected || self.is_in_shown_split(web_view),
                        can_split: self.can_split_with(index),
                        is_pinned: tabs.is_pinned(index),
                        is_essential: self.is_essential(web_view),
                        accent: accent.clone(),
                        can_go_home: tabs.is_pinned(index) && self.has_left_home(web_view),
                        offers_essentials: ivars.mode == BrowsingMode::Standard,
                        audio: audio.indicator(page_key(web_view)),
                        icon: host.as_deref().and_then(|host| self.site_icon(host)),
                        move_targets: std::rc::Rc::clone(&move_targets),
                        route_choices: if host.is_some() {
                            std::rc::Rc::clone(&route_choices)
                        } else {
                            std::rc::Rc::new(Vec::new())
                        },
                        routed_to: host
                            .as_deref()
                            .and_then(|host| routes.workspace_for(host))
                            .map(str::to_string),
                    }
                })
                .collect()
        };

        let mtm = self.mtm();
        // Rebuilding the tab list would remove the rename field under the
        // typing; the list catches up when renaming ends.
        let rebuild_tabs = !self.is_renaming();
        match ivars.layout.get() {
            _ if !rebuild_tabs => {}
            TabLayout::Top => {
                if let Some(strip) = ivars.tab_strip.get() {
                    tab_views::rebuild(
                        &strip.stack,
                        &summaries,
                        NSUserInterfaceLayoutOrientation::Horizontal,
                        0,
                        self,
                        mtm,
                    );
                    self.reveal_new_rows(&strip.stack);
                    self.refresh_tab_strip_visibility();
                }
            }
            TabLayout::Sidebar => {
                if let Some(sidebar) = ivars.sidebar.get() {
                    // Pinned tabs come first in the tab list; they get the grid.
                    let pinned_count = ivars.tabs.borrow().pinned_count().min(summaries.len());
                    let (pinned, unpinned) = summaries.split_at(pinned_count);
                    tab_views::rebuild_pinned_grid(&sidebar.pinned_grid, pinned, self, mtm);
                    self.refresh_media_card(&sidebar.media_slot);
                    tab_views::rebuild_workspaces(
                        sidebar,
                        &workspaces.list,
                        shown_workspace.as_deref(),
                        self,
                        mtm,
                    );
                    tab_views::rebuild(
                        &sidebar.stack,
                        unpinned,
                        NSUserInterfaceLayoutOrientation::Vertical,
                        pinned_count,
                        self,
                        mtm,
                    );
                    self.refresh_live_folders(&sidebar.stack);
                    self.reveal_new_rows(&sidebar.root);
                    let bookmarks =
                        library::with_library(library::Library::bookmark_tree).unwrap_or_default();
                    tab_views::rebuild_bookmarks(sidebar, &bookmarks, self, mtm);
                    *ivars.sidebar_bookmarks.borrow_mut() = bookmarks;
                }
            }
        }

        self.refresh_address_field();
        self.refresh_window_title();
        self.refresh_address_shield();
        self.refresh_downloads_item();
        self.refresh_reader_item();
        self.refresh_sidebar_controls();
        self.refresh_waiting_view();
        self.refresh_loading_state();
        self.refresh_security_badge();
    }

    // MARK: Web extensions

    fn extension_ids(&self) -> Vec<String> {
        if self.ivars().mode == BrowsingMode::Private {
            return Vec::new();
        }
        extensions::loaded()
            .into_iter()
            .map(|extension| extension.id)
            .collect()
    }

    /// A toolbar item holding the extension's button.
    fn make_extension_item(
        &self,
        identifier: &NSString,
        id: &str,
    ) -> Option<Retained<NSToolbarItem>> {
        let button = self.make_extension_button(id)?;
        let item =
            NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(self.mtm()), identifier);
        if let Some(name) = button.toolTip() {
            item.setLabel(&name);
        }
        item.setView(Some(&button));
        Some(item)
    }

    /// A button showing the extension's icon, remembered so its popup can
    /// open under it.
    fn make_extension_button(&self, id: &str) -> Option<Retained<NSButton>> {
        let mtm = self.mtm();
        let extension = extensions::loaded()
            .into_iter()
            .find(|extension| extension.id == id)?;
        let image = extension.icon.or_else(|| {
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("puzzlepiece.extension"),
                None,
            )
        })?;
        let button = unsafe {
            NSButton::buttonWithImage_target_action(
                &image,
                Some(self),
                Some(sel!(extensionActionClicked:)),
                mtm,
            )
        };
        button.setBordered(false);
        button.setToolTip(Some(&NSString::from_str(&extension.name)));
        button.setIdentifier(Some(&NSString::from_str(id)));
        objc2_app_kit::NSAccessibility::setAccessibilityLabel(
            &*button,
            Some(&NSString::from_str(&extension.name)),
        );
        self.ivars()
            .extension_buttons
            .borrow_mut()
            .insert(id.to_string(), button.clone());
        Some(button)
    }

    /// The toolbar button of extension `id`, to show its popup under.
    pub fn extension_button(&self, id: &str) -> Option<Retained<NSButton>> {
        self.ivars().extension_buttons.borrow().get(id).cloned()
    }

    fn report_tab_opened(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::tab_opened(web_view, self);
        }
    }

    fn report_tab_changed(&self, web_view: &WKWebView) {
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::tab_changed(web_view, self);
        }
    }

    /// Open standard windows (extensions never see private windows).
    pub fn standard_windows() -> Vec<Retained<BrowserWindowController>> {
        OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .filter(|controller| controller.ivars().mode == BrowsingMode::Standard)
                .cloned()
                .collect()
        })
    }

    /// The key standard window, or the last opened one.
    pub fn front_standard_window() -> Option<Retained<BrowserWindowController>> {
        let windows = Self::standard_windows();
        windows
            .iter()
            .find(|controller| {
                controller
                    .ivars()
                    .window
                    .get()
                    .is_some_and(|window| window.isKeyWindow())
            })
            .or_else(|| windows.last())
            .cloned()
    }

    /// An extension opens a tab: in the front standard window, or a new one.
    /// `extension_page` is the extension's own web view configuration when
    /// `address` is one of its `webkit-extension://` pages: WebKit only
    /// loads those in web views made from it (they stay blank otherwise).
    pub fn open_tab_for_extension(
        address: Option<&str>,
        extension_page: Option<&WKWebViewConfiguration>,
        mtm: MainThreadMarker,
    ) -> Option<Retained<extensions::ExtensionTab>> {
        let window = match Self::front_standard_window() {
            Some(window) => window,
            None => {
                Self::open(BrowsingMode::Standard, &[], mtm);
                Self::front_standard_window()?
            }
        };
        match (address, extension_page) {
            (Some(address), Some(configuration)) => {
                window.open_tab_with_configuration(address, configuration)
            }
            _ => window.open_new_tab(address),
        }
        let web_view = window.selected_web_view()?;
        Some(extensions::tab_for(&web_view, &window))
    }

    /// A new selected tab built from `configuration` (an extension's page).
    fn open_tab_with_configuration(&self, address: &str, configuration: &WKWebViewConfiguration) {
        let tab = self.make_tab(Some(configuration));
        self.ivars().tabs.borrow_mut().push_and_select(tab.clone());
        self.report_tab_opened(&tab);
        self.show_selected_tab();
        self.load_in_selected_tab(address);
    }

    /// A new standard window for an extension (`windows.create`), with one
    /// tab per address, or the new tab page when there are none. Addresses
    /// are loaded as given (they may be the extension's own pages), not
    /// resolved like typed text.
    pub fn open_window_for_extension(
        addresses: &[String],
        configuration_for: impl Fn(&str) -> Option<Retained<WKWebViewConfiguration>>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        Self::open(BrowsingMode::Standard, &[], mtm);
        let window = OPEN_WINDOWS
            .with_borrow(|windows| windows.last().cloned())
            .expect("a window was just opened");
        if !addresses.is_empty() {
            for address in addresses {
                match configuration_for(address) {
                    Some(configuration) => {
                        window.open_tab_with_configuration(address, &configuration)
                    }
                    None => window.open_new_tab(Some(address)),
                }
            }
            // Drop the new tab page the window opened with.
            window.close_tab_at(0);
            window.ivars().tabs.borrow_mut().select(0);
            window.show_selected_tab();
        }
        window
    }

    pub fn index_of_web_view(&self, web_view: &WKWebView) -> Option<usize> {
        self.ivars()
            .tabs
            .borrow()
            .position(|tab| ptr::eq(&**tab, web_view))
    }

    pub fn is_selected_web_view(&self, web_view: &WKWebView) -> bool {
        self.selected_web_view()
            .is_some_and(|selected| ptr::eq(&*selected, web_view))
    }

    pub fn select_web_view(&self, web_view: &WKWebView) {
        if let Some(index) = self.index_of_web_view(web_view) {
            self.ivars().tabs.borrow_mut().select(index);
            self.show_selected_tab();
        }
    }

    pub fn close_web_view(&self, web_view: &WKWebView) {
        if let Some(index) = self.index_of_web_view(web_view) {
            self.close_tab_at(index);
        }
    }

    // MARK: Insecure pages

    /// Whether the selected tab shows a page over plain http.
    fn selected_page_is_insecure(&self) -> Option<Retained<WKWebView>> {
        let web_view = self.selected_web_view()?;
        let url = unsafe { web_view.URL() }?;
        let insecure = url
            .scheme()
            .is_some_and(|scheme| scheme.to_string().eq_ignore_ascii_case("http"));
        insecure.then_some(web_view)
    }

    /// Shows the badge on http pages; red when the page has a password field.
    fn refresh_security_badge(&self) {
        let Some(badge) = self.ivars().security_badge.get() else {
            return;
        };
        match self.selected_page_is_insecure() {
            Some(web_view) => {
                let has_password = self
                    .ivars()
                    .password_pages
                    .borrow()
                    .contains(&page_key(&web_view));
                let color = if has_password {
                    objc2_app_kit::NSColor::systemRedColor()
                } else {
                    objc2_app_kit::NSColor::secondaryLabelColor()
                };
                badge.setContentTintColor(Some(&color));
                badge.setTitle(&NSString::from_str(text(Text::SecurityNotSecure)));
                badge.setHidden(false);
            }
            None => badge.setHidden(true),
        }
    }

    /// After an http page loads, checks (in WebKit's client content world,
    /// out of the page's reach) whether it has a password field.
    fn check_insecure_password_field(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        self.ivars().password_pages.borrow_mut().remove(&key);
        let is_http = unsafe { web_view.URL() }
            .and_then(|url| url.scheme())
            .is_some_and(|scheme| scheme.to_string().eq_ignore_ascii_case("http"));
        if !is_http {
            return;
        }
        let controller = self.retain();
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let found = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<objc2_foundation::NSNumber>())
                    .is_some_and(|number| number.boolValue());
                if found {
                    controller.ivars().password_pages.borrow_mut().insert(key);
                    controller.refresh_security_badge();
                }
            });
        let world = unsafe { objc2_web_kit::WKContentWorld::defaultClientWorld(self.mtm()) };
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(
                    "return document.querySelector('input[type=password]') !== null;",
                ),
                None,
                None,
                &world,
                Some(&completion),
            );
        }
    }

    // MARK: Site icons

    fn site_icon(&self, host: &str) -> Option<Retained<NSImage>> {
        self.ivars()
            .site_icons
            .borrow()
            .get(host)
            .cloned()
            .flatten()
    }

    /// Loads the icon of the page in `web_view` once per host: asks the page
    /// which icons it declares, picks one on the same site and loads that
    /// file through the page's own web view (see `site_icons`).
    fn load_site_icon(&self, web_view: &WKWebView) {
        let Some(url) = web_page_url(web_view) else {
            return;
        };
        let Some(host) = NSURL::URLWithString(&NSString::from_str(&url))
            .and_then(|url| url.host())
            .map(|host| host.to_string())
        else {
            return;
        };
        {
            let mut icons = self.ivars().site_icons.borrow_mut();
            if icons.contains_key(&host) {
                return;
            }
            // Marks the host as tried, so later loads do not ask again.
            icons.insert(host.clone(), None);
        }
        let controller = self.retain();
        let page = web_view.retain();
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let declared = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .and_then(|json| serde_json::from_str(&json.to_string()).ok());
                let chosen = declared
                    .as_ref()
                    .and_then(|declared| site_icons::choose_icon(&host, declared));
                if let Some(icon_url) = chosen {
                    controller.load_icon_file(&page, &host, &icon_url);
                }
            });
        let world = unsafe { objc2_web_kit::WKContentWorld::defaultClientWorld(self.mtm()) };
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(site_icons::DECLARED_ICONS_SCRIPT),
                None,
                None,
                &world,
                Some(&completion),
            );
        }
    }

    /// Second step of `load_site_icon`: fetches `icon_url` inside the page
    /// and keeps the image for `host`.
    fn load_icon_file(&self, web_view: &WKWebView, host: &str, icon_url: &str) {
        let controller = self.retain();
        let host = host.to_string();
        let completion =
            block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes a valid object or null.
                let bytes = unsafe { result.as_ref() }
                    .and_then(|object| object.downcast_ref::<NSString>())
                    .and_then(|base64| site_icons::decode_base64(&base64.to_string()))
                    .filter(|bytes| bytes.len() <= site_icons::MAXIMUM_ICON_BYTES);
                let image = bytes.and_then(|bytes| {
                    let data = objc2_foundation::NSData::with_bytes(&bytes);
                    NSImage::initWithData(<NSImage as objc2::AllocAnyThread>::alloc(), &data)
                });
                if let Some(image) = image {
                    controller
                        .ivars()
                        .site_icons
                        .borrow_mut()
                        .insert(host.clone(), Some(image));
                    controller.schedule_refresh();
                }
            });
        let key = NSString::from_str("url");
        let value = NSString::from_str(icon_url);
        let arguments: Retained<objc2_foundation::NSDictionary<NSString, AnyObject>> =
            objc2_foundation::NSDictionary::from_slices(&[&*key], &[value.as_ref()]);
        let world = unsafe { objc2_web_kit::WKContentWorld::defaultClientWorld(self.mtm()) };
        unsafe {
            web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(site_icons::LOAD_ICON_SCRIPT),
                Some(&arguments),
                None,
                &world,
                Some(&completion),
            );
        }
    }

    /// The sheet behind the badge.
    fn explain_insecure_page(&self) {
        let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_page_is_insecure())
        else {
            return;
        };
        let site = unsafe { web_view.URL() }
            .and_then(|url| url.host())
            .map(|host| host.to_string())
            .unwrap_or_default();
        let alert = objc2_app_kit::NSAlert::new(self.mtm());
        alert.setAlertStyle(objc2_app_kit::NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(
            &text(Text::SecurityTitle).replace("{site}", &site),
        ));
        let mut detail = text(Text::SecurityDetail).to_string();
        if self
            .ivars()
            .password_pages
            .borrow()
            .contains(&page_key(&web_view))
        {
            detail = format!("{detail}\n\n{}", text(Text::SecurityPasswordDetail));
        }
        alert.setInformativeText(&NSString::from_str(&detail));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogOK)));
        alert.beginSheetModalForWindow_completionHandler(window, None);
    }

    /// Shows the "getting protection ready" note while the selected tab's
    /// page is held back.
    fn refresh_waiting_view(&self) {
        let Some(waiting) = self.ivars().waiting_view.get() else {
            return;
        };
        let waiting_for_protection = self
            .selected_web_view()
            .is_some_and(|web_view| Self::held_address(&web_view).is_some());
        waiting.update_texts();
        waiting.set_visible(waiting_for_protection);
    }

    /// Filled page symbol and "Hide Reader" while the selected tab shows
    /// the reader view; outline and "Show Reader" otherwise.
    fn refresh_reader_item(&self) {
        let Some(item) = self.ivars().reader_item.borrow().clone() else {
            return;
        };
        let (symbol, tip) = reader_look(self.selected_shows_reader());
        item.setHidden(!self.offers_reader());
        let tip = NSString::from_str(text(tip));
        item.setToolTip(Some(&tip));
        item.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(symbol),
                Some(&tip),
            )
            .as_deref(),
        );
    }

    fn refresh_downloads_item(&self) {
        let Some(item) = self.ivars().downloads_item.borrow().clone() else {
            return;
        };
        let summaries = downloads::summaries(self.mtm());
        toolbar::update_downloads_item(&item, &summaries, self, self.mtm());
    }

    fn shows_downloads(&self) -> bool {
        !downloads::summaries(self.mtm()).is_empty()
    }

    /// Called by the download manager after every change and while files
    /// download. Rebuilds the toolbar when the downloads button has to
    /// appear or disappear; otherwise only refreshes its menu.
    pub fn downloads_did_change() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            controller.refresh_library();
            let has_button = controller.ivars().downloads_item.borrow().is_some()
                || controller
                    .ivars()
                    .sidebar_downloads_button
                    .borrow()
                    .is_some();
            if has_button == controller.shows_downloads() {
                controller.refresh_downloads_item();
                controller.refresh_sidebar_controls();
            } else {
                // The toolbar delegate recreates the button if needed.
                *controller.ivars().downloads_item.borrow_mut() = None;
                controller.apply_layout(controller.ivars().layout.get());
            }
        }
    }

    /// Creates toolbar items for the toolbar delegate. The protection item is
    /// kept so `refresh_now` can update its symbol and menu.
    fn make_toolbar_item(&self, identifier: &NSString) -> Option<Retained<NSToolbarItem>> {
        if let Some(id) = identifier
            .to_string()
            .strip_prefix(extensions::TOOLBAR_IDENTIFIER_PREFIX)
        {
            return self.make_extension_item(identifier, id);
        }
        if identifier.to_string() == toolbar::RELOAD {
            let item = toolbar::make_item(identifier, self, None, self.mtm())?;
            *self.ivars().reload_item.borrow_mut() = Some(item.clone());
            return Some(item);
        }
        if identifier.to_string() == toolbar::READER {
            let item = toolbar::make_item(identifier, self, None, self.mtm())?;
            *self.ivars().reader_item.borrow_mut() = Some(item.clone());
            self.refresh_reader_item();
            return Some(item);
        }
        if identifier.to_string() == toolbar::DOWNLOADS {
            let item = toolbar::make_downloads_item(identifier, self.mtm());
            *self.ivars().downloads_item.borrow_mut() = Some(item.clone());
            self.refresh_downloads_item();
            return Some(Retained::into_super(item));
        }
        let address_view = self
            .ivars()
            .address_container
            .get()
            .map(|container| &***container);
        toolbar::make_item(identifier, self, address_view, self.mtm())
    }

    /// The protection state for the selected tab's site.
    fn protection_status(&self) -> toolbar::ProtectionStatus {
        let site = self
            .selected_web_view()
            .and_then(|web_view| site_of(&web_view));
        toolbar::ProtectionStatus {
            state: content_blocking::state(),
            disabled_for_site: site
                .as_deref()
                .is_some_and(settings::is_protection_disabled_for),
            site,
        }
    }

    // MARK: Sidebar controls (single toolbar)

    /// Puts the address field into the sidebar's address row and refills
    /// the accessory row (downloads, extensions).
    fn install_sidebar_controls(&self) {
        let ivars = self.ivars();
        let (Some(sidebar), Some(container)) = (ivars.sidebar.get(), ivars.address_container.get())
        else {
            return;
        };
        let controls = &sidebar.controls;
        controls
            .address_row
            .insertArrangedSubview_atIndex(container, 0);
        // The field takes the room the two buttons leave.
        container.setContentHuggingPriority_forOrientation(
            objc2_app_kit::NSLayoutPriorityDefaultLow,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );

        for view in controls.accessory_row.arrangedSubviews().iter() {
            view.removeFromSuperview();
        }
        ivars.extension_buttons.borrow_mut().clear();
        let downloads_button = self.shows_downloads().then(|| {
            sidebar_controls::icon_button(
                "arrow.down.circle",
                Text::ToolbarDownloads,
                sel!(showButtonMenu:),
                self,
                self.mtm(),
            )
        });
        if let Some(button) = &downloads_button {
            controls.accessory_row.addArrangedSubview(button);
        }
        *ivars.sidebar_downloads_button.borrow_mut() = downloads_button;
        for id in self.extension_ids() {
            if let Some(button) = self.make_extension_button(&id) {
                controls.accessory_row.addArrangedSubview(&button);
            }
        }
    }

    /// Symbols, labels, menus and enabled state of the sidebar's buttons,
    /// mirroring the toolbar items.
    fn refresh_sidebar_controls(&self) {
        let ivars = self.ivars();
        if ivars.layout.get() != TabLayout::Sidebar {
            return;
        }
        let Some(sidebar) = ivars.sidebar.get() else {
            return;
        };
        let controls = &sidebar.controls;
        let mtm = self.mtm();

        sidebar_controls::set_symbol(&controls.back, "chevron.left", text(Text::ToolbarBack));
        sidebar_controls::set_symbol(
            &controls.forward,
            "chevron.right",
            text(Text::ToolbarForward),
        );
        let (symbol, label, action) = reload_look(self.selected_is_loading());
        sidebar_controls::set_symbol(&controls.reload, symbol, text(label));
        unsafe { controls.reload.setAction(Some(action)) };
        let (symbol, label) = reader_look(self.selected_shows_reader());
        sidebar_controls::set_symbol(&controls.reader, symbol, text(label));
        for button in [
            &controls.back,
            &controls.forward,
            &controls.reload,
            &controls.reader,
        ] {
            button.setEnabled(self.can_perform(button.action()));
        }

        // Only pages that read like articles offer the reader (decision 43).
        controls.reader.setHidden(!self.offers_reader());

        if let Some(button) = ivars.sidebar_downloads_button.borrow().as_ref() {
            let summaries = downloads::summaries(mtm);
            let menu = toolbar::downloads_menu(&summaries, self, mtm);
            // SAFETY: as above, a plain NSMenu.
            unsafe { button.setMenu(Some(&menu)) };
        }
    }

    fn selected_is_loading(&self) -> bool {
        self.selected_web_view()
            .is_some_and(|web_view| unsafe { web_view.isLoading() })
    }

    fn selected_shows_reader(&self) -> bool {
        self.selected_web_view()
            .is_some_and(|web_view| self.shows_reader(&web_view))
    }

    fn refresh_address_field(&self) {
        let Some(field) = self.ivars().address_field.get() else {
            return;
        };
        let placeholder = match self.ivars().mode {
            BrowsingMode::Standard => text(Text::AddressPlaceholder),
            BrowsingMode::Private => text(Text::AddressPlaceholderPrivate),
        };
        field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
        // Do not overwrite text the user is in the middle of typing.
        if field.currentEditor().is_some() {
            return;
        }
        let selected = self.selected_web_view();
        let address = selected
            .as_ref()
            .and_then(|web_view| unsafe { web_view.URL() })
            .filter(|url| !internal_pages::is_start_page(url))
            .and_then(|url| url.absoluteString())
            .map(|address| address.to_string())
            .or_else(|| selected.as_deref().and_then(Self::held_address))
            .unwrap_or_default();
        match field.downcast_ref::<address_field::AddressField>() {
            Some(address_field) => address_field.set_address(&address),
            None => field.setStringValue(&NSString::from_str(&address)),
        }
        self.refresh_address_shield();
    }

    /// With tabs on top, the strip shows only from two tabs on, as in
    /// Safari: a single page needs no tab (decision 45). Focus mode hides it
    /// too.
    pub(super) fn refresh_tab_strip_visibility(&self) {
        let ivars = self.ivars();
        let Some(strip) = ivars.tab_strip.get() else {
            return;
        };
        let single = ivars.tabs.borrow().len() < 2;
        let hidden = self.is_focus_mode() || single;
        if strip.accessory.isHidden() != hidden {
            strip.accessory.setHidden(hidden);
        }
    }

    /// The shown workspace's colour for selections and outlines (decision
    /// 43): its theme's first colour, else its plain colour; `None` when it
    /// has neither, so the system's own colours stay.
    pub(super) fn workspace_accent(&self) -> Option<Retained<objc2_app_kit::NSColor>> {
        let workspace = settings::workspaces().get(&self.workspace_id()).cloned()?;
        if let Some((red, green, blue)) = workspace
            .theme
            .as_ref()
            .and_then(|theme| theme.components().first().copied())
        {
            return Some(objc2_app_kit::NSColor::colorWithSRGBRed_green_blue_alpha(
                red, green, blue, 1.0,
            ));
        }
        (!workspace.color.is_empty())
            .then(|| crate::ui::dialogs::container_ui::color(&workspace.color))
    }

    /// The shield badge in the address field: the protection state's
    /// symbol and its menu.
    fn refresh_address_shield(&self) {
        let Some(shield) = self.ivars().address_shield.get() else {
            return;
        };
        let status = self.protection_status();
        if let Some(field) = self.ivars().address_field.get().and_then(|field| {
            field
                .downcast_ref::<address_field::AddressField>()
                .map(|f| f.retain())
        }) {
            // Web pages only: the new tab page has no shield to show.
            let on_web_page = self
                .selected_web_view()
                .is_some_and(|web_view| web_page_url(&web_view).is_some());
            field.set_badge_wanted(on_web_page);
        }
        let look = toolbar::protection_look(&status, self, self.mtm());
        sidebar_controls::set_symbol(shield, look.symbol, text(look.headline));
        // SAFETY: the menu is a plain NSMenu owned by the button from now on.
        unsafe { shield.setMenu(Some(&look.menu)) };
    }

    fn refresh_window_title(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let page_title = self
            .selected_web_view()
            .map(|web_view| self.display_title(&web_view))
            .unwrap_or_else(|| text(Text::NewTabTitle).to_string());
        let title = match self.ivars().mode {
            BrowsingMode::Standard => page_title,
            BrowsingMode::Private => {
                format!("{page_title} · {}", text(Text::PrivateWindowTitleSuffix))
            }
        };
        window.setTitle(&NSString::from_str(&title));
    }

    // MARK: Closing

    /// Detaches every weak reference AppKit and WebKit hold to this
    /// controller, then drops the registry's strong reference. `keep_alive`
    /// stops the object from being freed while this method is still running.
    fn tear_down(&self) {
        let keep_alive = self.retain();
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::window_closed(self);
        }
        // A closed window's tabs can be reopened one by one with ⇧⌘T.
        let addresses: Vec<String> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter_map(|tab| self.address_to_keep(tab))
            .collect();
        for address in addresses {
            self.remember_closed(address);
        }
        let tabs = std::mem::take(&mut *self.ivars().tabs.borrow_mut());
        for web_view in tabs.iter() {
            self.release_web_view(web_view);
        }
        self.release_waiting_workspaces();
        if let Some(glance) = self.ivars().glance.borrow_mut().take() {
            self.release_web_view(&glance.web_view);
        }
        if let Some(window) = self.ivars().window.get() {
            if let Some(toolbar) = window.toolbar() {
                toolbar.setDelegate(None);
            }
            window.setDelegate(None);
        }
        unsafe {
            let _: () = msg_send![
                objc2::class!(NSObject),
                cancelPreviousPerformRequestsWithTarget: &*keep_alive
            ];
        }
        OPEN_WINDOWS.with_borrow_mut(|windows| {
            windows.retain(|controller| !ptr::eq(&**controller, &*keep_alive));
        });
        drop(keep_alive);
    }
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
        if let (Some(window), Some(web_view)) =
            (self.ivars().window.get(), self.selected_web_view())
        {
            window.makeFirstResponder(Some(&web_view));
        }
        true
    }
}

impl BrowserWindowController {
    /// The title button of the tab at `index` in the shown tab list.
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
    let address = || {
        unsafe { web_view.URL() }
            .and_then(|url| url.host())
            .map(|host| host.to_string())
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
fn should_download(response: &WKNavigationResponse) -> bool {
    if !unsafe { response.canShowMIMEType() } {
        return true;
    }
    let http = unsafe { response.response() }
        .downcast::<objc2_foundation::NSHTTPURLResponse>()
        .ok();
    http.and_then(|http| http.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition")))
        .is_some_and(|value| {
            value
                .to_string()
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("attachment")
        })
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
    matches!(scheme.as_str(), "http" | "https")
        .then(|| url.absoluteString().map(|url| url.to_string()))?
}

/// The protection settings key of the page a tab shows.
fn site_of(web_view: &WKWebView) -> Option<String> {
    let host = unsafe { web_view.URL() }?.host()?.to_string();
    Some(content_blocking::site_key(&host))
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
