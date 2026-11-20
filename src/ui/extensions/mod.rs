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
//!   performs the extension's action, which may open its popup. The button
//!   shows the action's icon, badge, title and enabled state for the
//!   window's selected tab, and its right click lists the extension's
//!   `browser_action` menu items (`actions`, ADR 0044).
//! - **Keyboard shortcuts.** Manifest `commands` run from keys nothing
//!   else owns (`commands`, which documents the precedence).
//! - **Options and windows.** Settings and `runtime.openOptionsPage()`
//!   open an extension's options page in a tab; `windows.create` opens a
//!   standard window (never a private one).
//! - **Removing** an extension also deletes its storage and its pages'
//!   website data (`data_removal`).
//! - **Extension pages** (background, popup, options) send the same
//!   Safari user agent as tabs; without it some extensions cannot tell
//!   which browser they run in and fail to start. They keep their website
//!   data in a store of their own, under a fixed origin per extension, so
//!   the tabs' browsing never makes WebKit's tracking prevention delete it
//!   (a Manifest V3 background lost its service worker that way).
//! - **Inspecting.** With Settings > General > Developer on, extension
//!   pages (background, service worker, popup, options) are inspectable
//!   from Safari's Develop menu like tabs (ADR 0036); off, they are not.
//! - **Native messaging.** wong has no helper apps: every native message
//!   is refused, after a pause so polling extensions cannot spin.
//! - **Service worker as page.** A Manifest V3 extension whose background
//!   is only a service worker loads from a private copy whose manifest
//!   runs that worker as a background page, because `new WebSocket()`
//!   deadlocks WebKit's extension service workers (`page_background`,
//!   ADR 0047). Its identifier and base URL stay the same; Settings can
//!   turn this off per extension.

pub mod actions;
mod commands;
mod data_removal;
pub mod page_background;
pub mod registry;

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ptr::NonNull;

use block2::{DynBlock, RcBlock};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::NSImage;

use crate::ui::design::dialog_window::{Dialog, DialogIcon};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSCopying, NSDate, NSError, NSLocale, NSSet, NSString, NSURL,
    NSURLRequest,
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
    /// Loaded contexts by extension id, in the order they finished
    /// loading. WebKit reads extensions asynchronously, so at launch this
    /// is not always registry order, and one turned off and on again
    /// comes last.
    static CONTEXTS: RefCell<Vec<(String, Retained<WKWebExtensionContext>)>> = const { RefCell::new(Vec::new()) };
    /// One tab object per open web view, keyed by the web view's address.
    static TABS: RefCell<HashMap<usize, Retained<ExtensionTab>>> = RefCell::new(HashMap::new());
    /// Native messages waiting for their refusal; see
    /// [`NATIVE_MESSAGE_REFUSAL_DELAY`].
    static NATIVE_REPLIES: RefCell<VecDeque<NativeReply>> = const { RefCell::new(VecDeque::new()) };
    /// The selected tab (web view address) last reported per window
    /// (controller address), for `previousTabId`.
    static ACTIVE_TABS: RefCell<HashMap<usize, usize>> = RefCell::new(HashMap::new());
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
    give_extension_pages_their_data_store(&configuration, mtm);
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
    commands::install(mtm);

    let registry = registry::load(&registry::registry_path());
    for entry in registry.entries.iter().filter(|entry| entry.enabled) {
        let path = page_background::resource_to_load(entry, &registry::extensions_folder());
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

/// Extension pages keep their website data in a store of their own, away
/// from the tabs' store, whose browsing history makes WebKit's tracking
/// prevention delete the data of sites nobody interacted with: an
/// extension's background is such a site, and a Manifest V3 extension lost
/// its service worker at launch (`extension_pages_data_store`, ADR 0044).
/// The pages' web views come from `webViewConfiguration`; the
/// `defaultWebsiteDataStore` is the store the `cookies` API sees and the
/// one `remove` cleans, so both name the same store.
fn give_extension_pages_their_data_store(
    configuration: &WKWebExtensionControllerConfiguration,
    mtm: MainThreadMarker,
) {
    let store = crate::services::web_view_configuration::extension_pages_data_store(mtm);
    unsafe {
        configuration
            .webViewConfiguration()
            .setWebsiteDataStore(&store);
        configuration.setDefaultWebsiteDataStore(Some(&store));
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
        // A stable origin keeps its pages' website data, and the user
        // interaction tracking prevention has seen there, across launches
        // (WebKit's default host is new at every load).
        if let Some(base_url) = NSURL::URLWithString(&NSString::from_str(&base_url_for(id))) {
            context.setBaseURL(&base_url);
        }
        context.setHasAccessToPrivateData(false);
        context.setInspectable(crate::services::settings::developer_tools());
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

/// Settings > General > Developer changed: every loaded extension's pages
/// (background, popup, options) become inspectable from Safari's Develop
/// menu, or stop being so, with the tabs (ADR 0036). Extension pages never
/// belong to a private window, so only the switch decides.
pub fn developer_tools_changed() {
    let inspectable = crate::services::settings::developer_tools();
    CONTEXTS.with_borrow(|contexts| {
        for (_, context) in contexts {
            unsafe { context.setInspectable(inspectable) };
        }
    });
}

/// The base URL of extension `id`'s pages: `webkit-extension://<id>/`.
/// Registry ids are ASCII letters, digits and hyphens
/// (`registry::is_safe_id`), so the lowercased id is a valid host, and it
/// is unique among installed extensions.
pub fn base_url_for(id: &str) -> String {
    format!("webkit-extension://{}/", id.to_ascii_lowercase())
}

/// Stops a loaded extension. Returns the host its pages' origin had, which
/// removing it later needs (`data_removal`), or `None` when it was not
/// loaded.
fn unload_context(id: &str) -> Option<String> {
    let context = CONTEXTS.with_borrow_mut(|contexts| {
        let index = contexts.iter().position(|(existing, _)| existing == id)?;
        Some(contexts.remove(index).1)
    });
    let host = context.as_ref().and_then(|context| {
        unsafe { context.baseURL() }
            .absoluteString()
            .and_then(|address| data_removal::origin_host(&address.to_string()))
    });
    if let (Some(context), Some(controller)) =
        (context, CONTROLLER.with(|cell| cell.get().cloned()))
    {
        let _ = unsafe { controller.unloadExtensionContext_error(&context) };
    }
    BrowserWindowController::apply_settings_to_all_windows();
    host
}

// MARK: What windows and Settings show

/// A loaded extension as the toolbar shows it.
pub struct LoadedExtension {
    /// The registry id, also the toolbar item's identifier suffix.
    pub id: String,
    /// The manifest's display name, or the id when it has none.
    pub name: String,
    /// The extension's own icon at toolbar size, when it has one.
    pub icon: Option<Retained<NSImage>>,
}

/// Loaded extensions in the order they finished loading (see
/// `CONTEXTS`).
pub fn loaded() -> Vec<LoadedExtension> {
    CONTEXTS.with_borrow(|contexts| {
        contexts
            .iter()
            .map(|(id, context)| LoadedExtension {
                id: id.clone(),
                name: display_name(id, context),
                icon: unsafe {
                    context
                        .webExtension()
                        .iconForSize(objc2_foundation::NSSize::new(ICON_SIZE, ICON_SIZE))
                },
            })
            .collect()
    })
}

/// The name a loaded extension's manifest gives, or `id` without one.
fn display_name(id: &str, context: &WKWebExtensionContext) -> String {
    let manifest_name =
        unsafe { context.webExtension().displayName() }.map(|name| name.to_string());
    name_or_id(manifest_name.as_deref(), id)
}

/// `manifest_name` when it has something to show, otherwise `id`. A
/// manifest may give no name or a blank one; either would leave a dialog
/// or a Settings row naming nobody.
fn name_or_id(manifest_name: Option<&str>, id: &str) -> String {
    match manifest_name {
        Some(name) if !name.trim().is_empty() => name.to_string(),
        _ => id.to_string(),
    }
}

/// An installed extension as Settings lists it (loaded or not).
pub struct InstalledExtension {
    /// The registry id; Settings' buttons carry it as their identifier.
    pub id: String,
    /// The manifest's name while loaded; the installed file's name when
    /// the extension is off (its manifest is not read then).
    pub name: String,
    /// Whether the user has it turned on.
    pub enabled: bool,
    /// Whether the loaded extension declares an options page
    /// (`options_ui` or `options_page` in its manifest).
    pub has_options: bool,
    /// What the service-worker-as-page workaround did for it (ADR 0047).
    pub background: page_background::Status,
}

/// Every installed extension in registry (install) order, read from the
/// registry once.
pub fn installed() -> Vec<InstalledExtension> {
    let folder = registry::extensions_folder();
    registry::load(&registry::registry_path())
        .entries
        .into_iter()
        .map(|entry| {
            let context = context_for(&entry.id);
            InstalledExtension {
                name: context.as_ref().map_or_else(
                    || entry.file_name.clone(),
                    |context| display_name(&entry.id, context),
                ),
                has_options: entry.enabled
                    && context
                        .as_ref()
                        .is_some_and(|context| unsafe { context.optionsPageURL() }.is_some()),
                background: page_background::status(&entry, &folder),
                id: entry.id,
                enabled: entry.enabled,
            }
        })
        .collect()
}

/// The loaded context of extension `id`, if it is loaded.
fn context_for(id: &str) -> Option<Retained<WKWebExtensionContext>> {
    CONTEXTS.with_borrow(|contexts| {
        contexts
            .iter()
            .find(|(existing, _)| existing == id)
            .map(|(_, context)| context.clone())
    })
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

/// Opens the extension's options page in a new, selected tab of the front
/// standard window (Settings > Extensions > Options…, and
/// `runtime.openOptionsPage()` through the controller delegate). Returns
/// whether a tab opened.
pub fn open_options(id: &str, mtm: MainThreadMarker) -> bool {
    let Some(context) = context_for(id) else {
        return false;
    };
    let address = unsafe { context.optionsPageURL() }
        .and_then(|url| url.absoluteString())
        .map(|address| address.to_string());
    let Some(address) = address else {
        return false;
    };
    let configuration = configuration_for_page(&context, &address);
    let request = ExtensionTabRequest {
        address: Some(&address),
        extension_page: configuration.as_deref(),
        window: None,
        index: None,
        active: true,
        pinned: false,
        muted: false,
    };
    BrowserWindowController::open_tab_for_extension(request, mtm).is_some()
}

/// A tab an extension (or wong on its behalf) opens; see
/// `BrowserWindowController::open_tab_for_extension`.
pub struct ExtensionTabRequest<'a> {
    /// What to load; the new tab page when `None`. wong's own pages are
    /// never opened for an extension (decision 53d).
    pub address: Option<&'a str>,
    /// The extension's own web view configuration when `address` is one
    /// of its `webkit-extension://` pages: WebKit only loads those in web
    /// views made from it.
    pub extension_page: Option<&'a WKWebViewConfiguration>,
    /// The standard window to open it in; the front one when `None`.
    pub window: Option<Retained<BrowserWindowController>>,
    /// Where in the window's tabs; the end when `None`. Kept after the
    /// pinned tabs.
    pub index: Option<usize>,
    /// Whether the new tab is selected (`tabs.create({active})`).
    pub active: bool,
    /// Whether it opens pinned (`tabs.create({pinned})`).
    pub pinned: bool,
    /// Whether it opens muted (`tabs.create({muted})`, WebKit's own).
    pub muted: bool,
}

/// The extension's toolbar button was clicked in a tab.
pub fn perform_action(id: &str, web_view: &WKWebView, window: &BrowserWindowController) {
    if let Some(context) = context_for(id) {
        let tab = tab_for(web_view, window);
        unsafe { context.performActionForTab(Some(ProtocolObject::from_ref(&*tab))) };
    }
}

/// The action of extension `id` for `web_view` (its per-tab action when
/// the extension changed one for that tab, the default action
/// otherwise), as the toolbar button shows it.
pub fn action_state(
    id: &str,
    web_view: Option<&WKWebView>,
    window: &BrowserWindowController,
) -> Option<actions::ActionState> {
    let context = context_for(id)?;
    let tab = web_view.map(|web_view| tab_for(web_view, window));
    let action = unsafe { context.actionForTab(tab.as_deref().map(ProtocolObject::from_ref)) }?;
    Some(actions::ActionState {
        icon: unsafe { action.iconForSize(objc2_foundation::NSSize::new(ICON_SIZE, ICON_SIZE)) },
        label: unsafe { action.label() }.to_string(),
        badge: unsafe { action.badgeText() }.to_string(),
        enabled: unsafe { action.isEnabled() },
    })
}

/// The items extension `id` added to its toolbar button's menu, for the
/// selected tab of the window whose button owns `menu`.
fn menu_items_for_button(
    id: &str,
    menu: &objc2_app_kit::NSMenu,
) -> Vec<Retained<objc2_app_kit::NSMenuItem>> {
    let Some(context) = context_for(id) else {
        return Vec::new();
    };
    let Some(window) = BrowserWindowController::window_with_extension_menu(id, menu) else {
        return Vec::new();
    };
    let Some(web_view) = window.selected_web_view() else {
        return Vec::new();
    };
    let tab = tab_for(&web_view, &window);
    unsafe { context.actionForTab(Some(ProtocolObject::from_ref(&*tab))) }
        .map(|action| unsafe { action.menuItems() }.to_vec())
        .unwrap_or_default()
}

/// Whether any extension is loaded (and could have a command for a key).
fn has_loaded_extensions() -> bool {
    CONTEXTS.with_borrow(|contexts| !contexts.is_empty())
}

/// Offers a key to every loaded extension's commands, in load order
/// (`CONTEXTS`).
/// Returns whether one of them ran a command for it (`commands`).
fn perform_command_for_event(event: &objc2_app_kit::NSEvent) -> bool {
    let contexts: Vec<Retained<WKWebExtensionContext>> = CONTEXTS.with_borrow(|contexts| {
        contexts
            .iter()
            .map(|(_, context)| context.clone())
            .collect()
    });
    contexts
        .iter()
        .any(|context| unsafe { context.performCommandForEvent(event) })
}

/// Updates the extension buttons of every standard window: an action
/// changed (`didUpdateAction`).
fn refresh_action_buttons() {
    for window in BrowserWindowController::standard_windows() {
        window.refresh_extension_buttons();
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
    let Some(source) = crate::ui::dialogs::run_panel(&panel) else {
        return;
    };

    let id = registry::new_id();
    let folder = registry::extensions_folder().join(&id);
    let file_name = match registry::copy_into(&source, &folder) {
        Ok(name) => name,
        Err(error) => {
            // A copy that failed half way leaves a folder no entry names.
            let _ = std::fs::remove_dir_all(&folder);
            return show_failure(&error.to_string(), mtm);
        }
    };
    let copied = folder.join(&file_name);
    let copied_for_comparison = copied.clone();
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
        let entry = registry::ExtensionEntry {
            id: id.clone(),
            file_name,
            enabled: true,
            last_origin_host: None,
            background_as_page: true,
        };
        installed.add(entry.clone());
        if let Err(error) = registry::save(&path, &installed) {
            eprintln!("wong: could not save the extension list: {error}");
        }
        // The extension read for the consent dialog is the original; a
        // service-worker-only one is loaded from its page copy instead
        // (same permissions, same identifier).
        let resource = page_background::resource_to_load(&entry, &registry::extensions_folder());
        if resource == copied_for_comparison {
            load_context(&id, &extension, mtm);
            crate::ui::settings_window::refresh_if_created();
            return;
        }
        open_extension(&resource, mtm, move |result| {
            match result {
                Ok(page_copy) => load_context(&id, &page_copy, mtm),
                Err(message) => {
                    eprintln!(
                        "wong: the page copy of {id} did not load ({message}); loading the original"
                    );
                    load_context(&id, &extension, mtm);
                }
            }
            crate::ui::settings_window::refresh_if_created();
        });
    });
}

/// Turns an installed extension on or off.
pub fn set_enabled(id: &str, enabled: bool, mtm: MainThreadMarker) {
    let path = registry::registry_path();
    let mut installed = registry::load(&path);
    installed.set_enabled(id, enabled);
    if !enabled {
        // Kept so removing the turned-off extension finds its pages' data.
        if let Some(host) = unload_context(id) {
            installed.set_last_origin_host(id, Some(host));
        }
        let _ = registry::save(&path, &installed);
        return;
    }
    let _ = registry::save(&path, &installed);
    if let Some(entry) = installed.get(id).cloned() {
        load_entry(entry, mtm);
    }
}

/// Loads an installed, enabled extension from the folder it should run
/// from (`page_background::resource_to_load`).
fn load_entry(entry: registry::ExtensionEntry, mtm: MainThreadMarker) {
    let resource = page_background::resource_to_load(&entry, &registry::extensions_folder());
    open_extension(&resource, mtm, move |result| match result {
        Ok(extension) => {
            load_context(&entry.id, &extension, mtm);
            crate::ui::settings_window::refresh_if_created();
        }
        Err(message) => eprintln!("wong: could not load extension {}: {message}", entry.id),
    });
}

/// Settings > Extensions "Background as a page" switch (ADR 0047): stores
/// it and reloads the extension, if it is on, from the folder that now
/// applies. The context keeps its identifier and base URL, so the
/// extension's storage and its pages' website data stay.
pub fn set_background_as_page(id: &str, on: bool, mtm: MainThreadMarker) {
    let path = registry::registry_path();
    let mut installed = registry::load(&path);
    installed.set_background_as_page(id, on);
    let _ = registry::save(&path, &installed);
    let Some(entry) = installed.get(id).cloned() else {
        return;
    };
    if !entry.enabled {
        return;
    }
    unload_context(id);
    load_entry(entry, mtm);
}

/// Uninstalls an extension: deletes its files, its extension storage and
/// the website data of its own pages (`data_removal`).
pub fn remove(id: &str) {
    // The id becomes a folder that is deleted recursively; see
    // `registry::ExtensionEntry::is_safe`.
    if !registry::is_safe_id(id) {
        return;
    }
    let loaded_host = unload_context(id);
    let path = registry::registry_path();
    let mut installed = registry::load(&path);
    let Some(entry) = installed.remove(id) else {
        return;
    };
    let _ = registry::save(&path, &installed);
    let entry_folder = registry::extensions_folder().join(id);
    // The service-worker-as-page copy goes first and on its own, so it is
    // gone even if deleting the whole folder fails half way: it is the
    // largest part, a whole unpacked extension.
    page_background::remove_copy(&entry_folder);
    let _ = std::fs::remove_dir_all(&entry_folder);
    let Some(controller) = CONTROLLER.with(|cell| cell.get().cloned()) else {
        return;
    };
    let mtm = controller.mtm();
    data_removal::remove_extension_storage(&controller, id, mtm);
    // The fixed origin (`base_url_for`) is the fallback: an extension that
    // never loaded in this session, or failed to, still has its pages'
    // data there from earlier launches.
    let host = loaded_host
        .or(entry.last_origin_host)
        .or_else(|| data_removal::origin_host(&base_url_for(id)));
    if let Some(host) = host {
        let store = unsafe { controller.configuration().defaultWebsiteDataStore() }
            .unwrap_or_else(|| unsafe { objc2_web_kit::WKWebsiteDataStore::defaultDataStore(mtm) });
        data_removal::remove_page_data(&store, &host, mtm);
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
    let icon = match unsafe { extension.iconForSize(objc2_foundation::NSSize::new(64.0, 64.0)) } {
        Some(icon) => DialogIcon::Image(icon),
        None => DialogIcon::Symbol("puzzlepiece.extension.fill"),
    };
    Dialog::new(&text(Text::ExtensionInstallTitle).replace("{name}", &name))
        .icon(icon)
        .message(&details.join("\n\n"))
        .confirm(text(Text::ExtensionAdd))
        .cancel()
        .run_modal(mtm)
        .is_confirmed()
}

/// Says that an extension could not be installed, with WebKit's or the
/// file system's reason.
fn show_failure(message: &str, mtm: MainThreadMarker) {
    Dialog::new(text(Text::ExtensionLoadFailed))
        .icon(DialogIcon::Warning("exclamationmark.triangle"))
        .message(message)
        .run_modal(mtm);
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

/// Runs `action` with the shared controller, once `start` made it.
fn with_controller(action: impl FnOnce(&WKWebExtensionController)) {
    CONTROLLER.with(|cell| {
        if let Some(controller) = cell.get() {
            action(controller);
        }
    });
}

/// A tab of a standard window opened (`tabs.onCreated`).
pub fn tab_opened(web_view: &WKWebView, window: &BrowserWindowController) {
    let tab = tab_for(web_view, window);
    with_controller(|controller| unsafe { controller.didOpenTab(ProtocolObject::from_ref(&*tab)) });
}

/// A tab of a standard window closed or left it for another window
/// (`tabs.onRemoved`); its tab object is dropped, so a later web view at
/// the same address gets a fresh one.
///
/// Its record as a window's last selected tab is dropped too. Tabs are
/// keyed by their web view's address, and the allocator may hand that
/// address to the next web view; a stale record would then make the new
/// tab, possibly in another window, the `previousTabId` of a later
/// activation.
pub fn tab_closed(web_view: &WKWebView, window_is_closing: bool) {
    let key = web_view as *const WKWebView as usize;
    ACTIVE_TABS.with_borrow_mut(|active| forget_selected_tab(active, key));
    if let Some(tab) = TABS.with_borrow_mut(|tabs| tabs.remove(&key)) {
        with_controller(|controller| unsafe {
            controller
                .didCloseTab_windowIsClosing(ProtocolObject::from_ref(&*tab), window_is_closing)
        });
    }
}

/// Removes `tab_key` wherever it is recorded as a window's selected tab
/// (`ACTIVE_TABS`, window key to tab key), so a closed tab is never
/// reported as the previous tab.
fn forget_selected_tab(active: &mut HashMap<usize, usize>, tab_key: usize) {
    active.retain(|_window_key, selected_tab_key| *selected_tab_key != tab_key);
}

/// `web_view` became the selected tab of `window`. The tab selected in
/// that window before is passed along (`tabs.onActivated`'s
/// `previousTabId`), unless it has closed since (`tab_closed` forgets it).
pub fn tab_activated(web_view: &WKWebView, window: &BrowserWindowController) {
    let tab = tab_for(web_view, window);
    let window_key = window as *const BrowserWindowController as usize;
    let tab_key = web_view as *const WKWebView as usize;
    let previous_key = ACTIVE_TABS.with_borrow_mut(|active| active.insert(window_key, tab_key));
    let previous = previous_key
        .filter(|key| *key != tab_key)
        .and_then(|key| TABS.with_borrow(|tabs| tabs.get(&key).cloned()));
    with_controller(|controller| unsafe {
        controller.didActivateTab_previousActiveTab(
            ProtocolObject::from_ref(&*tab),
            previous.as_deref().map(ProtocolObject::from_ref),
        )
    });
}

/// Pinned, muted or audible changed for `web_view` (by the user or an
/// extension), so `tabs.onUpdated` reports it.
pub fn tab_state_changed(
    web_view: &WKWebView,
    window: &BrowserWindowController,
    changed: WKWebExtensionTabChangedProperties,
) {
    let tab = tab_for(web_view, window);
    with_controller(|controller| unsafe {
        controller.didChangeTabProperties_forTab(changed, ProtocolObject::from_ref(&*tab))
    });
}

/// `web_view` moved inside `window` from position `from` (dragged, moved
/// with the keyboard, pinned or unpinned): `tabs.onMoved`.
pub fn tab_moved(web_view: &WKWebView, window: &BrowserWindowController, from: usize) {
    let tab = tab_for(web_view, window);
    with_controller(|controller| unsafe {
        controller.didMoveTab_fromIndex_inWindow(
            ProtocolObject::from_ref(&*tab),
            from,
            Some(ProtocolObject::from_ref(window)),
        )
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

/// A standard window opened (`windows.onCreated`).
pub fn window_opened(window: &BrowserWindowController) {
    with_controller(|controller| unsafe {
        controller.didOpenWindow(ProtocolObject::from_ref(window))
    });
}

/// A standard window closed (`windows.onRemoved`); its remembered
/// selected tab goes with it.
pub fn window_closed(window: &BrowserWindowController) {
    let window_key = window as *const BrowserWindowController as usize;
    ACTIVE_TABS.with_borrow_mut(|active| active.remove(&window_key));
    with_controller(|controller| unsafe {
        controller.didCloseWindow(ProtocolObject::from_ref(window))
    });
}

/// A standard window became key (`windows.onFocusChanged`).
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

        /// wong's own pinned tabs (decision 35, 10c).
        #[unsafe(method(isPinnedForWebExtensionContext:))]
        fn is_pinned(&self, _context: &WKWebExtensionContext) -> bool {
            self.with_tab(|window, web_view| window.is_web_view_pinned(web_view))
                .unwrap_or(false)
        }

        #[unsafe(method(setPinned:forWebExtensionContext:completionHandler:))]
        fn set_pinned(
            &self,
            pinned: bool,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            self.with_tab(|window, web_view| window.set_web_view_pinned(web_view, pinned));
            completion.call((std::ptr::null_mut(),));
        }

        /// wong's per-tab mute (decision 35, 10c).
        #[unsafe(method(isMutedForWebExtensionContext:))]
        fn is_muted(&self, _context: &WKWebExtensionContext) -> bool {
            self.with_tab(|window, web_view| window.is_web_view_muted(web_view))
                .unwrap_or(false)
        }

        #[unsafe(method(setMuted:forWebExtensionContext:completionHandler:))]
        fn set_muted(
            &self,
            muted: bool,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            self.with_tab(|window, web_view| window.set_web_view_muted(web_view, muted));
            completion.call((std::ptr::null_mut(),));
        }

        /// What the tab's speaker shows (`tabs.Tab.audible`).
        #[unsafe(method(isPlayingAudioForWebExtensionContext:))]
        fn is_playing_audio(&self, _context: &WKWebExtensionContext) -> bool {
            self.with_tab(|window, web_view| window.is_web_view_audible(web_view))
                .unwrap_or(false)
        }

        #[unsafe(method(zoomFactorForWebExtensionContext:))]
        fn zoom_factor(&self, _context: &WKWebExtensionContext) -> f64 {
            self.ivars()
                .web_view
                .load()
                .map_or(1.0, |web_view| unsafe { web_view.pageZoom() })
        }

        /// Through wong's zoom, so the level is kept in range and
        /// remembered for the site as ⌘+ would (`page_zoom`).
        #[unsafe(method(setZoomFactor:forWebExtensionContext:completionHandler:))]
        fn set_zoom_factor(
            &self,
            zoom_factor: f64,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            self.with_tab(|window, web_view| window.set_zoom_for_extension(web_view, zoom_factor));
            completion.call((std::ptr::null_mut(),));
        }

        /// `tabs.duplicate`: the same address in a new tab of the same
        /// window, where WebKit's configuration puts it.
        #[unsafe(method(duplicateUsingConfiguration:forWebExtensionContext:completionHandler:))]
        fn duplicate(
            &self,
            configuration: &WKWebExtensionTabConfiguration,
            context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut ProtocolObject<dyn WKWebExtensionTab>, *mut NSError)>,
        ) {
            let duplicated = self.with_tab(|window, web_view| {
                let address = unsafe { web_view.URL() }
                    .and_then(|url| url.absoluteString())
                    .map(|address| address.to_string());
                let extension_page = address
                    .as_deref()
                    .and_then(|address| configuration_for_page(context, address));
                let mut request =
                    tab_request(configuration, address.as_deref(), extension_page.as_deref());
                request.window = unsafe { configuration.window() }
                    .as_deref()
                    .and_then(standard_window_for)
                    .or_else(|| Some(window.retain()));
                BrowserWindowController::open_tab_for_extension(request, window.mtm())
            });
            call_with_tab(completion, duplicated.flatten());
        }

        /// `tabs.detectLanguage`: the page's declared language (`<html
        /// lang>`), which is what wong can know without reading the text.
        #[unsafe(method(detectWebpageLocaleForWebExtensionContext:completionHandler:))]
        fn detect_webpage_locale(
            &self,
            _context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSLocale, *mut NSError)>,
        ) {
            let Some(web_view) = self.ivars().web_view.load() else {
                completion.call((std::ptr::null_mut(), std::ptr::null_mut()));
                return;
            };
            let completion = completion.copy();
            let answered = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes the script's value or null.
                let lang = unsafe { result.as_ref() }
                    .and_then(|value| value.downcast_ref::<NSString>())
                    .map(|lang| lang.to_string());
                let locale = lang
                    .as_deref()
                    .and_then(locale_identifier)
                    .map(|identifier| {
                        NSLocale::localeWithLocaleIdentifier(&NSString::from_str(&identifier))
                    });
                let pointer = locale.as_ref().map_or(std::ptr::null_mut(), |locale| {
                    Retained::as_ptr(locale).cast_mut()
                });
                completion.call((pointer, std::ptr::null_mut()));
            });
            unsafe {
                web_view.evaluateJavaScript_completionHandler(
                    &NSString::from_str(PAGE_LANGUAGE_SCRIPT),
                    Some(&answered),
                );
            }
        }
    }
);

/// Reads the page's declared language for `tabs.detectLanguage`.
const PAGE_LANGUAGE_SCRIPT: &str = "document.documentElement.lang";

/// The locale identifier for an `<html lang>` value ("en-US", "tr"), or
/// `None` when the page declares none or something that is no language
/// tag. Underscores become dashes, as BCP 47 writes them.
pub fn locale_identifier(lang: &str) -> Option<String> {
    let tag = lang.trim().replace('_', "-");
    let primary = tag.split('-').next()?;
    let valid_primary =
        (2..=8).contains(&primary.len()) && primary.chars().all(|c| c.is_ascii_alphabetic());
    let valid_rest = tag.split('-').all(|part| {
        !part.is_empty() && part.len() <= 8 && part.chars().all(|c| c.is_ascii_alphanumeric())
    });
    (valid_primary && valid_rest && tag.len() <= 35).then_some(tag)
}

/// Calls a tab completion handler with `tab`, or with no tab and an error
/// when wong did not open one.
fn call_with_tab(
    completion: &DynBlock<dyn Fn(*mut ProtocolObject<dyn WKWebExtensionTab>, *mut NSError)>,
    tab: Option<Retained<ExtensionTab>>,
) {
    match tab {
        Some(tab) => completion.call((
            Retained::as_ptr(&ProtocolObject::from_retained(tab)).cast_mut(),
            std::ptr::null_mut(),
        )),
        None => {
            let error = declined_error();
            completion.call((std::ptr::null_mut(), Retained::as_ptr(&error).cast_mut()));
        }
    }
}

/// What a `WKWebExtensionTabConfiguration` asks for, as wong's window
/// takes it. The window is left for the caller to choose.
fn tab_request<'a>(
    configuration: &WKWebExtensionTabConfiguration,
    address: Option<&'a str>,
    extension_page: Option<&'a WKWebViewConfiguration>,
) -> ExtensionTabRequest<'a> {
    let index = unsafe { configuration.index() };
    ExtensionTabRequest {
        address,
        extension_page,
        window: None,
        // WebKit passes `NSNotFound` (or any large value) when the
        // extension named no index: the tab goes to the end.
        index: (index < NOT_IN_A_WINDOW).then_some(index),
        active: unsafe { configuration.shouldBeActive() },
        pinned: unsafe { configuration.shouldBePinned() },
        muted: unsafe { configuration.shouldBeMuted() },
    }
}

/// The standard window behind a window object WebKit hands back.
fn standard_window_for(
    window: &ProtocolObject<dyn WKWebExtensionWindow>,
) -> Option<Retained<BrowserWindowController>> {
    let wanted = window as *const ProtocolObject<dyn WKWebExtensionWindow> as *const ();
    BrowserWindowController::standard_windows()
        .into_iter()
        .find(|controller| std::ptr::eq(Retained::as_ptr(controller) as *const (), wanted))
}

impl ExtensionTab {
    /// The tab object for `web_view` in `window`; both are held weakly.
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

    /// Runs `action` with the tab's window and web view, while both exist.
    fn with_tab<R>(
        &self,
        action: impl FnOnce(&BrowserWindowController, &WKWebView) -> R,
    ) -> Option<R> {
        let window = self.ivars().window.load()?;
        let web_view = self.ivars().web_view.load()?;
        Some(action(&window, &web_view))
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

        /// `tabs.create` and links an extension opens: in the window it
        /// names (a standard one) or the front one, at the index it asks
        /// for, selected only when it asks to be active (`active: false`
        /// keeps the current tab), pinned and muted as asked.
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
            let mut request = tab_request(configuration, address.as_deref(), extension_page.as_deref());
            request.window = unsafe { configuration.window() }
                .as_deref()
                .and_then(standard_window_for);
            let opened = BrowserWindowController::open_tab_for_extension(request, self.mtm());
            call_with_tab(completion, opened);
        }

        /// `runtime.openOptionsPage()`: the same tab Settings > Options…
        /// opens, instead of WebKit's fallback through `openNewTab`.
        #[unsafe(method(webExtensionController:openOptionsPageForExtensionContext:completionHandler:))]
        fn open_options_page(
            &self,
            _controller: &WKWebExtensionController,
            context: &WKWebExtensionContext,
            completion: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            let id = unsafe { context.uniqueIdentifier() }.to_string();
            if open_options(&id, self.mtm()) {
                completion.call((std::ptr::null_mut(),));
            } else {
                let error = declined_error();
                completion.call((Retained::as_ptr(&error).cast_mut(),));
            }
        }

        /// An action's icon, badge, title, enabled state or popup changed
        /// (for every tab or for one): the toolbar buttons follow.
        #[unsafe(method(webExtensionController:didUpdateAction:forExtensionContext:))]
        fn did_update_action(
            &self,
            _controller: &WKWebExtensionController,
            _action: &WKWebExtensionAction,
            _context: &WKWebExtensionContext,
        ) {
            refresh_action_buttons();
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
            let name = display_name(&id, context);
            crate::services::crash_journal::note(format!("extension popup shown: {name}"));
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

    /// The controller's one delegate (`start`).
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// "“{name}” asks for more access: …" with Allow / Don't Allow.
///
/// An extension without a name is named by its identifier, so the
/// question never reads as if nobody asked.
fn ask_for_more_access(
    context: &WKWebExtensionContext,
    items: &[String],
    mtm: MainThreadMarker,
) -> bool {
    let id = unsafe { context.uniqueIdentifier() }.to_string();
    let name = display_name(&id, context);
    Dialog::new(
        &text(Text::ExtensionPermissionRequest)
            .replace("{name}", &name)
            .replace("{items}", &items.join(", ")),
    )
    .icon(DialogIcon::Symbol("puzzlepiece.extension.fill"))
    .confirm(text(Text::PermissionAllow))
    .dismiss(text(Text::PermissionDeny))
    .run_modal(mtm)
    .is_confirmed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_language_becomes_a_locale_identifier() {
        assert_eq!(locale_identifier("en").as_deref(), Some("en"));
        assert_eq!(locale_identifier(" tr-TR ").as_deref(), Some("tr-TR"));
        assert_eq!(locale_identifier("pt_BR").as_deref(), Some("pt-BR"));
        assert_eq!(
            locale_identifier("zh-Hant-TW").as_deref(),
            Some("zh-Hant-TW")
        );
    }

    #[test]
    fn an_extension_origin_is_its_id() {
        assert_eq!(
            base_url_for("extension-18e938de503180d0"),
            "webkit-extension://extension-18e938de503180d0/"
        );
        assert_eq!(
            data_removal::origin_host(&base_url_for("Extension-1")).as_deref(),
            Some("extension-1")
        );
    }

    #[test]
    fn an_extension_without_a_name_is_named_by_its_id() {
        assert_eq!(name_or_id(Some("Bitwarden"), "extension-1"), "Bitwarden");
        assert_eq!(name_or_id(None, "extension-1"), "extension-1");
        assert_eq!(name_or_id(Some("  "), "extension-1"), "extension-1");
    }

    #[test]
    fn a_closed_tab_is_no_window_s_selected_tab() {
        let mut active = HashMap::from([(1, 10), (2, 20), (3, 10)]);
        forget_selected_tab(&mut active, 10);
        assert_eq!(active, HashMap::from([(2, 20)]));
    }

    #[test]
    fn no_or_odd_page_language_gives_no_locale() {
        assert_eq!(locale_identifier(""), None);
        assert_eq!(locale_identifier("e"), None);
        assert_eq!(locale_identifier("en--US"), None);
        assert_eq!(locale_identifier("<script>"), None);
        assert_eq!(locale_identifier("12-US"), None);
    }
}
