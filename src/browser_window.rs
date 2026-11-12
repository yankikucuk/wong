//! One browser window: the `NSWindow`, its toolbar (back, forward, reload,
//! address field) and the `WKWebView` that shows the page.
//!
//! `BrowserWindowController` is an Objective-C class defined in Rust. It is
//! the window delegate (so it sits in the responder chain and receives menu
//! actions such as ⌘L and ⌘R), the toolbar delegate and the web view's
//! navigation delegate.
//!
//! Lifetime: AppKit only keeps weak references to delegates, so open
//! controllers are held in `OPEN_WINDOWS` until their window closes.

use std::cell::{OnceCell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSImage, NSTextField, NSToolbar, NSToolbarDelegate,
    NSToolbarFlexibleSpaceItemIdentifier, NSToolbarItem, NSWindow, NSWindowDelegate,
    NSWindowStyleMask, NSWindowToolbarStyle,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSCopying, NSNotification, NSPoint, NSRect, NSSize, NSString, NSURL,
    NSURLRequest,
};
use objc2_web_kit::{WKNavigation, WKNavigationDelegate, WKWebView};

use crate::address_input;
use crate::web_view_configuration::{self, BrowsingMode};

const INITIAL_WINDOW_SIZE: NSSize = NSSize::new(1280.0, 820.0);
const MINIMUM_WINDOW_SIZE: NSSize = NSSize::new(560.0, 400.0);
const ADDRESS_FIELD_MINIMUM_WIDTH: f64 = 280.0;
const ADDRESS_FIELD_PREFERRED_WIDTH: f64 = 560.0;

/// Toolbar item identifiers. Kept as plain strings; AppKit compares them by
/// value.
mod toolbar_item {
    pub const BACK: &str = "wong.toolbar.back";
    pub const FORWARD: &str = "wong.toolbar.forward";
    pub const RELOAD: &str = "wong.toolbar.reload";
    pub const ADDRESS: &str = "wong.toolbar.address";
}

thread_local! {
    /// Strong references to every open window controller. AppKit is
    /// main-thread only, so a thread-local is the natural owner.
    static OPEN_WINDOWS: RefCell<Vec<Retained<BrowserWindowController>>> = const { RefCell::new(Vec::new()) };
}

/// Instance variables of `BrowserWindowController`. The views are created
/// after the controller because they need it as their target and delegate,
/// hence `OnceCell`.
pub struct BrowserWindowState {
    mode: BrowsingMode,
    window: OnceCell<Retained<NSWindow>>,
    web_view: OnceCell<Retained<WKWebView>>,
    address_field: OnceCell<Retained<NSTextField>>,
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
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.release_from_registry();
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
            toolbar_layout()
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn toolbar_allowed_item_identifiers(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar_layout()
        }
    }

    unsafe impl WKNavigationDelegate for BrowserWindowController {
        /// The page's URL is final once the navigation commits; show it.
        #[unsafe(method(webView:didCommitNavigation:))]
        fn web_view_did_commit_navigation(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.show_current_address(web_view);
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn web_view_did_finish_navigation(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.show_current_address(web_view);
            self.show_current_title(web_view);
        }
    }

    impl BrowserWindowController {
        /// Enter in the address field.
        #[unsafe(method(navigateFromAddressField:))]
        fn navigate_from_address_field(&self, sender: &NSTextField) {
            let typed = sender.stringValue().to_string();
            if let Some(url) = address_input::resolve(&typed) {
                self.load(&url);
                // Hand focus to the page so arrow keys and space scroll it.
                if let (Some(window), Some(web_view)) = (self.ivars().window.get(), self.ivars().web_view.get()) {
                    window.makeFirstResponder(Some(web_view));
                }
            }
        }

        /// File > Open Location (⌘L).
        #[unsafe(method(focusAddressField:))]
        fn focus_address_field(&self, _sender: Option<&AnyObject>) {
            self.focus_address();
        }

        /// History > Back (⌘[) and the toolbar button.
        #[unsafe(method(goBack:))]
        fn go_back(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.ivars().web_view.get() {
                unsafe { web_view.goBack() };
            }
        }

        /// History > Forward (⌘]) and the toolbar button.
        #[unsafe(method(goForward:))]
        fn go_forward(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.ivars().web_view.get() {
                unsafe { web_view.goForward() };
            }
        }

        /// View > Reload Page (⌘R) and the toolbar button.
        #[unsafe(method(reloadPage:))]
        fn reload_page(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.ivars().web_view.get() {
                unsafe { web_view.reload() };
            }
        }
    }
);

impl BrowserWindowController {
    /// Opens a new browser window in the given mode and brings it to front.
    ///
    /// With `initial_input` the window starts loading it (resolved like typed
    /// address field text); without it the address field takes focus.
    pub fn open(mode: BrowsingMode, initial_input: Option<&str>, mtm: MainThreadMarker) {
        let controller = Self::new(mode, mtm);
        controller.build_window(mtm);
        if let Some(window) = controller.ivars().window.get() {
            window.makeKeyAndOrderFront(None);
        }
        match initial_input.and_then(address_input::resolve) {
            Some(url) => controller.load(&url),
            None => controller.focus_address(),
        }
        OPEN_WINDOWS.with_borrow_mut(|windows| windows.push(controller));
    }

    fn new(mode: BrowsingMode, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(BrowserWindowState {
            mode,
            window: OnceCell::new(),
            web_view: OnceCell::new(),
            address_field: OnceCell::new(),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn build_window(&self, mtm: MainThreadMarker) {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), INITIAL_WINDOW_SIZE);
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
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
        window.setMinSize(MINIMUM_WINDOW_SIZE);
        window.setTitle(&NSString::from_str(self.untitled_window_title()));
        // The page title already shows in the window menu and Mission
        // Control; the toolbar stays clean.
        window.setTitleVisibility(objc2_app_kit::NSWindowTitleVisibility::Hidden);
        window.setToolbarStyle(NSWindowToolbarStyle::Unified);
        window.setDelegate(Some(ProtocolObject::from_ref(self)));
        window.center();

        let configuration = web_view_configuration::make_configuration(self.ivars().mode, mtm);
        let web_view = unsafe {
            WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &configuration)
        };
        unsafe {
            web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(self)));
            web_view.setAllowsBackForwardNavigationGestures(true);
            web_view.setAllowsMagnification(true);
            // Safari's Web Inspector, only for development builds.
            web_view.setInspectable(cfg!(debug_assertions));
        }
        window.setContentView(Some(&web_view));

        let address_field = self.make_address_field(mtm);

        // Store the views before attaching the toolbar: AppKit asks the
        // delegate for items right away, and the address item needs the field.
        let _ = self.ivars().web_view.set(web_view);
        let _ = self.ivars().address_field.set(address_field);

        let toolbar = NSToolbar::initWithIdentifier(
            NSToolbar::alloc(mtm),
            &NSString::from_str("wong.browser"),
        );
        toolbar.setDelegate(Some(ProtocolObject::from_ref(self)));
        toolbar.setDisplayMode(objc2_app_kit::NSToolbarDisplayMode::IconOnly);
        toolbar.setCenteredItemIdentifiers(&objc2_foundation::NSSet::from_retained_slice(&[
            NSString::from_str(toolbar_item::ADDRESS),
        ]));
        window.setToolbar(Some(&toolbar));

        let _ = self.ivars().window.set(window);
    }

    fn make_address_field(&self, mtm: MainThreadMarker) -> Retained<NSTextField> {
        let field = NSTextField::new(mtm);
        let placeholder = match self.ivars().mode {
            BrowsingMode::Standard => "Search or enter address",
            BrowsingMode::Private => "Private · Search or enter address",
        };
        field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
        field.setBezelStyle(objc2_app_kit::NSTextFieldBezelStyle::RoundedBezel);
        field.setAlignment(objc2_app_kit::NSTextAlignment::Center);
        unsafe {
            field.setTarget(Some(self));
            field.setAction(Some(sel!(navigateFromAddressField:)));
        }
        // Only send the action on Enter, not when focus leaves the field.
        if let Some(cell) = field.cell() {
            cell.setSendsActionOnEndEditing(false);
        }

        let width = field.widthAnchor();
        width
            .constraintGreaterThanOrEqualToConstant(ADDRESS_FIELD_MINIMUM_WIDTH)
            .setActive(true);
        let preferred = width.constraintEqualToConstant(ADDRESS_FIELD_PREFERRED_WIDTH);
        // Lower than "required" so the field shrinks in narrow windows.
        preferred.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
        preferred.setActive(true);
        field
    }

    fn make_toolbar_item(&self, identifier: &NSString) -> Option<Retained<NSToolbarItem>> {
        let mtm = self.mtm();
        let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
        let identifier = identifier.to_string();

        let button = |symbol: &str, label: &str, action: Sel| {
            item.setLabel(&NSString::from_str(label));
            item.setToolTip(Some(&NSString::from_str(label)));
            item.setImage(
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(symbol),
                    Some(&NSString::from_str(label)),
                )
                .as_deref(),
            );
            item.setBordered(true);
            unsafe {
                item.setTarget(Some(self));
                item.setAction(Some(action));
            }
        };

        match identifier.as_str() {
            toolbar_item::BACK => button("chevron.left", "Back", sel!(goBack:)),
            toolbar_item::FORWARD => button("chevron.right", "Forward", sel!(goForward:)),
            toolbar_item::RELOAD => button("arrow.clockwise", "Reload", sel!(reloadPage:)),
            toolbar_item::ADDRESS => {
                item.setLabel(&NSString::from_str("Address"));
                item.setView(self.ivars().address_field.get().map(|field| &****field));
            }
            _ => return None,
        }
        Some(item)
    }

    /// Moves keyboard focus to the address field and selects its text, so
    /// typing replaces the current address.
    fn focus_address(&self) {
        if let (Some(window), Some(field)) =
            (self.ivars().window.get(), self.ivars().address_field.get())
        {
            window.makeFirstResponder(Some(field));
            unsafe { field.selectText(None) };
        }
    }

    /// Loads an already resolved URL string. Invalid URLs are ignored; the
    /// address field keeps what the user typed so they can fix it.
    fn load(&self, url: &str) {
        let Some(web_view) = self.ivars().web_view.get() else {
            return;
        };
        let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
            return;
        };
        let request = NSURLRequest::requestWithURL(&url);
        unsafe { web_view.loadRequest(&request) };
    }

    fn show_current_address(&self, web_view: &WKWebView) {
        let Some(field) = self.ivars().address_field.get() else {
            return;
        };
        // Do not overwrite text the user is in the middle of typing.
        if field.currentEditor().is_some() {
            return;
        }
        let address = unsafe { web_view.URL() }
            .and_then(|url| url.absoluteString())
            .map(|string| string.to_string())
            .unwrap_or_default();
        field.setStringValue(&NSString::from_str(&address));
    }

    fn show_current_title(&self, web_view: &WKWebView) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let title = unsafe { web_view.title() }
            .map(|title| title.to_string())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| self.untitled_window_title().to_string());
        window.setTitle(&NSString::from_str(&title));
    }

    fn untitled_window_title(&self) -> &'static str {
        match self.ivars().mode {
            BrowsingMode::Standard => "wong",
            BrowsingMode::Private => "wong · Private",
        }
    }

    /// Detaches the weak delegate references AppKit and WebKit hold, then
    /// drops the registry's strong reference. `keep_alive` stops the object
    /// from being freed while this method is still running.
    fn release_from_registry(&self) {
        let keep_alive = self.retain();
        if let Some(web_view) = self.ivars().web_view.get() {
            unsafe {
                web_view.stopLoading();
                web_view.setNavigationDelegate(None);
            }
        }
        if let Some(window) = self.ivars().window.get() {
            if let Some(toolbar) = window.toolbar() {
                toolbar.setDelegate(None);
            }
            window.setDelegate(None);
        }
        OPEN_WINDOWS.with_borrow_mut(|windows| {
            windows.retain(|controller| !std::ptr::eq(&**controller, &*keep_alive));
        });
        drop(keep_alive);
    }
}

/// The toolbar from left to right: navigation buttons, then the centred
/// address field.
fn toolbar_layout() -> Retained<NSArray<NSString>> {
    let flexible_space = unsafe { NSToolbarFlexibleSpaceItemIdentifier }.copy();
    NSArray::from_retained_slice(&[
        NSString::from_str(toolbar_item::BACK),
        NSString::from_str(toolbar_item::FORWARD),
        NSString::from_str(toolbar_item::RELOAD),
        flexible_space.clone(),
        NSString::from_str(toolbar_item::ADDRESS),
        flexible_space,
    ])
}
