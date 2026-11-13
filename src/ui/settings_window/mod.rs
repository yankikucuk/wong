//! The Settings window (wong > Settings…, ⌘,), project decision 23.
//!
//! One pane per category (decision 40, `panes`), picked from the
//! window's toolbar like macOS's own settings windows: General, Tabs,
//! Websites, Privacy, Containers and Extensions. Each pane is label/control
//! rows; the window takes the pane's height and its title.
//!
//! Every change is saved immediately and applied to open windows; there is
//! no Apply button, as in macOS's own settings windows. The contents are
//! rebuilt each time the window is shown or a setting changes, so labels
//! follow the current language and the site list is always current.

pub mod panes;

use std::cell::{Cell, OnceCell, RefCell};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSBackingStoreType, NSButton,
    NSColor, NSFont, NSGridCellPlacement, NSGridView, NSImage, NSPopUpButton, NSStackView,
    NSTextField, NSToolbar, NSToolbarDelegate, NSToolbarItem, NSUserInterfaceLayoutOrientation,
    NSView, NSWindow, NSWindowStyleMask, NSWindowToolbarStyle,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSDate, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebsiteDataStore;

use crate::localization::{Language, Text, text};
use crate::model::search_engine::SearchEngine;
use crate::model::site_permissions::{Capability, Decision};
use crate::services::default_browser::DefaultBrowserState;
use crate::services::settings::{self, HistoryRetention, LanguagePreference, TabLayout};
use crate::ui::browser_window::BrowserWindowController;
use crate::ui::settings_window::panes::Pane;
use objc2_app_kit::NSUserInterfaceItemIdentification;

/// Widest a live folder's row label gets in Settings, in points.
const LIVE_FOLDER_LABEL_WIDTH: f64 = 240.0;
/// The shortcut list: command names, shortcut buttons, visible height.
const SHORTCUT_TITLE_WIDTH: f64 = 230.0;
const SHORTCUT_BUTTON_WIDTH: f64 = 96.0;
const SHORTCUT_LIST_HEIGHT: f64 = 380.0;

const WINDOW_WIDTH: f64 = 560.0;
const CONTROL_WIDTH: f64 = 240.0;
const CONTENT_INSET: f64 = 28.0;
/// Shared by every section so labels line up across the whole window.
const LABEL_COLUMN_WIDTH: f64 = 150.0;

define_class!(
    /// Owns the settings window and receives its controls' actions.
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongSettingsWindowController"]
    #[ivars = SettingsWindowState]
    pub struct SettingsWindowController;

    unsafe impl NSObjectProtocol for SettingsWindowController {}

    unsafe impl NSToolbarDelegate for SettingsWindowController {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn toolbar_item(
            &self,
            _toolbar: &NSToolbar,
            identifier: &NSString,
            _will_be_inserted: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            self.pane_item_for(identifier)
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn toolbar_default_item_identifiers(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            pane_identifiers()
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn toolbar_allowed_item_identifiers(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            pane_identifiers()
        }

        #[unsafe(method_id(toolbarSelectableItemIdentifiers:))]
        fn toolbar_selectable_item_identifiers(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            pane_identifiers()
        }
    }

    impl SettingsWindowController {
        /// A toolbar pane button; its identifier names the pane.
        #[unsafe(method(selectSettingsPane:))]
        fn select_settings_pane(&self, sender: &NSToolbarItem) {
            if let Some(pane) = Pane::from_identifier(&sender.itemIdentifier().to_string()) {
                self.ivars().pane.set(pane);
                self.rebuild();
            }
        }

        /// Tabs pop-up; the selected item's tag is the layout index.
        #[unsafe(method(tabLayoutChanged:))]
        fn tab_layout_changed(&self, sender: &NSPopUpButton) {
            let layout = if sender.indexOfSelectedItem() == 1 { TabLayout::Sidebar } else { TabLayout::Top };
            settings::set_tab_layout(layout);
            BrowserWindowController::apply_settings_to_all_windows();
        }

        /// Language pop-up; index 0 is "system", then `Language::ALL`.
        #[unsafe(method(languageChanged:))]
        fn language_changed(&self, sender: &NSPopUpButton) {
            let index = sender.indexOfSelectedItem();
            let preference = usize::try_from(index - 1)
                .ok()
                .and_then(|index| Language::ALL.get(index).copied())
                .map_or(LanguagePreference::System, LanguagePreference::Fixed);
            settings::set_language_preference(preference);
            crate::app::app_delegate::reapply_language(self.mtm());
            BrowserWindowController::apply_settings_to_all_windows();
            self.rebuild();
        }

        /// "Don't start videos with sound" checkbox.
        #[unsafe(method(autoplayToggled:))]
        fn autoplay_toggled(&self, sender: &NSButton) {
            settings::set_block_autoplay_with_sound(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// Search engine pop-up; index into `SearchEngine::ALL`.
        #[unsafe(method(searchEngineChanged:))]
        fn search_engine_changed(&self, sender: &NSPopUpButton) {
            let index = usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0);
            if let Some(engine) = SearchEngine::ALL.get(index) {
                settings::set_search_engine(*engine);
            }
        }

        /// "Remove" next to a site route; its identifier is the domain.
        #[unsafe(method(signInToGitHub:))]
        fn sign_in_to_github(&self, _sender: Option<&AnyObject>) {
            crate::services::github_auth::start_sign_in();
        }

        #[unsafe(method(cancelGitHubSignIn:))]
        fn cancel_github_sign_in(&self, _sender: Option<&AnyObject>) {
            crate::services::github_auth::cancel_sign_in();
        }

        #[unsafe(method(signOutOfGitHub:))]
        fn sign_out_of_github(&self, _sender: Option<&AnyObject>) {
            crate::services::github_auth::sign_out();
        }

        /// Copies the code and opens GitHub's code page in a wong tab.
        #[unsafe(method(openGitHubVerification:))]
        fn open_github_verification(&self, _sender: Option<&AnyObject>) {
            if let crate::services::github_auth::SignIn::Waiting { user_code, verification_address } =
                crate::services::github_auth::state()
            {
                let pasteboard = objc2_app_kit::NSPasteboard::generalPasteboard();
                pasteboard.clearContents();
                pasteboard.setString_forType(
                    &NSString::from_str(&user_code),
                    unsafe { objc2_app_kit::NSPasteboardTypeString },
                );
                BrowserWindowController::open_in_front_window(&[verification_address], self.mtm());
            }
        }

        /// Opens GitHub's page for revoking wong's access.
        #[unsafe(method(openGitHubAuthorizations:))]
        fn open_github_authorizations(&self, _sender: Option<&AnyObject>) {
            BrowserWindowController::open_in_front_window(
                &[crate::services::github_auth::AUTHORIZATIONS_ADDRESS.to_string()],
                self.mtm(),
            );
        }

        /// Opens GitHub's page for choosing which repositories wong sees.
        #[unsafe(method(chooseGitHubRepositories:))]
        fn choose_github_repositories(&self, _sender: Option<&AnyObject>) {
            BrowserWindowController::open_in_front_window(
                &[crate::services::github_auth::install_address()],
                self.mtm(),
            );
        }

        /// A shortcut button: records the next key press for its command
        /// (its identifier).
        #[unsafe(method(recordShortcut:))]
        fn record_shortcut(&self, sender: &NSButton) {
            let command = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            install_shortcut_recorder();
            *self.ivars().recording.borrow_mut() = Some((command, sender.retain()));
            sender.setTitle(&NSString::from_str(text(Text::SettingsShortcutRecording)));
        }

        /// ↺ next to a changed shortcut.
        #[unsafe(method(resetShortcut:))]
        fn reset_shortcut(&self, sender: &NSButton) {
            let command = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            crate::app::menu_shortcuts::set_built_in(&command, self.mtm());
            self.rebuild();
        }

        #[unsafe(method(resetAllShortcuts:))]
        fn reset_all_shortcuts(&self, _sender: Option<&AnyObject>) {
            crate::app::menu_shortcuts::reset_all(self.mtm());
            self.rebuild();
        }

        /// "Remove" next to a boosted or zapped site; its identifier is the
        /// site. Both its Boost and its Zaps go.
        #[unsafe(method(removeSiteLook:))]
        fn remove_site_look(&self, sender: &NSButton) {
            let site = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            let mut styles = settings::site_styles();
            styles.sites.remove(&site);
            settings::set_site_styles(&styles);
            crate::ui::browser_window::styles_changed(self.mtm());
            self.rebuild();
        }

        /// "Remove" next to a live folder; its identifier is the folder id.
        #[unsafe(method(removeLiveFolder:))]
        fn remove_live_folder(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            crate::ui::browser_window::remove_live_folder(&id);
            self.rebuild();
        }

        #[unsafe(method(removeSiteRoute:))]
        fn remove_site_route(&self, sender: &NSButton) {
            let domain = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            let mut routes = settings::site_routes();
            routes.remove(&domain);
            settings::set_site_routes(&routes);
            self.rebuild();
        }

        /// Sleep tabs pop-up; index into `SleepAfter::CHOICES`.
        #[unsafe(method(sleepTabsChanged:))]
        fn sleep_tabs_changed(&self, sender: &NSPopUpButton) {
            let index = usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0);
            if let Some(choice) = crate::model::tab_sleep::SleepAfter::CHOICES.get(index) {
                settings::set_sleep_tabs_after(*choice);
            }
        }

        /// History pop-up; index into `HistoryRetention::CHOICES`.
        #[unsafe(method(historyRetentionChanged:))]
        fn history_retention_changed(&self, sender: &NSPopUpButton) {
            let index = usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0);
            if let Some(retention) = HistoryRetention::CHOICES.get(index) {
                settings::set_history_retention(*retention);
                crate::services::library::prune_history();
            }
        }

        /// "Block trackers and ads" checkbox.
        #[unsafe(method(protectionToggled:))]
        fn protection_toggled(&self, sender: &NSButton) {
            let enabled = sender.state() == objc2_app_kit::NSControlStateValueOn;
            BrowserWindowController::set_protection_enabled(enabled, self.mtm());
            self.rebuild();
        }

        /// Location pop-up: 0 always refuse, 1 ask.
        #[unsafe(method(locationModeChanged:))]
        fn location_mode_changed(&self, sender: &NSPopUpButton) {
            settings::set_location_requests_allowed(sender.indexOfSelectedItem() == 1);
        }

        /// "Add Extension…".
        #[unsafe(method(addExtension:))]
        fn add_extension(&self, _sender: Option<&AnyObject>) {
            crate::ui::extensions::install_with_panel(self.mtm());
            self.rebuild();
        }

        /// Checkbox next to an extension; its identifier is the extension id.
        #[unsafe(method(extensionToggled:))]
        fn extension_toggled(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            let enabled = sender.state() == objc2_app_kit::NSControlStateValueOn;
            crate::ui::extensions::set_enabled(&id, enabled, self.mtm());
            self.rebuild();
        }

        /// "Options…" next to an extension; its identifier is the extension id.
        #[unsafe(method(openExtensionOptions:))]
        fn open_extension_options(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            crate::ui::extensions::open_options(&id, self.mtm());
        }

        /// "Remove" next to an extension; its identifier is the extension id.
        /// "Add Container…": names it and picks a colour.
        #[unsafe(method(addContainer:))]
        fn add_container(&self, _sender: Option<&AnyObject>) {
            let Some((name, color)) = crate::ui::dialogs::container_ui::ask_new_container(self.mtm()) else { return };
            let mut containers = settings::containers();
            containers.add(&crate::ui::dialogs::container_ui::new_container_id(), &name, &color);
            settings::set_containers(&containers);
            self.rebuild();
        }

        /// "Delete" next to a container; its identifier is the container id.
        /// Workspaces using it go back to shared cookies; its data goes at
        /// the next launch.
        #[unsafe(method(deleteContainer:))]
        fn delete_container(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            let mut containers = settings::containers();
            let Some(container) = containers.get(&id).cloned() else { return };
            if !crate::ui::dialogs::container_ui::confirm_delete(&container, self.mtm()) {
                return;
            }
            containers.remove(&id);
            settings::set_containers(&containers);
            let mut workspaces = settings::workspaces();
            workspaces.clear_container(&id);
            settings::set_workspaces(&workspaces);
            crate::ui::browser_window::BrowserWindowController::workspaces_changed();
            self.rebuild();
        }

        #[unsafe(method(removeExtension:))]
        fn remove_extension(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            crate::ui::extensions::remove(&id);
            self.rebuild();
        }

        /// "Forget" next to a remembered camera/microphone answer; the tag
        /// indexes the current list.
        #[unsafe(method(forgetSitePermission:))]
        fn forget_site_permission(&self, sender: &NSButton) {
            let entries = settings::media_permissions();
            if let Some(entry) = usize::try_from(sender.tag()).ok().and_then(|index| entries.get(index)) {
                settings::set_media_permission(&entry.site, entry.capability, None);
            }
            self.rebuild();
        }

        /// "Turn On" next to a site; the tag indexes the current list.
        #[unsafe(method(enableProtectionForSite:))]
        fn enable_protection_for_site(&self, sender: &NSButton) {
            let sites = settings::protection_disabled_sites();
            if let Some(site) = usize::try_from(sender.tag()).ok().and_then(|index| sites.get(index)) {
                settings::set_protection_disabled_for(site, false);
                BrowserWindowController::apply_settings_to_all_windows();
            }
            self.rebuild();
        }

        /// "Make wong the Default Browser". macOS asks the user to confirm;
        /// the window shows the new state once macOS answers.
        #[unsafe(method(makeDefaultBrowser:))]
        fn make_default_browser(&self, _sender: Option<&AnyObject>) {
            crate::services::default_browser::make_default(refresh_if_created);
        }

        /// "Remove All Website Data…": confirms, then clears cookies, caches
        /// and storage of the standard (non-private) data store.
        #[unsafe(method(clearWebsiteData:))]
        fn clear_website_data(&self, _sender: Option<&AnyObject>) {
            self.confirm_and_clear_website_data();
        }
    }
);

/// Instance variables of [`SettingsWindowController`].
pub struct SettingsWindowState {
    window: OnceCell<Retained<NSWindow>>,
    /// The pane shown; kept while wong runs.
    pane: Cell<Pane>,
    /// The command whose new shortcut is being recorded, and its button.
    recording: RefCell<Option<(String, Retained<NSButton>)>>,
}

thread_local! {
    static CONTROLLER: OnceCell<Retained<SettingsWindowController>> = const { OnceCell::new() };
}

/// Shows the settings window, creating it on first use.
pub fn show(mtm: MainThreadMarker) {
    let controller = CONTROLLER.with(|cell| {
        cell.get_or_init(|| SettingsWindowController::new(mtm))
            .clone()
    });
    controller.rebuild();
    if let Some(window) = controller.ivars().window.get() {
        window.center();
        window.makeKeyAndOrderFront(None);
    }
}

/// Rebuilds the window if it exists (after the language changed elsewhere).
pub fn refresh_if_created() {
    CONTROLLER.with(|cell| {
        if let Some(controller) = cell.get() {
            controller.rebuild();
        }
    });
}

impl SettingsWindowController {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SettingsWindowState {
            window: OnceCell::new(),
            pane: Cell::new(Pane::default()),
            recording: RefCell::new(None),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WINDOW_WIDTH, 400.0)),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        let toolbar = NSToolbar::initWithIdentifier(
            NSToolbar::alloc(mtm),
            &NSString::from_str("wong.settings"),
        );
        toolbar.setDelegate(Some(ProtocolObject::from_ref(&*this)));
        toolbar.setSelectedItemIdentifier(Some(&NSString::from_str(Pane::default().identifier())));
        window.setToolbar(Some(&toolbar));
        window.setToolbarStyle(NSWindowToolbarStyle::Preference);
        let _ = this.ivars().window.set(window);
        this
    }

    fn pane_item_for(&self, identifier: &NSString) -> Option<Retained<NSToolbarItem>> {
        Pane::from_identifier(&identifier.to_string()).map(|pane| self.pane_item(pane))
    }

    fn pane_item(&self, pane: Pane) -> Retained<NSToolbarItem> {
        let mtm = self.mtm();
        let item = NSToolbarItem::initWithItemIdentifier(
            NSToolbarItem::alloc(mtm),
            &NSString::from_str(pane.identifier()),
        );
        item.setLabel(&NSString::from_str(text(pane.title())));
        item.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(pane.symbol()),
                None,
            )
            .as_deref(),
        );
        unsafe {
            item.setTarget(Some(self));
            item.setAction(Some(sel!(selectSettingsPane:)));
        }
        item
    }

    /// Recreates all controls from the current settings.
    fn rebuild(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let mtm = self.mtm();
        let pane = self.ivars().pane.get();
        // Like macOS's settings windows, the title names the pane.
        window.setTitle(&NSString::from_str(text(pane.title())));
        if let Some(toolbar) = window.toolbar() {
            // Labels follow the interface language.
            for item in toolbar.items().iter() {
                if let Some(shown) = Pane::from_identifier(&item.itemIdentifier().to_string()) {
                    item.setLabel(&NSString::from_str(text(shown.title())));
                }
            }
            toolbar.setSelectedItemIdentifier(Some(&NSString::from_str(pane.identifier())));
        }

        let content = NSStackView::new(mtm);
        content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        content.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        content.setSpacing(14.0);
        content.setEdgeInsets(objc2_foundation::NSEdgeInsets {
            top: CONTENT_INSET,
            left: CONTENT_INSET,
            bottom: CONTENT_INSET,
            right: CONTENT_INSET,
        });

        content.addArrangedSubview(&form(self.pane_rows(pane, mtm), mtm));
        // Keeps the width when a pane's controls are narrow.
        content
            .widthAnchor()
            .constraintGreaterThanOrEqualToConstant(WINDOW_WIDTH)
            .setActive(true);

        window.setContentView(Some(&content));
        let size = content.fittingSize();
        self.resize_keeping_top(window, NSSize::new(WINDOW_WIDTH, size.height));
    }

    /// The rows of `pane`.
    fn pane_rows(&self, pane: Pane, mtm: MainThreadMarker) -> Vec<(Text, Retained<NSView>)> {
        match pane {
            Pane::General => vec![
                (Text::SettingsLanguage, self.language_popup(mtm)),
                (Text::SettingsSearchEngine, self.search_engine_popup(mtm)),
                (Text::SettingsDefaultBrowser, self.default_browser_row(mtm)),
            ],
            Pane::Tabs => vec![
                (Text::SettingsTabLayout, self.tab_layout_popup(mtm)),
                (Text::SettingsSleepTabs, self.sleep_tabs_row(mtm)),
                (Text::SettingsSiteRoutes, self.site_routes_list(mtm)),
            ],
            Pane::Websites => vec![
                (Text::SettingsAutoplay, self.autoplay_checkbox(mtm)),
                (Text::SettingsLocation, self.location_popup(mtm)),
                (
                    Text::SettingsSitePermissions,
                    self.site_permissions_list(mtm),
                ),
                (Text::SettingsSiteLooks, self.site_looks_list(mtm)),
            ],
            Pane::Privacy => vec![
                (Text::SettingsProtection, self.protection_row(mtm)),
                (Text::SettingsProtectionOff, self.disabled_sites_list(mtm)),
                (Text::SettingsHistory, self.history_row(mtm)),
                (Text::SettingsLiveFolders, self.live_folders_list(mtm)),
                (Text::SettingsGitHub, self.github_row(mtm)),
                (Text::SettingsWebsiteData, self.website_data_row(mtm)),
            ],
            Pane::Containers => vec![(Text::SettingsCookieJars, self.containers_list(mtm))],
            Pane::Extensions => {
                vec![(Text::SettingsInstalledExtensions, self.extensions_list(mtm))]
            }
            Pane::Shortcuts => vec![(Text::SettingsMenuCommands, self.shortcuts_list(mtm))],
        }
    }

    /// Keyboard shortcuts (decision 39): every menu command with its
    /// shortcut. Clicking a shortcut records a new one; ↺ goes back to the
    /// built-in one.
    fn shortcuts_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        list.setSpacing(2.0);
        let recording = self
            .ivars()
            .recording
            .borrow()
            .as_ref()
            .map(|(command, _)| command.clone());
        let mut current_menu = String::new();
        for entry in crate::app::menu_shortcuts::entries(mtm) {
            if entry.menu != current_menu {
                // A heading per menu, like the menu bar.
                let heading = NSTextField::labelWithString(&NSString::from_str(&entry.menu), mtm);
                heading.setFont(Some(&NSFont::boldSystemFontOfSize(11.0)));
                heading.setTextColor(Some(&NSColor::secondaryLabelColor()));
                if !current_menu.is_empty() {
                    list.setCustomSpacing_afterView(
                        10.0,
                        &list.arrangedSubviews().lastObject().unwrap(),
                    );
                }
                list.addArrangedSubview(&heading);
                current_menu = entry.menu.clone();
            }
            let title = NSTextField::labelWithString(&NSString::from_str(&entry.title), mtm);
            title.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingHead);
            title
                .widthAnchor()
                .constraintEqualToConstant(SHORTCUT_TITLE_WIDTH)
                .setActive(true);
            if entry.changed {
                title.setFont(Some(&NSFont::boldSystemFontOfSize(13.0)));
            }
            let shown = if recording.as_deref() == Some(entry.command.as_str()) {
                text(Text::SettingsShortcutRecording).to_string()
            } else {
                entry
                    .current
                    .as_ref()
                    .map_or_else(|| "—".to_string(), |shortcut| shortcut.display())
            };
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(&shown),
                    Some(self),
                    Some(sel!(recordShortcut:)),
                    mtm,
                )
            };
            button.setIdentifier(Some(&NSString::from_str(&entry.command)));
            button.setControlSize(objc2_app_kit::NSControlSize::Small);
            button
                .widthAnchor()
                .constraintEqualToConstant(SHORTCUT_BUTTON_WIDTH)
                .setActive(true);
            name_row_button(&button, Text::SettingsShortcutChange, &entry.title);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(6.0);
            row.addArrangedSubview(&title);
            row.addArrangedSubview(&button);
            if entry.changed {
                let reset = unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &NSString::from_str("↺"),
                        Some(self),
                        Some(sel!(resetShortcut:)),
                        mtm,
                    )
                };
                reset.setIdentifier(Some(&NSString::from_str(&entry.command)));
                reset.setBordered(false);
                reset.setToolTip(Some(&NSString::from_str(text(Text::SettingsShortcutReset))));
                name_row_button(&reset, Text::SettingsShortcutReset, &entry.title);
                row.addArrangedSubview(&reset);
            }
            list.addArrangedSubview(&row);
        }
        let scroll = objc2_app_kit::NSScrollView::new(mtm);
        scroll.setHasVerticalScroller(true);
        scroll.setDrawsBackground(false);
        scroll.setDocumentView(Some(&list));
        list.layoutSubtreeIfNeeded();
        let list_size = list.fittingSize();
        list.setFrameSize(list_size);
        scroll
            .widthAnchor()
            .constraintEqualToConstant(list_size.width + 20.0)
            .setActive(true);
        scroll
            .heightAnchor()
            .constraintEqualToConstant(SHORTCUT_LIST_HEIGHT)
            .setActive(true);
        // A stack view is not flipped: start the list at its top.
        let top = (list_size.height - SHORTCUT_LIST_HEIGHT).max(0.0);
        scroll.contentView().scrollToPoint(NSPoint::new(0.0, top));
        scroll.reflectScrolledClipView(&scroll.contentView());

        let reset_all = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsShortcutResetAll)),
                Some(self),
                Some(sel!(resetAllShortcuts:)),
                mtm,
            )
        };
        stacked(
            vec![
                Retained::into_super(scroll),
                into_view(reset_all),
                note(Text::SettingsShortcutsNote, mtm),
            ],
            mtm,
        )
    }

    /// A key press while a shortcut is being recorded. Returns whether it
    /// was used (and must not reach the window).
    fn record_key(&self, event: &objc2_app_kit::NSEvent) -> bool {
        let Some(command) = self
            .ivars()
            .recording
            .borrow()
            .as_ref()
            .map(|(command, _)| command.clone())
        else {
            return false;
        };
        let mtm = self.mtm();
        let no_modifiers = (event.modifierFlags()
            & (objc2_app_kit::NSEventModifierFlags::Command
                | objc2_app_kit::NSEventModifierFlags::Option
                | objc2_app_kit::NSEventModifierFlags::Control
                | objc2_app_kit::NSEventModifierFlags::Shift))
            .is_empty();
        match event.keyCode() {
            ESCAPE_KEY_CODE => {}
            DELETE_KEY_CODE | FORWARD_DELETE_KEY_CODE if no_modifiers => {
                crate::app::menu_shortcuts::set(&command, None, mtm);
            }
            _ => {
                let Some(shortcut) = crate::app::menu_shortcuts::shortcut_from_event(event)
                    .filter(crate::model::shortcuts::Shortcut::is_usable)
                else {
                    // Needs ⌘ or ⌃ (or an F-key): keep listening.
                    objc2_app_kit::NSBeep();
                    return true;
                };
                if !self.take_shortcut_from_owner(&shortcut, &command) {
                    return true;
                }
                crate::app::menu_shortcuts::set(&command, Some(shortcut), mtm);
            }
        }
        *self.ivars().recording.borrow_mut() = None;
        self.rebuild();
        true
    }

    /// When another command has `shortcut`, asks whether to move it here;
    /// on yes the other command loses it. Returns whether to go on.
    fn take_shortcut_from_owner(
        &self,
        shortcut: &crate::model::shortcuts::Shortcut,
        command: &str,
    ) -> bool {
        let mtm = self.mtm();
        let Some(owner) = crate::app::menu_shortcuts::owner(shortcut, command, mtm) else {
            return true;
        };
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(
            &text(Text::SettingsShortcutTaken)
                .replace("{shortcut}", &shortcut.display())
                .replace("{command}", &owner.title),
        ));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::SettingsShortcutUseHere)));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return false;
        }
        crate::app::menu_shortcuts::set(&owner.command, None, mtm);
        true
    }

    /// Resizes the window to `content` size with its top edge in place, so
    /// switching panes grows or shrinks it downwards, animated once shown.
    fn resize_keeping_top(&self, window: &NSWindow, content: NSSize) {
        let frame = window.frame();
        let new_frame =
            window.frameRectForContentRect(NSRect::new(NSPoint::new(0.0, 0.0), content));
        let top = frame.origin.y + frame.size.height;
        let resized = NSRect::new(
            NSPoint::new(frame.origin.x, top - new_frame.size.height),
            new_frame.size,
        );
        window.setFrame_display_animate(resized, true, window.isVisible());
    }

    fn tab_layout_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let tabs = self.popup(
            &[text(Text::SettingsTabsTop), text(Text::SettingsTabsSidebar)],
            match settings::tab_layout() {
                TabLayout::Top => 0,
                TabLayout::Sidebar => 1,
            },
            sel!(tabLayoutChanged:),
            mtm,
        );
        into_view(tabs)
    }

    fn language_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut languages = vec![text(Text::MenuLanguageSystem)];
        languages.extend(Language::ALL.iter().map(|language| language.native_name()));
        let selected_language = match settings::language_preference() {
            LanguagePreference::System => 0,
            LanguagePreference::Fixed(language) => {
                Language::ALL
                    .iter()
                    .position(|candidate| *candidate == language)
                    .unwrap_or(0)
                    + 1
            }
        };
        into_view(self.popup(&languages, selected_language, sel!(languageChanged:), mtm))
    }

    fn search_engine_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let engine_names: Vec<&str> = SearchEngine::ALL
            .iter()
            .map(|engine| engine.name())
            .collect();
        let current_engine = SearchEngine::ALL
            .iter()
            .position(|engine| *engine == settings::search_engine())
            .unwrap_or(0);
        into_view(self.popup(
            &engine_names,
            current_engine,
            sel!(searchEngineChanged:),
            mtm,
        ))
    }

    /// The current default browser and the button that makes wong the
    /// default, disabled when it would change nothing.
    fn default_browser_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let state = crate::services::default_browser::current_state();
        let status = match &state {
            DefaultBrowserState::IsDefault => text(Text::SettingsIsDefault).to_string(),
            DefaultBrowserState::Other(name) => {
                text(Text::SettingsDefaultIsOther).replace("{name}", name)
            }
            DefaultBrowserState::NoneSet => text(Text::SettingsDefaultNoneSet).to_string(),
            DefaultBrowserState::NotInstalled => {
                text(Text::SettingsDefaultNotInstalled).to_string()
            }
        };
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(&status), mtm);
        label.setPreferredMaxLayoutWidth(CONTROL_WIDTH + 60.0);
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsMakeDefault)),
                Some(self),
                Some(sel!(makeDefaultBrowser:)),
                mtm,
            )
        };
        button.setEnabled(state.can_make_default());
        let mut rows = vec![into_view(label), into_view(button)];
        if state.can_make_default() {
            rows.push(note(Text::SettingsDefaultNote, mtm));
        }
        stacked(rows, mtm)
    }

    /// "Don't start videos with sound by themselves" with its note.
    fn autoplay_checkbox(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let checkbox = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsBlockAutoplay)),
                Some(self),
                Some(sel!(autoplayToggled:)),
                mtm,
            )
        };
        checkbox.setState(if settings::block_autoplay_with_sound() {
            objc2_app_kit::NSControlStateValueOn
        } else {
            objc2_app_kit::NSControlStateValueOff
        });
        stacked(
            vec![into_view(checkbox), note(Text::SettingsAutoplayNote, mtm)],
            mtm,
        )
    }

    /// History retention pop-up with its note.
    fn history_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let retention_labels: Vec<&str> = HistoryRetention::CHOICES
            .iter()
            .map(|choice| {
                text(match choice {
                    HistoryRetention::Days(1) => Text::RetentionOneDay,
                    HistoryRetention::Days(7) => Text::RetentionOneWeek,
                    HistoryRetention::Days(365) => Text::RetentionOneYear,
                    HistoryRetention::Days(_) => Text::RetentionThirtyDays,
                    HistoryRetention::Forever => Text::RetentionForever,
                })
            })
            .collect();
        let current = HistoryRetention::CHOICES
            .iter()
            .position(|choice| *choice == settings::history_retention())
            .unwrap_or(2);
        let retention = self.popup(
            &retention_labels,
            current,
            sel!(historyRetentionChanged:),
            mtm,
        );
        stacked(
            vec![into_view(retention), note(Text::SettingsHistoryNote, mtm)],
            mtm,
        )
    }

    /// "Remove All Website Data…" with its note.
    fn website_data_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let clear_button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsClearWebsiteData)),
                Some(self),
                Some(sel!(clearWebsiteData:)),
                mtm,
            )
        };
        stacked(
            vec![
                into_view(clear_button),
                note(Text::SettingsClearWebsiteDataNote, mtm),
            ],
            mtm,
        )
    }

    /// The tracker and ad blocking checkbox with its note.
    fn protection_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let checkbox = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsBlockTrackers)),
                Some(self),
                Some(sel!(protectionToggled:)),
                mtm,
            )
        };
        checkbox.setState(if settings::protection_enabled() {
            objc2_app_kit::NSControlStateValueOn
        } else {
            objc2_app_kit::NSControlStateValueOff
        });
        stacked(
            vec![into_view(checkbox), note(Text::SettingsProtectionNote, mtm)],
            mtm,
        )
    }

    /// Installed extensions with an on/off checkbox and "Remove", then
    /// "Add Extension…".
    fn extensions_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for extension in crate::ui::extensions::installed() {
            let toggle = unsafe {
                NSButton::checkboxWithTitle_target_action(
                    &NSString::from_str(&extension.name),
                    Some(self),
                    Some(sel!(extensionToggled:)),
                    mtm,
                )
            };
            toggle.setIdentifier(Some(&NSString::from_str(&extension.id)));
            toggle.setState(if extension.enabled {
                objc2_app_kit::NSControlStateValueOn
            } else {
                objc2_app_kit::NSControlStateValueOff
            });
            let remove = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(Text::SettingsRemove)),
                    Some(self),
                    Some(sel!(removeExtension:)),
                    mtm,
                )
            };
            remove.setIdentifier(Some(&NSString::from_str(&extension.id)));
            name_row_button(&remove, Text::SettingsRemove, &extension.name);
            remove.setControlSize(objc2_app_kit::NSControlSize::Small);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(10.0);
            row.addArrangedSubview(&toggle);
            if extension.has_options {
                let options = unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &NSString::from_str(text(Text::SettingsExtensionOptions)),
                        Some(self),
                        Some(sel!(openExtensionOptions:)),
                        mtm,
                    )
                };
                options.setIdentifier(Some(&NSString::from_str(&extension.id)));
                options.setControlSize(objc2_app_kit::NSControlSize::Small);
                name_row_button(&options, Text::SettingsExtensionOptions, &extension.name);
                row.addArrangedSubview(&options);
            }
            row.addArrangedSubview(&remove);
            rows.push(Retained::into_super(row));
        }
        if rows.is_empty() {
            let empty = NSTextField::labelWithString(
                &NSString::from_str(text(Text::SettingsNoExtensions)),
                mtm,
            );
            empty.setTextColor(Some(&NSColor::secondaryLabelColor()));
            rows.push(into_view(empty));
        }
        let add = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsAddExtension)),
                Some(self),
                Some(sel!(addExtension:)),
                mtm,
            )
        };
        rows.push(into_view(add));
        rows.push(note(Text::SettingsExtensionsNote, mtm));
        stacked(rows, mtm)
    }

    /// "Always refuse" (default) or "Ask" for location requests.
    fn location_popup(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let popup = self.popup(
            &[
                text(Text::SettingsLocationDeny),
                text(Text::SettingsLocationAsk),
            ],
            usize::from(settings::location_requests_allowed()),
            sel!(locationModeChanged:),
            mtm,
        );
        into_view(popup)
    }

    /// Boosted and zapped sites (decision 39): "site — Boost, 3 hidden"
    /// with Remove, or a note on how to add one.
    fn site_looks_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for (site, style) in settings::site_styles().sites {
            let mut parts = Vec::new();
            if !style.boost.is_empty() {
                parts.push(text(Text::SettingsBoosted).to_string());
            }
            if !style.zaps.is_empty() {
                parts.push(
                    text(Text::SettingsZappedCount)
                        .replace("{count}", &style.zaps.len().to_string()),
                );
            }
            let label = NSTextField::labelWithString(
                &NSString::from_str(&format!("{site} — {}", parts.join(", "))),
                mtm,
            );
            let remove = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(Text::SettingsRemove)),
                    Some(self),
                    Some(sel!(removeSiteLook:)),
                    mtm,
                )
            };
            remove.setIdentifier(Some(&NSString::from_str(&site)));
            remove.setControlSize(objc2_app_kit::NSControlSize::Small);
            name_row_button(&remove, Text::SettingsRemove, &site);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(6.0);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&remove);
            rows.push(Retained::into_super(row));
        }
        if rows.is_empty() {
            rows.push(into_view(NSTextField::labelWithString(
                &NSString::from_str(text(Text::SettingsNoSites)),
                mtm,
            )));
        }
        rows.push(note(Text::SettingsSiteLooksNote, mtm));
        stacked(rows, mtm)
    }

    /// One row per remembered camera/microphone answer, each with "Forget".
    fn site_permissions_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let entries = settings::media_permissions();
        let mut rows: Vec<Retained<NSView>> = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let capability = text(match entry.capability {
                    Capability::Camera => Text::SettingsCamera,
                    Capability::Microphone => Text::SettingsMicrophone,
                    Capability::Location => Text::SettingsLocationName,
                });
                let decision = text(match entry.decision {
                    Decision::Allow => Text::SettingsAllowed,
                    Decision::Deny => Text::SettingsDenied,
                });
                let description = format!("{} — {capability}: {decision}", entry.site);
                let label = NSTextField::labelWithString(&NSString::from_str(&description), mtm);
                let forget = unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &NSString::from_str(text(Text::SettingsForget)),
                        Some(self),
                        Some(sel!(forgetSitePermission:)),
                        mtm,
                    )
                };
                forget.setTag(index as isize);
                name_row_button(&forget, Text::SettingsForget, &description);
                forget.setControlSize(objc2_app_kit::NSControlSize::Small);
                let row = NSStackView::new(mtm);
                row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                row.setSpacing(10.0);
                row.addArrangedSubview(&label);
                row.addArrangedSubview(&forget);
                Retained::into_super(row)
            })
            .collect();
        if rows.is_empty() {
            let empty =
                NSTextField::labelWithString(&NSString::from_str(text(Text::SettingsNoSites)), mtm);
            empty.setTextColor(Some(&NSColor::secondaryLabelColor()));
            rows.push(into_view(empty));
        }
        rows.push(note(Text::SettingsSitePermissionsNote, mtm));
        stacked(rows, mtm)
    }

    /// One row per site with protection off, each with a "Turn On" button.
    /// Containers (decision 38): a coloured dot and the name, a Delete
    /// button per container, then "Add Container…" and a note.
    fn containers_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for container in settings::containers().list {
            let name = NSTextField::labelWithString(&NSString::from_str(&container.name), mtm);
            let dot = objc2_app_kit::NSImageView::imageViewWithImage(
                &crate::ui::dialogs::container_ui::dot(&container.color),
                mtm,
            );
            let delete = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(Text::WorkspaceDelete)),
                    Some(self),
                    Some(sel!(deleteContainer:)),
                    mtm,
                )
            };
            delete.setIdentifier(Some(&NSString::from_str(&container.id)));
            delete.setControlSize(objc2_app_kit::NSControlSize::Small);
            name_row_button(&delete, Text::WorkspaceDelete, &container.name);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(6.0);
            row.addArrangedSubview(&dot);
            row.addArrangedSubview(&name);
            row.addArrangedSubview(&delete);
            rows.push(Retained::into_super(row));
        }
        let add = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(text(Text::SettingsAddContainer)),
                Some(self),
                Some(sel!(addContainer:)),
                mtm,
            )
        };
        rows.push(into_view(add));
        rows.push(note(Text::SettingsContainersNote, mtm));
        stacked(rows, mtm)
    }

    /// Signing in to GitHub (decision 42), so live folders can show
    /// private repositories: a button, the code to enter while waiting, or
    /// the account with Sign Out.
    fn github_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        use crate::services::github_auth::SignIn;
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        let button = |title: Text, action: objc2::runtime::Sel| {
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(title)),
                    Some(self),
                    Some(action),
                    mtm,
                )
            };
            into_view(button)
        };
        let line = |content: String| {
            let label = NSTextField::wrappingLabelWithString(&NSString::from_str(&content), mtm);
            label.setPreferredMaxLayoutWidth(CONTROL_WIDTH + 60.0);
            into_view(label)
        };
        if !crate::services::github_auth::is_available() {
            rows.push(line(text(Text::GitHubNotConfigured).to_string()));
            return stacked(rows, mtm);
        }
        match crate::services::github_auth::state() {
            SignIn::SignedOut | SignIn::Failed => {
                if crate::services::github_auth::state() == SignIn::Failed {
                    rows.push(line(text(Text::GitHubFailed).to_string()));
                }
                rows.push(button(Text::GitHubSignIn, sel!(signInToGitHub:)));
            }
            SignIn::Waiting { user_code, .. } => {
                let code = NSTextField::labelWithString(&NSString::from_str(&user_code), mtm);
                code.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
                    20.0,
                    unsafe { objc2_app_kit::NSFontWeightSemibold },
                )));
                code.setSelectable(true);
                rows.push(line(text(Text::GitHubEnterCode).to_string()));
                rows.push(into_view(code));
                let actions = NSStackView::new(mtm);
                actions.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                actions.addArrangedSubview(&button(
                    Text::GitHubCopyAndOpen,
                    sel!(openGitHubVerification:),
                ));
                actions.addArrangedSubview(&button(Text::DialogCancel, sel!(cancelGitHubSignIn:)));
                rows.push(Retained::into_super(actions));
            }
            SignIn::SignedIn { login } => {
                rows.push(line(
                    text(Text::GitHubSignedInAs).replace("{login}", &login),
                ));
                let actions = NSStackView::new(mtm);
                actions.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                actions.addArrangedSubview(&button(
                    Text::GitHubChooseRepositories,
                    sel!(chooseGitHubRepositories:),
                ));
                actions.addArrangedSubview(&button(Text::GitHubSignOut, sel!(signOutOfGitHub:)));
                actions.addArrangedSubview(&button(
                    Text::GitHubRevoke,
                    sel!(openGitHubAuthorizations:),
                ));
                rows.push(Retained::into_super(actions));
            }
        }
        rows.push(note(Text::GitHubNote, mtm));
        stacked(rows, mtm)
    }

    /// Live folders (decision 39): every address wong itself contacts,
    /// with Remove, and a note saying how and when.
    fn live_folders_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for folder in settings::live_folders().list {
            let label = NSTextField::labelWithString(
                &NSString::from_str(&format!(
                    "{} — {}",
                    folder.name,
                    folder.source.request_address()
                )),
                mtm,
            );
            // Long API addresses are cut in the middle rather than widening
            // the window; the full address is in the tooltip.
            label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
            label.setSelectable(true);
            label.setToolTip(Some(&NSString::from_str(&folder.source.request_address())));
            label.setContentCompressionResistancePriority_forOrientation(
                objc2_app_kit::NSLayoutPriorityDefaultLow,
                objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
            );
            label
                .widthAnchor()
                .constraintLessThanOrEqualToConstant(LIVE_FOLDER_LABEL_WIDTH)
                .setActive(true);
            let remove = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(Text::SettingsRemove)),
                    Some(self),
                    Some(sel!(removeLiveFolder:)),
                    mtm,
                )
            };
            remove.setIdentifier(Some(&NSString::from_str(&folder.id)));
            remove.setControlSize(objc2_app_kit::NSControlSize::Small);
            name_row_button(&remove, Text::SettingsRemove, &folder.name);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(6.0);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&remove);
            rows.push(Retained::into_super(row));
        }
        rows.push(note(Text::SettingsLiveFoldersNote, mtm));
        stacked(rows, mtm)
    }

    /// Site routing (decision 39): "site → workspace" with Remove, or a
    /// note on how to add one.
    fn site_routes_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let workspaces = settings::workspaces();
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        for route in settings::site_routes().list {
            let workspace = workspaces
                .get(&route.workspace)
                .map(|workspace| workspace.name.clone())
                .unwrap_or_default();
            let label = NSTextField::labelWithString(
                &NSString::from_str(&format!("{} → {workspace}", route.domain)),
                mtm,
            );
            let remove = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(text(Text::SettingsRemove)),
                    Some(self),
                    Some(sel!(removeSiteRoute:)),
                    mtm,
                )
            };
            remove.setIdentifier(Some(&NSString::from_str(&route.domain)));
            remove.setControlSize(objc2_app_kit::NSControlSize::Small);
            name_row_button(&remove, Text::SettingsRemove, &route.domain);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setSpacing(10.0);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&remove);
            rows.push(Retained::into_super(row));
        }
        if rows.is_empty() {
            let empty =
                NSTextField::labelWithString(&NSString::from_str(text(Text::SettingsNoSites)), mtm);
            empty.setTextColor(Some(&NSColor::secondaryLabelColor()));
            rows.push(into_view(empty));
        }
        rows.push(note(Text::SettingsSiteRoutesNote, mtm));
        stacked(rows, mtm)
    }

    /// "Sleep tabs:" pop-up with a note (decision 39).
    fn sleep_tabs_row(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        use crate::model::tab_sleep::SleepAfter;
        let labels: Vec<&str> = SleepAfter::CHOICES
            .iter()
            .map(|choice| {
                text(match choice {
                    SleepAfter::Never => Text::SleepNever,
                    SleepAfter::Minutes(15) => Text::SleepAfter15,
                    SleepAfter::Minutes(60) => Text::SleepAfter60,
                    SleepAfter::Minutes(120) => Text::SleepAfter120,
                    SleepAfter::Minutes(_) => Text::SleepAfter30,
                })
            })
            .collect();
        let current = SleepAfter::CHOICES
            .iter()
            .position(|choice| *choice == settings::sleep_tabs_after())
            .unwrap_or(2);
        let popup = self.popup(&labels, current, sel!(sleepTabsChanged:), mtm);
        stacked(
            vec![into_view(popup), note(Text::SettingsSleepTabsNote, mtm)],
            mtm,
        )
    }

    fn disabled_sites_list(&self, mtm: MainThreadMarker) -> Retained<NSView> {
        let sites = settings::protection_disabled_sites();
        if sites.is_empty() {
            let empty =
                NSTextField::labelWithString(&NSString::from_str(text(Text::SettingsNoSites)), mtm);
            empty.setTextColor(Some(&NSColor::secondaryLabelColor()));
            return into_view(empty);
        }
        let rows: Vec<Retained<NSView>> = sites
            .iter()
            .enumerate()
            .map(|(index, site)| {
                let name = NSTextField::labelWithString(&NSString::from_str(site), mtm);
                let turn_on = unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &NSString::from_str(text(Text::SettingsTurnProtectionOn)),
                        Some(self),
                        Some(sel!(enableProtectionForSite:)),
                        mtm,
                    )
                };
                turn_on.setTag(index as isize);
                name_row_button(&turn_on, Text::SettingsTurnProtectionOn, site);
                turn_on.setControlSize(objc2_app_kit::NSControlSize::Small);
                let row = NSStackView::new(mtm);
                row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
                row.setSpacing(10.0);
                row.addArrangedSubview(&name);
                row.addArrangedSubview(&turn_on);
                Retained::into_super(row)
            })
            .collect();
        stacked(rows, mtm)
    }

    fn popup(
        &self,
        titles: &[&str],
        selected: usize,
        action: objc2::runtime::Sel,
        mtm: MainThreadMarker,
    ) -> Retained<NSPopUpButton> {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(CONTROL_WIDTH, 26.0));
        let popup: Retained<NSPopUpButton> =
            unsafe { msg_send![NSPopUpButton::alloc(mtm), initWithFrame: frame, pullsDown: false] };
        for title in titles {
            popup.addItemWithTitle(&NSString::from_str(title));
        }
        popup.selectItemAtIndex(selected as isize);
        // Same width for every pop-up, whatever its longest title.
        popup
            .widthAnchor()
            .constraintEqualToConstant(CONTROL_WIDTH)
            .setActive(true);
        unsafe {
            popup.setTarget(Some(self));
            popup.setAction(Some(action));
        }
        popup
    }

    fn confirm_and_clear_website_data(&self) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(text(Text::ClearWebsiteDataTitle)));
        alert.setInformativeText(&NSString::from_str(text(
            Text::SettingsClearWebsiteDataNote,
        )));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogRemove)));
        alert.addButtonWithTitle(&NSString::from_str(text(Text::DialogCancel)));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let types = unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) };
        let done = RcBlock::new(|| {});
        // The shared store and every container's (decision 38).
        for store in crate::services::web_view_configuration::all_persistent_data_stores(mtm) {
            unsafe {
                store.removeDataOfTypes_modifiedSince_completionHandler(
                    &types,
                    &NSDate::distantPast(),
                    &done,
                )
            };
        }
    }
}

/// Key codes the recorder treats specially.
const ESCAPE_KEY_CODE: u16 = 53;
const DELETE_KEY_CODE: u16 = 51;
const FORWARD_DELETE_KEY_CODE: u16 = 117;

thread_local! {
    static RECORDER_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Installs, once, the key watcher that feeds a shortcut being recorded:
/// while a command waits for its new shortcut, the next key press goes to
/// it instead of the menu bar (so ⌘W can be recorded without closing the
/// window). Esc cancels; Delete removes the shortcut.
fn install_shortcut_recorder() {
    if RECORDER_INSTALLED.get() {
        return;
    }
    RECORDER_INSTALLED.set(true);
    let handler = RcBlock::new(|event: std::ptr::NonNull<objc2_app_kit::NSEvent>| {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        let controller = CONTROLLER.with(|cell| cell.get().cloned());
        match controller {
            Some(controller) if controller.record_key(event_ref) => std::ptr::null_mut(),
            _ => event.as_ptr(),
        }
    });
    let _token = unsafe {
        objc2_app_kit::NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            objc2_app_kit::NSEventMask::KeyDown,
            &handler,
        )
    };
}

/// The toolbar's items: one per pane, in order.
fn pane_identifiers() -> Retained<NSArray<NSString>> {
    let identifiers: Vec<Retained<NSString>> = Pane::ALL
        .iter()
        .map(|pane| NSString::from_str(pane.identifier()))
        .collect();
    NSArray::from_retained_slice(&identifiers)
}

/// Label/control rows: labels right-aligned in the first column, controls
/// left-aligned in the second, like macOS settings panes.
fn form(rows: Vec<(Text, Retained<NSView>)>, mtm: MainThreadMarker) -> Retained<NSGridView> {
    let grid_rows: Vec<Retained<NSArray<NSView>>> = rows
        .into_iter()
        .map(|(label, control)| {
            let label_text = text(label);
            // VoiceOver reads the row label with a pop-up (for example
            // "Tabs, Top, pop up button"), not only its value. Linking with
            // a title element is not reported for pop-ups in a grid, so the
            // label is given as text. Checkboxes and buttons already carry
            // their own titles.
            if let Some(popup) = row_popup(&control) {
                popup.setAccessibilityLabel(Some(&NSString::from_str(
                    label_text.trim_end_matches(':'),
                )));
            }
            let label = NSTextField::labelWithString(&NSString::from_str(label_text), mtm);
            NSArray::from_retained_slice(&[into_view(label), control])
        })
        .collect();
    let grid = NSGridView::gridViewWithViews(&NSArray::from_retained_slice(&grid_rows), mtm);
    grid.setRowSpacing(12.0);
    grid.setColumnSpacing(12.0);
    let label_column = grid.columnAtIndex(0);
    label_column.setXPlacement(NSGridCellPlacement::Trailing);
    label_column.setWidth(LABEL_COLUMN_WIDTH);
    grid.setRowAlignment(objc2_app_kit::NSGridRowAlignment::FirstBaseline);
    grid
}

/// The pop-up a form row holds: the control itself, or one directly
/// inside it when the row stacks the pop-up above a note.
fn row_popup(control: &NSView) -> Option<Retained<NSPopUpButton>> {
    if let Some(popup) = control.downcast_ref::<NSPopUpButton>() {
        return Some(popup.retain());
    }
    control
        .subviews()
        .iter()
        .find_map(|child| child.downcast::<NSPopUpButton>().ok())
}

/// Gives a button that repeats on every row a spoken label naming its row
/// ("Remove: uBlock Origin"), so VoiceOver users know which row it acts on.
fn name_row_button(button: &NSButton, action: Text, row_subject: &str) {
    let label = format!("{}: {row_subject}", text(action));
    button.setAccessibilityLabel(Some(&NSString::from_str(&label)));
}

fn stacked(views: Vec<Retained<NSView>>, mtm: MainThreadMarker) -> Retained<NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
    stack.setSpacing(6.0);
    for view in &views {
        stack.addArrangedSubview(view);
    }
    Retained::into_super(stack)
}

fn note(content: Text, mtm: MainThreadMarker) -> Retained<NSView> {
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text(content)), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(11.0)));
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label.setPreferredMaxLayoutWidth(CONTROL_WIDTH + 60.0);
    into_view(label)
}

/// Upcasts any AppKit control to `NSView`.
fn into_view<T>(view: Retained<T>) -> Retained<NSView>
where
    T: objc2::Message + AsRef<NSView>,
{
    view.as_ref().retain()
}
