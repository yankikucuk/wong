//! Web extensions (project decision 32, 8h), on WebKit's `WKWebExtension`
//! API (macOS 15.4 and later).
//!
//! - **Installing.** Settings > Extensions > Add Extension… takes a folder
//!   or `.zip` with a `manifest.json` (a Chrome or Firefox extension). wong
//!   copies it into its own folder (`registry`), shows what the extension
//!   asks for, and only loads it after the user agrees. Agreeing grants the
//!   permissions and sites the manifest lists; later requests for more go
//!   through `promptForPermissions…` and ask again. The sites shown and
//!   granted include those the extension's content scripts run on
//!   (`allRequestedMatchPatterns`), not only its declared host permissions.
//! - **Running.** One `WKWebExtensionController` is shared by every tab's
//!   configuration. Each extension gets a context whose identifier is its
//!   folder name, so its storage survives restarts. Extensions never see
//!   private windows (`hasAccessToPrivateData` stays off).
//! - **Tabs and windows.** WebKit asks for tabs and windows through
//!   protocols. Browser windows implement `WKWebExtensionWindow`
//!   themselves; every tab gets a small [`ExtensionTab`] object here. The
//!   window controller reports opened, closed, activated and changed tabs.
//! - **Toolbar.** Each loaded extension has a toolbar button; clicking it
//!   performs the extension's action, which may open its popup.
//! - **Options and windows.** Settings opens an extension's options page in
//!   a tab; `windows.create` opens a standard window (never a private one).
//! - **Extension pages** (background, popup, options) send the same
//!   Safari user agent as tabs; without it some extensions cannot tell
//!   which browser they run in and fail to start.
//! - **Native messaging.** wong has no helper apps: every native message
//!   is refused, after a pause so polling extensions cannot spin.

pub mod registry;

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ptr::NonNull;

use block2::{DynBlock, RcBlock};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSImage};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSCopying, NSDate, NSError, NSSet, NSString, NSURL, NSURLRequest,
};
use objc2_web_kit::{
    WKWebExtension, WKWebExtensionAction, WKWebExtensionContext,
    WKWebExtensionContextPermissionStatus, WKWebExtensionController,
    WKWebExtensionControllerConfiguration, WKWebExtensionControllerDelegate,
    WKWebExtensionMatchPattern, WKWebExtensionPermission, WKWebExtensionTab,
    WKWebExtensionTabChangedProperties, WKWebExtensionTabConfiguration, WKWebExtensionWindow,
    WKWebExtensionWindowConfiguration, WKWebView, WKWebViewConfiguration,
};

use crate::localization::{Text, text};
use crate::ui::browser_window::BrowserWindowController;

/// Toolbar item identifiers for extension buttons start with this.
pub const TOOLBAR_IDENTIFIER_PREFIX: &str = "wong.extension.";

/// Size of extension icons in the toolbar and in Settings.
const ICON_SIZE: f64 = 18.0;

thread_local! {
    static CONTROLLER: OnceCell<Retained<WKWebExtensionController>> = const { OnceCell::new() };
    static HOST: OnceCell<Retained<ExtensionHost>> = const { OnceCell::new() };
    /// Loaded contexts by extension id, in registry order.
    static CONTEXTS: RefCell<Vec<(String, Retained<WKWebExtensionContext>)>> = const { RefCell::new(Vec::new()) };
    /// One tab object per open web view, keyed by the web view's address.
    static TABS: RefCell<HashMap<usize, Retained<ExtensionTab>>> = RefCell::new(HashMap::new());
    /// Native messages waiting for their refusal; see
    /// [`NATIVE_MESSAGE_REFUSAL_DELAY`].
    static NATIVE_REPLIES: RefCell<VecDeque<NativeReply>> = const { RefCell::new(VecDeque::new()) };
}

/// WebKit's reply handler for one `runtime.sendNativeMessage` call: the
/// reply (always none here) or an error.
type NativeReply = RcBlock<dyn Fn(*mut AnyObject, *mut NSError)>;

/// How long wong waits before refusing a native message, in seconds.
///
/// wong has no helper apps, so `runtime.sendNativeMessage` always fails. An
/// immediate failure is dangerous: extensions written for Safari poll their
/// helper app in a loop and expect each reply to take a while. Bitwarden's
/// Safari code path runs `for (;;) await sendNativeMessage("sleep")`; with
/// instant refusals its extension process reached 11 GB and a full core in
/// 22 seconds, and its popup never loaded. A one-second pause turns such a
/// loop into one cheap message a second, and a failure nobody waits on long.
const NATIVE_MESSAGE_REFUSAL_DELAY: f64 = 1.0;

// MARK: Starting

/// Creates the shared controller and loads every enabled extension. Call
/// once at launch, before the first window opens.
pub fn start(mtm: MainThreadMarker) {
    let configuration = unsafe { WKWebExtensionControllerConfiguration::defaultConfiguration(mtm) };
    give_extension_pages_the_user_agent(&configuration);
    let controller = unsafe {
        WKWebExtensionController::initWithConfiguration(
            WKWebExtensionController::alloc(mtm),
            &configuration,
        )
    };
    let host = ExtensionHost::new(mtm);
    unsafe { controller.setDelegate(Some(ProtocolObject::from_ref(&*host))) };
    CONTROLLER.with(|cell| {
        let _ = cell.set(controller);
    });
    HOST.with(|cell| {
        let _ = cell.set(host);
    });

    let registry = registry::load(&registry::registry_path());
    for entry in registry.entries.iter().filter(|entry| entry.enabled) {
        let path = entry.resource_path(&registry::extensions_folder());
        let id = entry.id.clone();
        open_extension(&path, mtm, move |result| match result {
            Ok(extension) => load_context(&id, &extension, mtm),
            Err(message) => eprintln!("wong: could not load extension {id}: {message}"),
        });
    }
}

/// Extension pages (background, popup, options) are web views WebKit makes
/// from the controller configuration's `webViewConfiguration`. Without the
/// `Version/... Safari/...` suffix tabs carry, their `navigator.userAgent`
/// names no browser at all, and extensions that pick their code path from
/// it fail to start: Bitwarden's popup threw while choosing its device type
/// and spun forever. With the suffix they see what they would in Safari,
/// whose extension API this is.
fn give_extension_pages_the_user_agent(configuration: &WKWebExtensionControllerConfiguration) {
    let pages = unsafe { configuration.webViewConfiguration() };
    unsafe {
        pages.setApplicationNameForUserAgent(Some(&NSString::from_str(
            &crate::services::web_view_configuration::application_name_for_user_agent(),
        )));
    }
}

/// Gives a tab's configuration the shared controller (once `start` ran).
pub fn attach(configuration: &WKWebViewConfiguration) {
    CONTROLLER.with(|cell| {
        if let Some(controller) = cell.get() {
            unsafe { configuration.setWebExtensionController(Some(controller)) };
        }
    });
}

/// Reads an extension from disk (folder or zip) asynchronously.
fn open_extension(
    path: &std::path::Path,
    mtm: MainThreadMarker,
    done: impl FnOnce(Result<Retained<WKWebExtension>, String>) + 'static,
) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let done = RefCell::new(Some(done));
    let completion = RcBlock::new(move |extension: *mut WKWebExtension, error: *mut NSError| {
        let Some(done) = done.borrow_mut().take() else {
            return;
        };
        // SAFETY: WebKit passes a valid extension or error, or null.
        match unsafe { Retained::retain(extension) } {
            Some(extension) => done(Ok(extension)),
            None => {
                let message = unsafe { Retained::retain(error) }
                    .map(|error| error.localizedDescription().to_string())
                    .unwrap_or_default();
                done(Err(message))
            }
        }
    });
    unsafe {
        WKWebExtension::extensionWithResourceBaseURL_completionHandler(&url, &completion, mtm)
    };
}

/// Creates the extension's context, grants what the user agreed to at
/// install time, and loads it into the controller.
fn load_context(id: &str, extension: &WKWebExtension, mtm: MainThreadMarker) {
    let Some(controller) = CONTROLLER.with(|cell| cell.get().cloned()) else {
        return;
    };
    let context = unsafe {
        WKWebExtensionContext::initForExtension(WKWebExtensionContext::alloc(mtm), extension)
    };
    unsafe {
        // A stable identifier keeps the extension's storage across launches.
        context.setUniqueIdentifier(&NSString::from_str(id));
        context.setHasAccessToPrivateData(false);
        for permission in extension.requestedPermissions().iter() {
            context.setPermissionStatus_forPermission(
                WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                &permission,
            );
        }
        for pattern in extension.allRequestedMatchPatterns().iter() {
            context.setPermissionStatus_forMatchPattern(
                WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                &pattern,
            );
        }
        // Without this permission WebKit refuses `sendNativeMessage` at
        // once, without asking wong, and extensions that poll a helper
        // app spin (see `NATIVE_MESSAGE_REFUSAL_DELAY`). Granting it opens
        // nothing: wong has no helper apps and refuses every native
        // message itself, after a pause.
        if let Some(native_messaging) = objc2_web_kit::WKWebExtensionPermissionNativeMessaging {
            context.setPermissionStatus_forPermission(
                WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                native_messaging,
            );
        }
    }
    if let Err(error) = unsafe { controller.loadExtensionContext_error(&context) } {
        eprintln!(
            "wong: could not start extension {id}: {}",
            error.localizedDescription()
        );
        return;
    }
    CONTEXTS.with_borrow_mut(|contexts| {
        contexts.retain(|(existing, _)| existing != id);
        contexts.push((id.to_string(), context));
    });
    BrowserWindowController::apply_settings_to_all_windows();
}

fn unload_context(id: &str) {
    let context = CONTEXTS.with_borrow_mut(|contexts| {
        let index = contexts.iter().position(|(existing, _)| existing == id)?;
        Some(contexts.remove(index).1)
    });
    if let (Some(context), Some(controller)) =
        (context, CONTROLLER.with(|cell| cell.get().cloned()))
    {
        let _ = unsafe { controller.unloadExtensionContext_error(&context) };
    }
    BrowserWindowController::apply_settings_to_all_windows();
}

// MARK: What windows and Settings show

/// A loaded extension as the toolbar and Settings show it.
pub struct LoadedExtension {
    pub id: String,
    pub name: String,
    pub icon: Option<Retained<NSImage>>,
}

/// Loaded extensions in install order.
pub fn loaded() -> Vec<LoadedExtension> {
    CONTEXTS.with_borrow(|contexts| {
        contexts
            .iter()
            .map(|(id, context)| {
                let extension = unsafe { context.webExtension() };
                LoadedExtension {
                    id: id.clone(),
                    name: unsafe { extension.displayName() }
                        .map(|name| name.to_string())
                        .unwrap_or_else(|| id.clone()),
                    icon: unsafe {
                        extension.iconForSize(objc2_foundation::NSSize::new(ICON_SIZE, ICON_SIZE))
                    },
                }
            })
            .collect()
    })
}

/// An installed extension as Settings lists it (loaded or not).
pub struct InstalledExtension {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Whether the loaded extension declares an options page
    /// (`options_ui` or `options_page` in its manifest).
    pub has_options: bool,
}

pub fn installed() -> Vec<InstalledExtension> {
    let loaded = loaded();
    registry::load(&registry::registry_path())
        .entries
        .into_iter()
        .map(|entry| InstalledExtension {
            name: loaded
                .iter()
                .find(|extension| extension.id == entry.id)
                .map(|extension| extension.name.clone())
                .unwrap_or_else(|| entry.file_name.clone()),
            has_options: entry.enabled && options_page_url(&entry.id).is_some(),
            id: entry.id,
            enabled: entry.enabled,
        })
        .collect()
}

fn context_for(id: &str) -> Option<Retained<WKWebExtensionContext>> {
    CONTEXTS.with_borrow(|contexts| {
        contexts
            .iter()
            .find(|(existing, _)| existing == id)
            .map(|(_, context)| context.clone())
    })
}

/// The `webkit-extension://` address of a loaded extension's options page.
fn options_page_url(id: &str) -> Option<Retained<NSURL>> {
    context_for(id).and_then(|context| unsafe { context.optionsPageURL() })
}

/// The error handed back when wong declines an extension's request.
fn declined_error() -> Retained<NSError> {
    NSError::new(1, &NSString::from_str("wong.extensions.declined"))
}

/// The error a native message gets: wong has no helper app to answer it.
fn no_native_app_error() -> Retained<NSError> {
    NSError::new(1, &NSString::from_str("wong.extensions.noNativeApp"))
}

/// The context's web view configuration when `address` is one of its own
/// `webkit-extension://` pages, which WebKit loads only in web views made
/// from that configuration.
fn configuration_for_page(
    context: &WKWebExtensionContext,
    address: &str,
) -> Option<Retained<WKWebViewConfiguration>> {
    let base = unsafe { context.baseURL() }.absoluteString()?.to_string();
    if address.starts_with(&base) {
        unsafe { context.webViewConfiguration() }
    } else {
        None
    }
}

/// Opens the extension's options page in a new tab of the front standard
/// window (Settings > Extensions > Options…). Extensions asking through
/// `runtime.openOptionsPage()` reach the same place: WebKit opens the page
/// through `openNewTab` when the host has no options handler.
pub fn open_options(id: &str, mtm: MainThreadMarker) {
    let Some(context) = context_for(id) else {
        return;
    };
    let address = unsafe { context.optionsPageURL() }
        .and_then(|url| url.absoluteString())
        .map(|address| address.to_string());
    if let Some(address) = address {
        let configuration = configuration_for_page(&context, &address);
        BrowserWindowController::open_tab_for_extension(
            Some(&address),
            configuration.as_deref(),
            mtm,
        );
    }
}

/// The extension's toolbar button was clicked in a tab.
pub fn perform_action(id: &str, web_view: &WKWebView, window: &BrowserWindowController) {
    let context = CONTEXTS.with_borrow(|contexts| {
        contexts
            .iter()
            .find(|(existing, _)| existing == id)
            .map(|(_, context)| context.clone())
    });
    if let Some(context) = context {
        let tab = tab_for(web_view, window);
        unsafe { context.performActionForTab(Some(ProtocolObject::from_ref(&*tab))) };
    }
}

// MARK: Installing and managing

/// Settings > Add Extension…: picks a folder or zip, copies it, asks the
/// user to agree to its permissions, then loads it.
pub fn install_with_panel(mtm: MainThreadMarker) {
    let panel = objc2_app_kit::NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(true);
    panel.setCanChooseDirectories(true);
    panel.setAllowsMultipleSelection(false);
    if panel.runModal() != objc2_app_kit::NSModalResponseOK {
        return;
    }
    let Some(source) = panel
        .URL()
        .and_then(|url| url.path())
        .map(|path| std::path::PathBuf::from(path.to_string()))
    else {
        return;
    };

    let id = registry::new_id();
    let folder = registry::extensions_folder().join(&id);
    let file_name = match registry::copy_into(&source, &folder) {
        Ok(name) => name,
        Err(error) => return show_failure(&error.to_string(), mtm),
    };
    let copied = folder.join(&file_name);
    open_extension(&copied, mtm, move |result| {
        let extension = match result {
            Ok(extension) => extension,
            Err(message) => {
                let _ = std::fs::remove_dir_all(&folder);
                return show_failure(&message, mtm);
            }
        };
        if !confirm_install(&extension, mtm) {
            let _ = std::fs::remove_dir_all(&folder);
            return;
        }
        let path = registry::registry_path();
        let mut installed = registry::load(&path);
        installed.add(registry::ExtensionEntry {
            id: id.clone(),
            file_name,
            enabled: true,
        });
        if let Err(error) = registry::save(&path, &installed) {
            eprintln!("wong: could not save the extension list: {error}");
        }
        load_context(&id, &extension, mtm);
        crate::ui::settings_window::refresh_if_created();
    });
}

/// Turns an installed extension on or off.
pub fn set_enabled(id: &str, enabled: bool, mtm: MainThreadMarker) {
    let path = registry::registry_path();
    let mut installed = registry::load(&path);
    installed.set_enabled(id, enabled);
    let _ = registry::save(&path, &installed);
    if !enabled {
        return unload_context(id);
    }
    if let Some(entry) = installed.get(id).cloned() {
        let resource = entry.resource_path(&registry::extensions_folder());
        open_extension(&resource, mtm, move |result| {
            if let Ok(extension) = result {
                load_context(&entry.id, &extension, mtm);
            }
        });
    }
}

/// Uninstalls an extension and deletes its files.
pub fn remove(id: &str) {
    // The id becomes a folder that is deleted recursively; see
    // `registry::ExtensionEntry::is_safe`.
    if !registry::is_safe_id(id) {
        return;
    }
    unload_context(id);
    let path = registry::registry_path();
    let mut installed = registry::load(&path);
    if installed.remove(id).is_some() {
        let _ = registry::save(&path, &installed);
        let _ = std::fs::remove_dir_all(registry::extensions_folder().join(id));
    }
}

/// Shows what the extension asks for and returns whether the user agreed.
fn confirm_install(extension: &WKWebExtension, mtm: MainThreadMarker) -> bool {
    let name = unsafe { extension.displayName() }
        .map(|name| name.to_string())
        .unwrap_or_default();
    let permissions: Vec<String> = unsafe { extension.requestedPermissions() }
        .iter()
        .map(|permission| permission.to_string())
        .collect();
    let sites: Vec<String> = unsafe { extension.allRequestedMatchPatterns() }
        .iter()
        .map(|pattern| unsafe { pattern.string() }.to_string())
        .collect();

    let mut details = Vec::new();
    if !permissions.is_empty() {
        details.push(
            text(Text::ExtensionInstallPermissions)
                .replace("{permissions}", &permissions.join(", ")),
        );
    }
    if !sites.is_empty() {
        details.push(text(Text::ExtensionInstallSites).replace("{sites}", &sites.join(", ")));
    }
    if details.is_empty() {
        details.push(text(Text::ExtensionInstallNone).to_string());
    }
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(
        &text(Text::ExtensionInstallTitle).replace("{name}", &name),
    ));
    alert.setInformativeText(&NSString::from_str(&details.join("\n\n")));
    if let Some(icon) = unsafe { extension.iconForSize(objc2_foundation::NSSize::new(64.0, 64.0)) }
    {
        unsafe { alert.setIcon(Some(&icon)) };
    }
    alert.addButtonWithTitle(&NSString::from_str(text(Text::ExtensionAdd)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
    alert.runModal() == NSAlertFirstButtonReturn
}

fn show_failure(message: &str, mtm: MainThreadMarker) {
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(text(Text::ExtensionLoadFailed)));
    alert.setInformativeText(&NSString::from_str(message));
    alert.runModal();
}

// MARK: Tabs reported by the window controller

/// The tab object WebKit uses for `web_view`, created on first use.
pub fn tab_for(web_view: &WKWebView, window: &BrowserWindowController) -> Retained<ExtensionTab> {
    let key = web_view as *const WKWebView as usize;
    TABS.with_borrow_mut(|tabs| {
        tabs.entry(key)
            .or_insert_with(|| ExtensionTab::new(web_view, window, window.mtm()))
            .clone()
    })
}

fn with_controller(action: impl FnOnce(&WKWebExtensionController)) {
    CONTROLLER.with(|cell| {
        if let Some(controller) = cell.get() {
            action(controller);
        }
    });
}

pub fn tab_opened(web_view: &WKWebView, window: &BrowserWindowController) {
    let tab = tab_for(web_view, window);
    with_controller(|controller| unsafe { controller.didOpenTab(ProtocolObject::from_ref(&*tab)) });
}

pub fn tab_closed(web_view: &WKWebView, window_is_closing: bool) {
    let key = web_view as *const WKWebView as usize;
    if let Some(tab) = TABS.with_borrow_mut(|tabs| tabs.remove(&key)) {
        with_controller(|controller| unsafe {
            controller
                .didCloseTab_windowIsClosing(ProtocolObject::from_ref(&*tab), window_is_closing)
        });
    }
}

pub fn tab_activated(web_view: &WKWebView, window: &BrowserWindowController) {
    let tab = tab_for(web_view, window);
    with_controller(|controller| unsafe {
        controller.didActivateTab_previousActiveTab(ProtocolObject::from_ref(&*tab), None)
    });
}

/// The tab's address, title or loading state changed.
pub fn tab_changed(web_view: &WKWebView, window: &BrowserWindowController) {
    let tab = tab_for(web_view, window);
    let changed = WKWebExtensionTabChangedProperties::URL
        | WKWebExtensionTabChangedProperties::Title
        | WKWebExtensionTabChangedProperties::Loading;
    with_controller(|controller| unsafe {
        controller.didChangeTabProperties_forTab(changed, ProtocolObject::from_ref(&*tab))
    });
}

pub fn window_opened(window: &BrowserWindowController) {
    with_controller(|controller| unsafe {
        controller.didOpenWindow(ProtocolObject::from_ref(window))
    });
}

pub fn window_closed(window: &BrowserWindowController) {
    with_controller(|controller| unsafe {
        controller.didCloseWindow(ProtocolObject::from_ref(window))
    });
}

pub fn window_focused(window: &BrowserWindowController) {
    with_controller(|controller| unsafe {
        controller.didFocusWindow(Some(ProtocolObject::from_ref(window)))
    });
}

/// What WebKit expects as the index of a tab that is in no window:
/// `NSNotFound`, which is `NSIntegerMax` (not the largest unsigned
/// value, which reads as -1 on the other side).
const NOT_IN_A_WINDOW: usize = isize::MAX as usize;

// MARK: The tab object

/// Instance variables of [`ExtensionTab`]: weak, because the window owns
/// both the web view and itself.
pub struct ExtensionTabState {
    web_view: Weak<WKWebView>,
    window: Weak<BrowserWindowController>,
}

define_class!(
    /// One browser tab as WebKit's extension API sees it.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongExtensionTab"]
    #[ivars = ExtensionTabState]
    pub struct ExtensionTab;

    unsafe impl NSObjectProtocol for ExtensionTab {}

    unsafe impl WKWebExtensionTab for ExtensionTab {
        #[unsafe(method_id(windowForWebExtensionContext:))]
        fn window_for_context(
            &self,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            self.ivars()
                .window
                .load()
                .map(ProtocolObject::from_retained)
        }

        #[unsafe(method(indexInWindowForWebExtensionContext:))]
        fn index_in_window(&self, _context: &WKWebExtensionContext) -> usize {
            match (self.ivars().window.load(), self.ivars().web_view.load()) {
                (Some(window), Some(web_view)) => window
                    .index_of_web_view(&web_view)
                    .unwrap_or(NOT_IN_A_WINDOW),
                _ => NOT_IN_A_WINDOW,
            }
        }

        #[unsafe(method_id(webViewForWebExtensionContext:))]
        fn web_view_for_context(
            &self,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<WKWebView>> {
            self.ivars().web_view.load()
        }

        #[unsafe(method_id(titleForWebExtensionContext:))]
        fn title_for_context(
            &self,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<NSString>> {
            self.ivars()
                .web_view
                .load()
                .and_then(|web_view| unsafe { web_view.title() })
        }

        #[unsafe(method_id(urlForWebExtensionContext:))]
        fn url_for_context(&self, _context: &WKWebExtensionContext) -> Option<Retained<NSURL>> {
            self.ivars()
                .web_view
                .load()
                .and_then(|web_view| unsafe { web_view.URL() })
        }

        #[unsafe(method(isLoadingCompleteForWebExtensionContext:))]
        fn is_loading_complete(&self, _context: &WKWebExtensionContext) -> bool {
            self.ivars()
                .web_view
                .load()
                .is_some_and(|web_view| !unsafe { web_view.isLoading() })
        }

        #[unsafe(method(isSelectedForWebExtensionContext:))]
        fn is_selected(&self, _context: &WKWebExtensionContext) -> bool {
            match (self.ivars().window.load(), self.ivars().web_view.load()) {
                (Some(window), Some(web_view)) => window.is_selected_web_view(&web_view),
                _ => false,
            }
        }

        #[unsafe(method(activateForWebExtensionContext:completionHandler:))]
        fn activate(
            &self,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            if let (Some(window), Some(web_view)) =
                (self.ivars().window.load(), self.ivars().web_view.load())
            {
                window.select_web_view(&web_view);
            }
            completion.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(closeForWebExtensionContext:completionHandler:))]
        fn close(
            &self,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            if let (Some(window), Some(web_view)) =
                (self.ivars().window.load(), self.ivars().web_view.load())
            {
                window.close_web_view(&web_view);
            }
            completion.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(loadURL:forWebExtensionContext:completionHandler:))]
        fn load_url(
            &self,
            url: &NSURL,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            if let Some(web_view) = self.ivars().web_view.load() {
                unsafe { web_view.loadRequest(&NSURLRequest::requestWithURL(url)) };
            }
            completion.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(reloadFromOrigin:forWebExtensionContext:completionHandler:))]
        fn reload(
            &self,
            _from_origin: bool,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            if let Some(web_view) = self.ivars().web_view.load() {
                unsafe { web_view.reload() };
            }
            completion.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(goBackForWebExtensionContext:completionHandler:))]
        fn go_back(
            &self,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            if let Some(web_view) = self.ivars().web_view.load() {
                unsafe { web_view.goBack() };
            }
            completion.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(goForwardForWebExtensionContext:completionHandler:))]
        fn go_forward(
            &self,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            if let Some(web_view) = self.ivars().web_view.load() {
                unsafe { web_view.goForward() };
            }
            completion.call((std::ptr::null_mut(),));
        }
    }
);

impl ExtensionTab {
    fn new(
        web_view: &WKWebView,
        window: &BrowserWindowController,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ExtensionTabState {
            web_view: Weak::from(web_view),
            window: Weak::from(window),
        });
        unsafe { msg_send![super(this), init] }
    }
}

// MARK: The controller delegate

define_class!(
    /// Answers WebKit's questions about windows, new tabs, popups and
    /// permission requests.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongExtensionHost"]
    pub struct ExtensionHost;

    unsafe impl NSObjectProtocol for ExtensionHost {}

    impl ExtensionHost {
        /// Timer target of `send_native_message`.
        #[unsafe(method(refuseNativeMessage:))]
        fn refuse_native_message(&self, _sender: Option<&AnyObject>) {
            self.refuse_oldest_native_message();
        }
    }

    unsafe impl WKWebExtensionControllerDelegate for ExtensionHost {
        /// `runtime.sendNativeMessage`: refused after a pause, since wong
        /// has no helper apps (see `NATIVE_MESSAGE_REFUSAL_DELAY`). Without
        /// this method WebKit refuses at once.
        #[unsafe(method(webExtensionController:sendMessage:toApplicationWithIdentifier:forExtensionContext:replyHandler:))]
        fn send_native_message(
            &self,
            _controller: &WKWebExtensionController,
            _message: &AnyObject,
            _application: Option<&NSString>,
            _context: &WKWebExtensionContext,
            reply: &DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>,
        ) {
            NATIVE_REPLIES.with_borrow_mut(|replies| replies.push_back(reply.copy()));
            let none: Option<&AnyObject> = None;
            unsafe {
                let _: () = msg_send![
                    self,
                    performSelector: objc2::sel!(refuseNativeMessage:),
                    withObject: none,
                    afterDelay: NATIVE_MESSAGE_REFUSAL_DELAY
                ];
            }
        }

        /// Standard windows only: extensions never see private windows.
        #[unsafe(method_id(webExtensionController:openWindowsForExtensionContext:))]
        fn open_windows(
            &self,
            _controller: &WKWebExtensionController,
            _context: &WKWebExtensionContext,
        ) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionWindow>>> {
            let windows: Vec<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> =
                BrowserWindowController::standard_windows()
                    .into_iter()
                    .map(ProtocolObject::from_retained)
                    .collect();
            NSArray::from_retained_slice(&windows)
        }

        #[unsafe(method_id(webExtensionController:focusedWindowForExtensionContext:))]
        fn focused_window(
            &self,
            _controller: &WKWebExtensionController,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            BrowserWindowController::front_standard_window().map(ProtocolObject::from_retained)
        }

        #[unsafe(method(webExtensionController:openNewTabUsingConfiguration:forExtensionContext:completionHandler:))]
        fn open_new_tab(
            &self,
            _controller: &WKWebExtensionController,
            configuration: &WKWebExtensionTabConfiguration,
            context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut ProtocolObject<dyn WKWebExtensionTab>, *mut NSError)>,
        ) {
            let address = unsafe { configuration.url() }
                .and_then(|url| url.absoluteString())
                .map(|address| address.to_string());
            let extension_page = address
                .as_deref()
                .and_then(|address| configuration_for_page(context, address));
            let opened = BrowserWindowController::open_tab_for_extension(
                address.as_deref(),
                extension_page.as_deref(),
                self.mtm(),
            );
            match opened {
                Some(tab) => completion.call((
                    Retained::as_ptr(&ProtocolObject::from_retained(tab)).cast_mut(),
                    std::ptr::null_mut(),
                )),
                None => completion.call((std::ptr::null_mut(), std::ptr::null_mut())),
            }
        }

        /// `windows.create`: a new standard window with the requested tabs.
        /// Private windows are declined, since extensions never see them.
        #[unsafe(method(webExtensionController:openNewWindowUsingConfiguration:forExtensionContext:completionHandler:))]
        fn open_new_window(
            &self,
            _controller: &WKWebExtensionController,
            configuration: &WKWebExtensionWindowConfiguration,
            context: &WKWebExtensionContext,
            completion: &DynBlock<
                dyn Fn(*mut ProtocolObject<dyn WKWebExtensionWindow>, *mut NSError),
            >,
        ) {
            if unsafe { configuration.shouldBePrivate() } {
                // An error, not just no window: the extension's promise must
                // reject rather than resolve with nothing.
                let error = declined_error();
                completion.call((std::ptr::null_mut(), Retained::as_ptr(&error).cast_mut()));
                return;
            }
            let addresses: Vec<String> = unsafe { configuration.tabURLs() }
                .iter()
                .filter_map(|url| url.absoluteString().map(|address| address.to_string()))
                .collect();
            let window = BrowserWindowController::open_window_for_extension(
                &addresses,
                |address| configuration_for_page(context, address),
                self.mtm(),
            );
            completion.call((
                Retained::as_ptr(&ProtocolObject::from_retained(window)).cast_mut(),
                std::ptr::null_mut(),
            ));
        }

        /// Shows the extension's popup under its toolbar button.
        #[unsafe(method(webExtensionController:presentPopupForAction:forExtensionContext:completionHandler:))]
        fn present_popup(
            &self,
            _controller: &WKWebExtensionController,
            action: &WKWebExtensionAction,
            context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            let id = unsafe { context.uniqueIdentifier() }.to_string();
            let anchor = BrowserWindowController::front_standard_window()
                .and_then(|window| window.extension_button(&id));
            if let (Some(popover), Some(button)) = (unsafe { action.popupPopover() }, anchor) {
                popover.showRelativeToRect_ofView_preferredEdge(
                    button.bounds(),
                    &button,
                    objc2_foundation::NSRectEdge::MaxY,
                );
            }
            completion.call((std::ptr::null_mut(),));
        }

        /// The extension asks for more permissions while running.
        #[unsafe(method(webExtensionController:promptForPermissions:inTab:forExtensionContext:completionHandler:))]
        fn prompt_for_permissions(
            &self,
            _controller: &WKWebExtensionController,
            permissions: &NSSet<WKWebExtensionPermission>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(NonNull<NSSet<WKWebExtensionPermission>>, *mut NSDate)>,
        ) {
            let items: Vec<String> = permissions
                .iter()
                .map(|permission| permission.to_string())
                .collect();
            let granted = if ask_for_more_access(context, &items, self.mtm()) {
                permissions.copy()
            } else {
                NSSet::new()
            };
            completion.call((NonNull::from(&*granted), std::ptr::null_mut()));
        }

        /// The extension asks to access more sites while running.
        #[unsafe(method(webExtensionController:promptForPermissionMatchPatterns:inTab:forExtensionContext:completionHandler:))]
        fn prompt_for_sites(
            &self,
            _controller: &WKWebExtensionController,
            patterns: &NSSet<WKWebExtensionMatchPattern>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(NonNull<NSSet<WKWebExtensionMatchPattern>>, *mut NSDate)>,
        ) {
            let items: Vec<String> = patterns
                .iter()
                .map(|pattern| unsafe { pattern.string() }.to_string())
                .collect();
            let granted = if ask_for_more_access(context, &items, self.mtm()) {
                patterns.copy()
            } else {
                NSSet::new()
            };
            completion.call((NonNull::from(&*granted), std::ptr::null_mut()));
        }
    }
);

impl ExtensionHost {
    /// Refuses the oldest waiting native message (scheduled by
    /// `send_native_message`, one call per message).
    fn refuse_oldest_native_message(&self) {
        if let Some(reply) = NATIVE_REPLIES.with_borrow_mut(VecDeque::pop_front) {
            let error = no_native_app_error();
            reply.call((std::ptr::null_mut(), Retained::as_ptr(&error).cast_mut()));
        }
    }

    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// "“{name}” asks for more access: …" with Allow / Don't Allow.
fn ask_for_more_access(
    context: &WKWebExtensionContext,
    items: &[String],
    mtm: MainThreadMarker,
) -> bool {
    let name = unsafe { context.webExtension().displayName() }
        .map(|name| name.to_string())
        .unwrap_or_default();
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(
        &text(Text::ExtensionPermissionRequest)
            .replace("{name}", &name)
            .replace("{items}", &items.join(", ")),
    ));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::PermissionAllow)));
    alert.addButtonWithTitle(&NSString::from_str(text(Text::PermissionDeny)));
    alert.runModal() == NSAlertFirstButtonReturn
}
