//! The Settings window (wong > Settings…, ⌘,), project decision 23.
//!
//! One pane per category (decision 40, `panes`): General, Search, Tabs,
//! Websites, Privacy, Containers, Extensions and Shortcuts. The panes are picked
//! from the round's segmented picker at the top of the window
//! (`design::segments`, decision 56c): a toolbar tints the chosen pane
//! with the system accent, and the round's selections are neutral fills. Each pane is
//! label/control rows, except Search and Shortcuts, whose lists fill a
//! wider window; the window takes the pane's size and its title.
//!
//! Look (decision 55, step S7): the window stands on the window colour
//! token, labels and notes use the text tokens, on/off settings are the
//! round's own switch, small row actions are chip buttons, and the tab
//! layout and density are option cards (`design::option_cards`).
//!
//! Every change is saved immediately and applied to open windows; there is
//! no Apply button, as in macOS's own settings windows. The contents are
//! rebuilt each time the window is shown or a setting changes, so labels
//! follow the current language and the site list is always current.
//!
//! Each pane's rows are built in its own file (`general_pane`,
//! `search_pane`, `tabs_pane`, `websites_pane`, `privacy_pane`,
//! `containers_pane`, `extensions_pane`, `shortcuts_pane`); `form` holds the row helpers they share. This file
//! keeps the window, its pane picker and the Objective-C action methods.

mod containers_pane;
mod extensions_pane;
mod form;
mod general_pane;
pub mod panes;
mod privacy_pane;
mod search_pane;
mod shortcuts_pane;
mod tabs_pane;
mod websites_pane;

use std::cell::{Cell, OnceCell, RefCell};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSBackingStoreType, NSButton,
    NSColor, NSFont, NSGridCellPlacement, NSGridView, NSPopUpButton, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSDate, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebsiteDataStore;

use self::form::{form, into_view, name_row_button, note, note_of_width, stacked, wide_note};
use self::shortcuts_pane::install_shortcut_recorder;
use crate::localization::{Language, Text, text};
use crate::model::site_permissions::{Capability, Decision};
use crate::services::default_browser::DefaultBrowserState;
use crate::services::settings::{self, HistoryRetention, LanguagePreference, TabLayout};
use crate::ui::browser_window::BrowserWindowController;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::segments::Segments;
use crate::ui::design::{colors, panel, space, type_size};
use crate::ui::settings_window::panes::Pane;
use objc2_app_kit::NSUserInterfaceItemIdentification;
use objc2_app_kit::{NSControlTextEditingDelegate, NSTableViewDataSource, NSTableViewDelegate};

/// Widest a live folder's row label gets in Settings, in points.
const LIVE_FOLDER_LABEL_WIDTH: f64 = 240.0;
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

    /// Required by `NSTableViewDelegate`; no method is used.
    unsafe impl NSControlTextEditingDelegate for SettingsWindowController {}

    /// The Shortcuts list (`shortcuts_pane::shortcut_rows`).
    unsafe impl NSTableViewDataSource for SettingsWindowController {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _table: &objc2_app_kit::NSTableView) -> isize {
            isize::try_from(self.shortcut_list_row_count()).unwrap_or(0)
        }
    }

    unsafe impl NSTableViewDelegate for SettingsWindowController {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for_row(
            &self,
            _table: &objc2_app_kit::NSTableView,
            _column: Option<&objc2_app_kit::NSTableColumn>,
            row: isize,
        ) -> Option<Retained<NSView>> {
            usize::try_from(row)
                .ok()
                .and_then(|row| self.shortcut_list_row_view(row))
        }

        #[unsafe(method(tableView:heightOfRow:))]
        fn height_of_row(&self, _table: &objc2_app_kit::NSTableView, row: isize) -> f64 {
            usize::try_from(row).map_or(0.0, |row| self.shortcut_list_row_height(row))
        }

        /// Rows are not selectable: their chips are the controls.
        #[unsafe(method(tableView:shouldSelectRow:))]
        fn should_select_row(&self, _table: &objc2_app_kit::NSTableView, _row: isize) -> bool {
            false
        }
    }

    impl SettingsWindowController {
        /// A segment of the pane picker; its tag is the pane's place in
        /// `Pane::ALL`.
        #[unsafe(method(selectSettingsPane:))]
        fn select_settings_pane(&self, sender: &NSButton) {
            let pane = usize::try_from(sender.tag())
                .ok()
                .and_then(|position| Pane::ALL.get(position).copied());
            if let Some(pane) = pane {
                settings::set_last_settings_pane(pane.identifier());
                self.ivars().pane.set(pane);
                self.rebuild();
            }
        }

        /// Settings > Tabs > Density (decision 50). Tab rows follow at
        /// once; controls built with the window follow in new windows.
        #[unsafe(method(densityChanged:))]
        fn density_changed(&self, sender: &NSButton) {
            // The sender is an option card; the second one is Compact.
            settings::set_compact_density(sender.tag() == 1);
            crate::app::app_delegate::apply_density();
            BrowserWindowController::apply_settings_to_all_windows();
            self.rebuild();
        }

        /// Settings > Tabs > ⌃Tab (decision 50).
        #[unsafe(method(controlTabOrderChanged:))]
        fn control_tab_order_changed(&self, sender: &NSPopUpButton) {
            settings::set_control_tab_in_tab_order(sender.indexOfSelectedItem() == 1);
        }

        /// Settings > Tabs > Hiding the sidebar (decision 50).
        #[unsafe(method(sidebarHidingChanged:))]
        fn sidebar_hiding_changed(&self, sender: &NSPopUpButton) {
            settings::set_sidebar_hides_to_rail(sender.indexOfSelectedItem() == 1);
        }

        /// A tab layout card; its tag is its position among the cards.
        #[unsafe(method(tabLayoutChanged:))]
        fn tab_layout_changed(&self, sender: &NSButton) {
            let card = usize::try_from(sender.tag()).ok().and_then(|position| tabs_pane::TAB_LAYOUT_CARDS.get(position));
            if let Some((layout, _, _)) = card {
                settings::set_tab_layout(*layout);
                BrowserWindowController::apply_settings_to_all_windows();
                self.rebuild();
            }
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

        /// Settings > Websites > JSON (decision 48); applies from the next
        /// page load.
        #[unsafe(method(formatJsonToggled:))]
        fn format_json_toggled(&self, sender: &NSButton) {
            settings::set_format_json(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// Minimum font size pop-up; index into
        /// `MinimumFontSize::choices`. Open tabs follow at once.
        #[unsafe(method(minimumFontSizeChanged:))]
        fn minimum_font_size_changed(&self, sender: &NSPopUpButton) {
            let index = usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0);
            let choices = crate::model::minimum_font_size::MinimumFontSize::choices();
            if let Some(choice) = choices.get(index) {
                settings::set_minimum_font_size(*choice);
                BrowserWindowController::minimum_font_size_changed();
            }
        }

        /// Settings > General > Developer (decision 57): open tabs
        /// become inspectable, or stop being so, at once.
        #[unsafe(method(developerToolsToggled:))]
        fn developer_tools_toggled(&self, sender: &NSButton) {
            settings::set_developer_tools(sender.state() == objc2_app_kit::NSControlStateValueOn);
            BrowserWindowController::developer_tools_changed();
        }

        /// Settings > General > Downloads > "Choose…" (decision 57).
        #[unsafe(method(chooseDownloadFolder:))]
        fn choose_download_folder(&self, _sender: Option<&AnyObject>) {
            let current = settings::download_folder()
                .unwrap_or_else(crate::services::downloads::file_names::downloads_folder);
            let chosen = crate::ui::dialogs::download_dialogs::choose_download_folder(&current, self.mtm());
            if let Some(chosen) = chosen {
                let standard = crate::services::downloads::file_names::downloads_folder();
                settings::set_download_folder((chosen != standard).then_some(chosen.as_path()));
                self.rebuild();
            }
        }

        /// Settings > General > Downloads > "Use Downloads": back to the
        /// standard folder.
        #[unsafe(method(useStandardDownloadFolder:))]
        fn use_standard_download_folder(&self, _sender: Option<&AnyObject>) {
            settings::set_download_folder(None);
            self.rebuild();
        }

        /// Settings > General > Downloads > "Ask where to save each
        /// file".
        #[unsafe(method(askWhereToSaveToggled:))]
        fn ask_where_to_save_toggled(&self, sender: &NSButton) {
            settings::set_ask_where_to_save(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// Settings > Tabs > tab previews (decision 57). A card that is
        /// on screen goes by itself: it asks the setting while it shows.
        #[unsafe(method(tabPreviewsToggled:))]
        fn tab_previews_toggled(&self, sender: &NSButton) {
            settings::set_tab_previews(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// "Don't start videos with sound" checkbox.
        #[unsafe(method(autoplayToggled:))]
        fn autoplay_toggled(&self, sender: &NSButton) {
            settings::set_block_autoplay_with_sound(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// Search engine pop-up; index into `SearchEngines::choices`.
        #[unsafe(method(searchEngineChanged:))]
        fn search_engine_changed(&self, sender: &NSPopUpButton) {
            let index = usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0);
            let mut engines = settings::search_engines();
            if let Some((code, _)) = engines.choices().get(index) {
                engines.set_default(code);
                settings::set_search_engines(&engines);
            }
        }

        /// "Add Search Engine…" (decision 57).
        #[unsafe(method(addSearchEngine:))]
        fn add_search_engine_action(&self, _sender: Option<&AnyObject>) {
            self.add_search_engine();
            self.rebuild();
        }

        /// "Remove" next to an added search engine; its identifier is the
        /// engine's name.
        #[unsafe(method(removeSearchEngine:))]
        fn remove_search_engine(&self, sender: &NSButton) {
            let name = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            let mut engines = settings::search_engines();
            engines.remove(&name);
            settings::set_search_engines(&engines);
            self.rebuild();
        }

        /// Settings > Search > "Add Shortcut…" (decision 60d).
        #[unsafe(method(addSearchShortcut:))]
        fn add_search_shortcut_action(&self, _sender: Option<&AnyObject>) {
            self.add_search_shortcut();
        }

        /// "Edit…" beside a search shortcut; its identifier is the
        /// shortcut's id.
        #[unsafe(method(editSearchShortcut:))]
        fn edit_search_shortcut_action(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            self.edit_search_shortcut(&id);
        }

        /// "Delete" beside a search shortcut; its identifier is the
        /// shortcut's id.
        #[unsafe(method(deleteSearchShortcut:))]
        fn delete_search_shortcut_action(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            self.delete_search_shortcut(&id);
        }

        /// The switch beside a search shortcut; its identifier is the
        /// shortcut's id.
        #[unsafe(method(searchShortcutToggled:))]
        fn search_shortcut_toggled(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            self.toggle_search_shortcut(&id, sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        #[unsafe(method(exportSearchShortcuts:))]
        fn export_search_shortcuts_action(&self, _sender: Option<&AnyObject>) {
            self.export_search_shortcuts();
        }

        #[unsafe(method(importSearchShortcuts:))]
        fn import_search_shortcuts_action(&self, _sender: Option<&AnyObject>) {
            self.import_search_shortcuts();
        }

        #[unsafe(method(restoreSearchShortcuts:))]
        fn restore_search_shortcuts_action(&self, _sender: Option<&AnyObject>) {
            self.restore_search_shortcuts();
        }

        /// Settings > Containers > Private windows (decision 61a): index 0
        /// is None, then `Containers::defined_proxies`.
        #[unsafe(method(privateWindowProxyChanged:))]
        fn private_window_proxy_changed(&self, sender: &NSPopUpButton) {
            self.choose_private_window_proxy(sender.indexOfSelectedItem());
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
            self.start_recording(sender, false);
        }

        /// "+" beside a command: records an extra shortcut (decision 50).
        #[unsafe(method(recordExtraShortcut:))]
        fn record_extra_shortcut(&self, sender: &NSButton) {
            self.start_recording(sender, true);
        }

        /// An extra shortcut's "✕": removes it. The identifier holds it.
        #[unsafe(method(removeExtraShortcut:))]
        fn remove_extra_shortcut(&self, sender: &NSButton) {
            let identifier = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            if let Ok(shortcut) = serde_json::from_str::<crate::model::shortcuts::Shortcut>(&identifier) {
                crate::app::menu_shortcuts::remove_extra(&shortcut, self.mtm());
                self.rebuild();
            }
        }

        #[unsafe(method(shortcutSearchChanged:))]
        fn shortcut_search_changed(&self, sender: &objc2_app_kit::NSSearchField) {
            *self.ivars().shortcut_query.borrow_mut() = sender.stringValue().to_string();
            self.rebuild();
            self.keep_typing_in_shortcut_search();
        }

        #[unsafe(method(shortcutFilterChanged:))]
        fn shortcut_filter_changed(&self, sender: &NSPopUpButton) {
            self.ivars().shortcut_filter.set(usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0));
            self.rebuild();
        }

        #[unsafe(method(shortcutPresetChosen:))]
        fn shortcut_preset_chosen(&self, sender: &NSPopUpButton) {
            self.ivars().shortcut_preset.set(usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0));
        }

        #[unsafe(method(applyShortcutPreset:))]
        fn apply_shortcut_preset_action(&self, _sender: Option<&AnyObject>) {
            self.apply_shortcut_preset();
        }

        #[unsafe(method(exportShortcuts:))]
        fn export_shortcuts_action(&self, _sender: Option<&AnyObject>) {
            self.export_shortcuts();
        }

        #[unsafe(method(importShortcuts:))]
        fn import_shortcuts_action(&self, _sender: Option<&AnyObject>) {
            self.import_shortcuts();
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

        /// "Add Container…": names it and picks a colour and an icon.
        #[unsafe(method(addContainer:))]
        fn add_container(&self, _sender: Option<&AnyObject>) {
            let Some(details) = crate::ui::dialogs::container_ui::ask_details(None, self.mtm()) else { return };
            let mut containers = settings::containers();
            let id = crate::ui::dialogs::container_ui::new_container_id();
            containers.add(&id, &details.name, &details.color, &details.symbol);
            settings::set_containers(&containers);
            crate::ui::browser_window::BrowserWindowController::workspaces_changed();
            self.rebuild();
        }

        /// "Edit…" next to a container; its identifier is the container
        /// id. Changes its name, colour and icon (decision 60 b); its
        /// store, proxy and workspaces stay as they are. Windows show the
        /// change at once (the sidebar heading names the container).
        #[unsafe(method(editContainer:))]
        fn edit_container(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            let Some(container) = settings::containers().get(&id).cloned() else { return };
            let Some(details) = crate::ui::dialogs::container_ui::ask_details(Some(&container), self.mtm()) else { return };
            // Read again: the dialog was modal, but the list is shared.
            let mut containers = settings::containers();
            if containers.edit(&id, &details.name, &details.color, &details.symbol) {
                settings::set_containers(&containers);
                crate::ui::browser_window::BrowserWindowController::workspaces_changed();
            }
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
            let private_source_before = settings::private_window_proxy_source();
            containers.remove(&id);
            settings::set_containers(&containers);
            // Its proxy was the one private windows used: the choice was
            // cleared (decision 63/2), and open private windows follow.
            if private_source_before.is_some() && settings::private_window_proxy_source().is_none() {
                crate::services::web_view_configuration::apply_proxy_settings(self.mtm());
            }
            // Its proxy password has nothing left to serve.
            crate::services::proxy_configuration::save_password(
                &crate::model::containers::ProxyScope::Container(id.clone()),
                None,
            );
            let mut workspaces = settings::workspaces();
            workspaces.clear_container(&id);
            settings::set_workspaces(&workspaces);
            crate::ui::browser_window::BrowserWindowController::workspaces_changed();
            self.rebuild();
        }

        /// "Proxy…" beside a container or the shared store; its identifier
        /// is the container id, or `containers_pane::SHARED_STORE_IDENTIFIER`.
        #[unsafe(method(editProxy:))]
        fn edit_proxy_action(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            self.edit_proxy(&id);
        }

        /// "Remove" next to an extension; its identifier is the extension id.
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

        /// "Forget" next to a per-site setting or zoom level; the
        /// identifier says which.
        #[unsafe(method(forgetSiteSetting:))]
        fn forget_site_setting_action(&self, sender: &NSButton) {
            if let Some(identifier) = sender.identifier() {
                self.forget_site_setting(&identifier.to_string());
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
    /// The command whose new shortcut is being recorded.
    recording: RefCell<Option<shortcuts_pane::Recording>>,
    /// Shortcuts pane: the search text, the filter and preset chosen, a
    /// conflict waiting for confirmation, and the search field (to keep
    /// typing in it after the list is rebuilt).
    shortcut_query: RefCell<String>,
    shortcut_filter: Cell<usize>,
    shortcut_preset: Cell<usize>,
    shortcut_conflict: RefCell<Option<shortcuts_pane::Conflict>>,
    shortcut_search: RefCell<Option<Retained<objc2_app_kit::NSSearchField>>>,
    /// The Shortcuts list's rows and their measured heights, read by the
    /// table as it scrolls (`shortcuts_pane`).
    shortcut_list: RefCell<Vec<shortcuts_pane::ShortcutListItem>>,
    shortcut_row_heights: Cell<shortcuts_pane::RowHeights>,
    /// The Search pane's list while it is shown, so a rebuild keeps how
    /// far it was scrolled (`search_pane`).
    search_list: RefCell<Option<Retained<objc2_app_kit::NSScrollView>>>,
}

thread_local! {
    static CONTROLLER: OnceCell<Retained<SettingsWindowController>> = const { OnceCell::new() };
}

/// Shows the settings window on the Shortcuts pane (Help > Keyboard
/// Shortcuts; decision 50): the searchable list of every shortcut.
pub fn show_shortcuts(mtm: MainThreadMarker) {
    let controller = CONTROLLER.with(|cell| {
        cell.get_or_init(|| SettingsWindowController::new(mtm))
            .clone()
    });
    controller.ivars().pane.set(Pane::Shortcuts);
    show(mtm);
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
    /// Starts recording the main (or an extra) shortcut of the command
    /// named in `sender`'s identifier.
    fn start_recording(&self, sender: &NSButton, extra: bool) {
        let command = sender
            .identifier()
            .map(|id| id.to_string())
            .unwrap_or_default();
        install_shortcut_recorder();
        self.ivars().shortcut_conflict.borrow_mut().take();
        *self.ivars().recording.borrow_mut() = Some(shortcuts_pane::Recording { command, extra });
        sender.setTitle(&NSString::from_str(text(Text::SettingsShortcutRecording)));
    }
}

impl SettingsWindowController {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SettingsWindowState {
            window: OnceCell::new(),
            // Reopens on the pane last shown (decision 50).
            pane: Cell::new(
                settings::last_settings_pane()
                    .and_then(|identifier| Pane::from_identifier(&identifier))
                    .unwrap_or_default(),
            ),
            recording: RefCell::new(None),
            shortcut_query: RefCell::new(String::new()),
            shortcut_filter: Cell::new(0),
            shortcut_preset: Cell::new(0),
            shortcut_conflict: RefCell::new(None),
            shortcut_search: RefCell::new(None),
            shortcut_list: RefCell::new(Vec::new()),
            shortcut_row_heights: Cell::new(shortcuts_pane::RowHeights::default()),
            search_list: RefCell::new(None),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(Pane::default().window_width(), 400.0),
                ),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        // The window's ground, as in a browser window (decision 55), up
        // to its top edge: the title bar draws nothing of its own.
        window.setTitlebarAppearsTransparent(true);
        window.setBackgroundColor(Some(&colors::WINDOW.color()));
        let _ = this.ivars().window.set(window);
        this
    }

    /// Recreates all controls from the current settings.
    fn rebuild(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let mtm = self.mtm();
        let pane = self.ivars().pane.get();
        // Kept only while the Search pane is rebuilt in place.
        let search_offset = self.search_list_offset().filter(|_| pane == Pane::Search);
        self.ivars().search_list.borrow_mut().take();
        // Like macOS's settings windows, the title names the pane.
        window.setTitle(&NSString::from_str(text(pane.title())));

        let content = NSStackView::new(mtm);
        content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        content.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        content.setSpacing(space::MEDIUM);
        content.setEdgeInsets(objc2_foundation::NSEdgeInsets {
            top: CONTENT_INSET,
            left: CONTENT_INSET,
            bottom: CONTENT_INSET,
            right: CONTENT_INSET,
        });

        let width = pane.window_width();
        // The pane picker: one segment per pane, the shown one a neutral
        // fill with a hairline. Built anew with the window, so its words
        // follow the interface language.
        let titles: Vec<&str> = Pane::ALL.iter().map(|pane| text(pane.title())).collect();
        let shown = Pane::ALL
            .iter()
            .position(|candidate| *candidate == pane)
            .unwrap_or(0);
        let picker = Segments::new(&titles, shown, sel!(selectSettingsPane:), self, mtm);
        content.addArrangedSubview(picker.view());
        content.setCustomSpacing_afterView(space::EXTRA_LARGE, picker.view());
        picker
            .view()
            .widthAnchor()
            .constraintEqualToConstant(width - 2.0 * CONTENT_INSET)
            .setActive(true);
        match pane {
            // The command list uses the window's whole width; a label
            // column would take a quarter of it for one word.
            Pane::Shortcuts => content.addArrangedSubview(&self.shortcuts_list(mtm)),
            // Each shortcut's row needs the window's width (`search_pane`).
            Pane::Search => content.addArrangedSubview(&self.search_shortcuts_pane(mtm)),
            _ => content.addArrangedSubview(&form(self.pane_rows(pane, mtm), mtm)),
        }
        // Keeps the width when a pane's controls are narrow.
        content
            .widthAnchor()
            .constraintGreaterThanOrEqualToConstant(width)
            .setActive(true);

        window.setContentView(Some(&content));
        let size = content.fittingSize();
        self.resize_keeping_top(window, NSSize::new(width, size.height));
        if let Some(offset) = search_offset {
            self.scroll_search_list_to(offset);
        }
    }

    /// The rows of `pane`.
    fn pane_rows(&self, pane: Pane, mtm: MainThreadMarker) -> Vec<(Text, Retained<NSView>)> {
        match pane {
            Pane::General => vec![
                (Text::SettingsLanguage, self.language_popup(mtm)),
                (Text::SettingsSearchEngine, self.search_engine_popup(mtm)),
                (Text::SettingsSearchEngines, self.custom_engines_list(mtm)),
                (Text::SettingsDownloads, self.downloads_row(mtm)),
                (Text::SettingsDefaultBrowser, self.default_browser_row(mtm)),
                (Text::SettingsDeveloper, self.developer_row(mtm)),
            ],
            Pane::Tabs => vec![
                (Text::SettingsTabLayout, self.tab_layout_cards(mtm)),
                (Text::SettingsDensity, self.density_cards(mtm)),
                (Text::SettingsHideSidebar, self.sidebar_hiding_popup(mtm)),
                (Text::SettingsControlTab, self.control_tab_popup(mtm)),
                (Text::SettingsSleepTabs, self.sleep_tabs_row(mtm)),
                (Text::SettingsTabPreviews, self.tab_previews_row(mtm)),
                (Text::SettingsSiteRoutes, self.site_routes_list(mtm)),
            ],
            Pane::Websites => vec![
                (Text::SettingsAutoplay, self.autoplay_switch(mtm)),
                (
                    Text::SettingsMinimumFontSize,
                    self.minimum_font_size_popup(mtm),
                ),
                (Text::SettingsJson, self.format_json_switch(mtm)),
                (Text::SettingsLocation, self.location_popup(mtm)),
                (
                    Text::SettingsSitePermissions,
                    self.site_permissions_list(mtm),
                ),
                (Text::SettingsSiteSettings, self.site_settings_list(mtm)),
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
            Pane::Containers => vec![
                (Text::SettingsCookieJars, self.containers_list(mtm)),
                (
                    Text::SettingsPrivateWindowProxy,
                    self.private_window_proxy_row(mtm),
                ),
            ],
            Pane::Extensions => {
                vec![(Text::SettingsInstalledExtensions, self.extensions_list(mtm))]
            }
            // Not forms: these panes fill the window (`rebuild`).
            Pane::Shortcuts | Pane::Search => Vec::new(),
        }
    }

    /// Resizes the window to `content` size with its top edge and its
    /// horizontal centre in place, so switching panes grows or shrinks it
    /// downwards, animated once shown.
    fn resize_keeping_top(&self, window: &NSWindow, content: NSSize) {
        let frame = window.frame();
        let new_frame =
            window.frameRectForContentRect(NSRect::new(NSPoint::new(0.0, 0.0), content));
        let top = frame.origin.y + frame.size.height;
        // A wider pane (Shortcuts) grows to both sides, so the picker's
        // middle stays where it was.
        let left = frame.origin.x + (frame.size.width - new_frame.size.width) / 2.0;
        let resized = NSRect::new(
            NSPoint::new(left, top - new_frame.size.height),
            new_frame.size,
        );
        window.setFrame_display_animate(resized, true, window.isVisible());
    }

    fn popup(
        &self,
        titles: &[&str],
        selected: usize,
        action: objc2::runtime::Sel,
        mtm: MainThreadMarker,
    ) -> Retained<NSPopUpButton> {
        self.popup_of_width(titles, selected, action, CONTROL_WIDTH, mtm)
    }

    /// [`Self::popup`] `width` points wide, for a pop-up whose items are
    /// longer than a word or two (a proxy's owner and summary).
    fn popup_of_width(
        &self,
        titles: &[&str],
        selected: usize,
        action: objc2::runtime::Sel,
        width: f64,
        mtm: MainThreadMarker,
    ) -> Retained<NSPopUpButton> {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, 26.0));
        let popup: Retained<NSPopUpButton> =
            unsafe { msg_send![NSPopUpButton::alloc(mtm), initWithFrame: frame, pullsDown: false] };
        for title in titles {
            popup.addItemWithTitle(&NSString::from_str(title));
        }
        popup.selectItemAtIndex(selected as isize);
        // Same width for every pop-up, whatever its longest title.
        popup
            .widthAnchor()
            .constraintEqualToConstant(width)
            .setActive(true);
        unsafe {
            popup.setTarget(Some(self));
            popup.setAction(Some(action));
        }
        popup
    }
}
