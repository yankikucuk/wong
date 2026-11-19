//! The Settings window (wong > Settings…, ⌘,), project decisions 23, 40
//! and 65/1A.
//!
//! Look (ADR 0040, after LookAway): a window 860 points wide whose height
//! follows the pane; a floating, inset, translucent sidebar lists the
//! panes in groups (`panes::SIDEBAR`), each on a ramp-coloured tile; a
//! back and forward capsule and the pane's title sit at the top; the pane
//! is a column of section headers and grouped cards of rows
//! (`design::grouped`), scrolling when it is taller than the window.
//! Choices are borderless pop-ups with a chevron disc, on/off settings
//! the redesign's switch, actions filled buttons, and the tab layout and
//! density thumbnail tiles. `layout` builds the frame.
//!
//! Every change is saved immediately and applied to open windows; there is
//! no Apply button, as in macOS's own settings windows. The contents are
//! rebuilt each time the window is shown or a setting changes, so labels
//! follow the current language and the lists are always current; the
//! pane keeps how far it was scrolled.
//!
//! Each pane's sections are built in its own file (`general_pane`,
//! `search_pane`, `tabs_pane`, `new_tab_pane`, `websites_pane`,
//! `privacy_pane` with `blocking_rows`, `passwords_pane`, `containers_pane`, `extensions_pane`,
//! `shortcuts_pane`); `form` holds the row helpers they share. This file
//! keeps the window, its navigation and the Objective-C action methods.

mod blocking_rows;
mod containers_pane;
mod extensions_pane;
mod form;
mod general_pane;
mod layout;
mod new_tab_pane;
pub mod panes;
mod passwords_pane;
#[cfg(debug_assertions)]
pub(crate) use passwords_pane::test_panel_answer;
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
    NSAccessibility, NSBackingStoreType, NSButton, NSColor, NSPopUpButton, NSStackView,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSDate, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebsiteDataStore;

use self::form::{into_view, name_row_button};
use self::layout::{CONTENT_WIDTH, PaneContent};
use self::panes::PaneHistory;
use self::shortcuts_pane::install_shortcut_recorder;
use crate::localization::{Language, Text, text};
use crate::model::site_permissions::{Capability, Decision};
use crate::services::default_browser::DefaultBrowserState;
use crate::services::settings::{self, HistoryRetention, LanguagePreference, TabLayout};
use crate::ui::browser_window::BrowserWindowController;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::grouped::{self, Row};
use crate::ui::design::{palette, space, type_size};
use crate::ui::settings_window::panes::Pane;
use objc2_app_kit::NSUserInterfaceItemIdentification;
use objc2_app_kit::{
    NSControlTextEditingDelegate, NSTableViewDataSource, NSTableViewDelegate, NSWindowDelegate,
};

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

    unsafe impl NSWindowDelegate for SettingsWindowController {
        /// A password shown in Settings > Passwords does not outlive the
        /// window being closed (security review L9), and neither does a
        /// shortcut being recorded; the window itself is kept for the
        /// next time.
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &objc2_foundation::NSNotification) {
            self.hide_revealed_password();
            self.ivars().recording.borrow_mut().take();
            self.ivars().shortcut_conflict.borrow_mut().take();
        }
    }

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
        /// A sidebar row; its tag is the pane's place in the sidebar
        /// (`Pane::in_sidebar`).
        #[unsafe(method(selectSettingsPane:))]
        fn select_settings_pane(&self, sender: &NSButton) {
            let pane = usize::try_from(sender.tag())
                .ok()
                .and_then(|position| Pane::in_sidebar().get(position).copied());
            if let Some(pane) = pane {
                self.visit(pane);
            }
        }

        /// The capsule's back chevron: the pane shown before.
        #[unsafe(method(settingsBack:))]
        fn settings_back(&self, _sender: Option<&AnyObject>) {
            let pane = self.ivars().history.borrow_mut().back();
            self.show_pane(pane);
        }

        /// The capsule's forward chevron.
        #[unsafe(method(settingsForward:))]
        fn settings_forward(&self, _sender: Option<&AnyObject>) {
            let pane = self.ivars().history.borrow_mut().forward();
            self.show_pane(pane);
        }

        /// Settings > Passwords: the search field (decision 80).
        #[unsafe(method(passwordSearchChanged:))]
        fn password_search_changed(&self, sender: &objc2_app_kit::NSSearchField) {
            self.search_passwords(sender.stringValue().to_string());
        }

        /// Show or Hide beside a saved login; its tag is the row.
        #[unsafe(method(revealSavedPassword:))]
        fn reveal_saved_password(&self, sender: &NSButton) {
            self.toggle_reveal(sender.tag());
        }

        /// Copy beside a saved login.
        #[unsafe(method(copySavedPassword:))]
        fn copy_saved_password_action(&self, sender: &NSButton) {
            self.copy_saved_password(sender.tag());
        }

        /// Edit… beside a saved login.
        #[unsafe(method(editSavedPassword:))]
        fn edit_saved_password_action(&self, sender: &NSButton) {
            self.edit_saved_password(sender.tag());
        }

        /// Delete… beside a saved login.
        #[unsafe(method(deleteSavedPassword:))]
        fn delete_saved_password_action(&self, sender: &NSButton) {
            self.delete_saved_password(sender.tag());
        }

        /// Add Code… (or Replace…) beside a saved login (ADR 0049).
        #[unsafe(method(addVerificationCode:))]
        fn add_verification_code_action(&self, sender: &NSButton) {
            self.add_code_for_row(sender.tag());
        }

        /// Copy Code beside a login's code.
        #[unsafe(method(copyVerificationCode:))]
        fn copy_verification_code_action(&self, sender: &NSButton) {
            self.copy_code_for_row(sender.tag());
        }

        /// Delete Code… beside a login's code.
        #[unsafe(method(deleteVerificationCode:))]
        fn delete_verification_code_action(&self, sender: &NSButton) {
            self.delete_code_for_row(sender.tag());
        }

        /// The verification code lock pop-up.
        #[unsafe(method(codeLockChanged:))]
        fn code_lock_changed(&self, sender: &NSPopUpButton) {
            self.change_code_lock(sender.indexOfSelectedItem());
        }

        /// "Copy the code after filling a password".
        #[unsafe(method(codeCopyAfterFillToggled:))]
        fn code_copy_after_fill_toggled(&self, sender: &NSButton) {
            self.change_code_copy_after_fill(
                sender.state() == objc2_app_kit::NSControlStateValueOn,
            );
        }

        /// Remove beside the codes whose login is gone.
        #[unsafe(method(removeOrphanCodes:))]
        fn remove_orphan_codes_action(&self, _sender: Option<&AnyObject>) {
            self.remove_orphan_codes();
        }

        /// Import Codes… (Google Authenticator).
        #[unsafe(method(importCodes:))]
        fn import_codes_action(&self, _sender: Option<&AnyObject>) {
            self.import_codes();
        }

        /// The lock timeout pop-up.
        #[unsafe(method(passwordLockTimeoutChanged:))]
        fn password_lock_timeout_changed(&self, sender: &NSPopUpButton) {
            self.change_lock_timeout(sender.indexOfSelectedItem());
        }

        /// Remove beside a "Never" site.
        #[unsafe(method(removeNeverSite:))]
        fn remove_never_site_action(&self, sender: &NSButton) {
            self.remove_never_site(sender.tag());
        }

        /// Lock Now: locks the password manager at once.
        #[unsafe(method(lockPasswordsNow:))]
        fn lock_passwords_now(&self, _sender: Option<&AnyObject>) {
            crate::services::passwords::lock_now();
            self.rebuild();
        }

        /// Export Passwords… (decision 80, 8A).
        #[unsafe(method(exportPasswords:))]
        fn export_passwords_action(&self, _sender: Option<&AnyObject>) {
            self.export_passwords();
        }

        /// Check Passwords: the weak and reused check.
        #[unsafe(method(checkPasswordSecurity:))]
        fn check_password_security_action(&self, _sender: Option<&AnyObject>) {
            self.check_password_security();
        }

        /// "Show only weak and reused".
        #[unsafe(method(passwordSecurityFilterToggled:))]
        fn password_security_filter_toggled(&self, sender: &NSButton) {
            self.filter_flagged_passwords(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// The generator's length pop-up.
        #[unsafe(method(generatorLengthChanged:))]
        fn generator_length_changed(&self, sender: &NSPopUpButton) {
            self.change_generator_length(sender.indexOfSelectedItem());
        }

        /// The generator's readable-groups switch.
        #[unsafe(method(generatorGroupsToggled:))]
        fn generator_groups_toggled(&self, sender: &NSButton) {
            self.change_generator_groups(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// The generator's symbols switch.
        #[unsafe(method(generatorSymbolsToggled:))]
        fn generator_symbols_toggled(&self, sender: &NSButton) {
            self.change_generator_symbols(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// Import Passwords… (Bitwarden, Chrome, Firefox, Safari).
        #[unsafe(method(importPasswords:))]
        fn import_passwords_action(&self, _sender: Option<&AnyObject>) {
            self.import_passwords();
        }

        /// The timer of a shown password; its object is the reveal's
        /// generation.
        #[unsafe(method(hideRevealedPasswordLater:))]
        fn hide_revealed_password_later(&self, generation: &objc2_foundation::NSNumber) {
            self.reveal_timed_out(generation.as_u64());
        }

        /// Settings > Tabs > New Tab Page: the sub-page of its options.
        #[unsafe(method(openNewTabPageOptions:))]
        fn open_new_tab_page_options(&self, _sender: Option<&AnyObject>) {
            self.visit(Pane::NewTabPage);
        }

        /// A switch of the New Tab Page sub-page; its identifier names
        /// the part (`new_tab_pane`).
        #[unsafe(method(newTabSectionToggled:))]
        fn new_tab_section_toggled(&self, sender: &NSButton) {
            let part = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            self.toggle_new_tab_section(&part, sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// Settings > Tabs > Density (decision 50). Tab rows follow at
        /// once; controls built with the window follow in new windows.
        #[unsafe(method(densityChanged:))]
        fn density_changed(&self, sender: &NSButton) {
            // The sender is a choice tile; the second one is Compact.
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

        /// A tab layout tile; its tag is its position among the tiles.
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

        /// Settings > General > Developer (decision 57): open tabs and
        /// the loaded extensions' pages become inspectable, or stop
        /// being so, at once.
        #[unsafe(method(developerToolsToggled:))]
        fn developer_tools_toggled(&self, sender: &NSButton) {
            settings::set_developer_tools(sender.state() == objc2_app_kit::NSControlStateValueOn);
            BrowserWindowController::developer_tools_changed();
            crate::ui::extensions::developer_tools_changed();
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

        /// Settings > Search > Export….
        #[unsafe(method(exportSearchShortcuts:))]
        fn export_search_shortcuts_action(&self, _sender: Option<&AnyObject>) {
            self.export_search_shortcuts();
        }

        /// Settings > Search > Import….
        #[unsafe(method(importSearchShortcuts:))]
        fn import_search_shortcuts_action(&self, _sender: Option<&AnyObject>) {
            self.import_search_shortcuts();
        }

        /// Settings > Search > Restore Defaults….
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

        /// Settings > Privacy > GitHub > Sign In (decision 42).
        #[unsafe(method(signInToGitHub:))]
        fn sign_in_to_github(&self, _sender: Option<&AnyObject>) {
            crate::services::github_auth::start_sign_in();
        }

        /// Cancel while GitHub's code is shown.
        #[unsafe(method(cancelGitHubSignIn:))]
        fn cancel_github_sign_in(&self, _sender: Option<&AnyObject>) {
            crate::services::github_auth::cancel_sign_in();
        }

        /// Sign Out: deletes wong's GitHub token from the Keychain.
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

        /// The ⓧ in a command's recorder: removes its main shortcut, as
        /// Delete does while recording.
        #[unsafe(method(clearShortcut:))]
        fn clear_shortcut(&self, sender: &NSButton) {
            let command = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            crate::app::menu_shortcuts::set(&command, None, self.mtm());
            self.rebuild();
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

        /// Settings > Shortcuts' search field: the list is rebuilt for
        /// each change, and typing goes on in the new field.
        #[unsafe(method(shortcutSearchChanged:))]
        fn shortcut_search_changed(&self, sender: &objc2_app_kit::NSSearchField) {
            *self.ivars().shortcut_query.borrow_mut() = sender.stringValue().to_string();
            self.rebuild();
            self.keep_typing_in_shortcut_search();
        }

        /// The filter pop-up (`shortcuts_pane::ShortcutFilter`).
        #[unsafe(method(shortcutFilterChanged:))]
        fn shortcut_filter_changed(&self, sender: &NSPopUpButton) {
            self.ivars().shortcut_filter.set(usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0));
            self.rebuild();
        }

        /// The preset pop-up: only remembered; Apply uses it.
        #[unsafe(method(shortcutPresetChosen:))]
        fn shortcut_preset_chosen(&self, sender: &NSPopUpButton) {
            self.ivars().shortcut_preset.set(usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0));
        }

        /// Apply beside the preset pop-up.
        #[unsafe(method(applyShortcutPreset:))]
        fn apply_shortcut_preset_action(&self, _sender: Option<&AnyObject>) {
            self.apply_shortcut_preset();
        }

        /// Settings > Shortcuts > Export….
        #[unsafe(method(exportShortcuts:))]
        fn export_shortcuts_action(&self, _sender: Option<&AnyObject>) {
            self.export_shortcuts();
        }

        /// Settings > Shortcuts > Import….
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

        /// Settings > Shortcuts > Reset All.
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

        /// "Remove" next to a site route; its identifier is the domain.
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

        /// The switch for all content blocking (decision 28).
        #[unsafe(method(protectionToggled:))]
        fn protection_toggled(&self, sender: &NSButton) {
            let enabled = sender.state() == objc2_app_kit::NSControlStateValueOn;
            BrowserWindowController::set_protection_enabled(enabled);
            self.rebuild();
        }

        /// A category's switch; its identifier is the category's code
        /// (decision 87).
        #[unsafe(method(blockingCategoryToggled:))]
        fn blocking_category_toggled(&self, sender: &NSButton) {
            let code = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            if let Some(category) = crate::services::content_blocking::Category::from_code(&code) {
                let enabled = sender.state() == objc2_app_kit::NSControlStateValueOn;
                BrowserWindowController::set_blocking_category_enabled(category, enabled);
            }
            self.rebuild();
        }

        /// "Update Lists": the lists of the categories in use (decision
        /// 87/7B). Nothing is ever fetched without this button.
        #[unsafe(method(updateFilterLists:))]
        fn update_filter_lists(&self, _sender: Option<&AnyObject>) {
            use crate::services::content_blocking::updater;
            updater::start(updater::Scope::CategoriesInUse, refresh_if_created);
        }

        /// "Update All Lists": every bundled list.
        #[unsafe(method(updateAllFilterLists:))]
        fn update_all_filter_lists(&self, _sender: Option<&AnyObject>) {
            use crate::services::content_blocking::updater;
            updater::start(updater::Scope::AllLists, refresh_if_created);
        }

        /// "Cancel" while lists download: stops the update; every list
        /// keeps its copy.
        #[unsafe(method(cancelFilterListUpdate:))]
        fn cancel_filter_list_update(&self, _sender: Option<&AnyObject>) {
            crate::services::content_blocking::updater::cancel();
            self.rebuild();
        }

        /// "Use Bundled Lists": forgets every updated copy.
        #[unsafe(method(useBundledFilterLists:))]
        fn use_bundled_filter_lists(&self, _sender: Option<&AnyObject>) {
            crate::services::content_blocking::updater::use_bundled_lists(refresh_if_created);
        }

        /// "Homepage" beside a filter list; its identifier is the list's id.
        #[unsafe(method(openFilterListHomepage:))]
        fn open_filter_list_homepage(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            if let Some(list) = crate::services::content_blocking::catalog::list(&id) {
                BrowserWindowController::open_in_front_window(
                    &[list.homepage.to_string()],
                    self.mtm(),
                );
            }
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

        /// "Background as a page" under an extension; its identifier is
        /// the extension id. Reloads that extension (ADR 0047).
        #[unsafe(method(extensionBackgroundToggled:))]
        fn extension_background_toggled(&self, sender: &NSButton) {
            let id = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            let on = sender.state() == objc2_app_kit::NSControlStateValueOn;
            crate::ui::extensions::set_background_as_page(&id, on, self.mtm());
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

        /// "Forget" next to a remembered permission; its identifier names
        /// the permission (`websites_pane`).
        #[unsafe(method(forgetSitePermission:))]
        fn forget_site_permission_action(&self, sender: &NSButton) {
            if let Some(identifier) = sender.identifier() {
                self.forget_site_permission(&identifier.to_string());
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

        /// "Turn On" next to a site; its identifier is the site. (Not its
        /// place in the list: a browser window can change the list while
        /// Settings is open.)
        #[unsafe(method(enableProtectionForSite:))]
        fn enable_protection_for_site(&self, sender: &NSButton) {
            let site = sender.identifier().map(|id| id.to_string()).unwrap_or_default();
            if settings::protection_disabled_sites().contains(&site) {
                settings::set_protection_disabled_for(&site, false);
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
    /// The panes visited, the shown one among them; kept while wong
    /// runs, for the back and forward capsule.
    history: RefCell<PaneHistory>,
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
    /// The Shortcuts list's rows, read by the table as it scrolls
    /// (`shortcuts_pane`).
    shortcut_list: RefCell<Vec<shortcuts_pane::ShortcutListItem>>,
    /// The pane's scroll view and the pane it shows, so a rebuild of the
    /// same pane keeps how far it was scrolled.
    content_scroll: RefCell<Option<(Pane, Retained<objc2_app_kit::NSScrollView>)>>,
    /// Passwords pane (decision 80): the search text and field, the
    /// logins and "Never" sites its rows' tags point at, and the password
    /// shown in its row, if one is.
    password_query: RefCell<String>,
    password_search: RefCell<Option<Retained<objc2_app_kit::NSSearchField>>>,
    password_rows: RefCell<Vec<crate::model::passwords::login::LoginId>>,
    never_rows: RefCell<Vec<crate::model::passwords::never_list::NeverEntry>>,
    revealed: RefCell<Option<passwords_pane::Revealed>>,
    reveal_generation: Cell<u64>,
    /// Settings > Passwords > Security: show only weak and reused logins.
    password_flagged_only: Cell<bool>,
}

thread_local! {
    static CONTROLLER: OnceCell<Retained<SettingsWindowController>> = const { OnceCell::new() };
}

/// The one Settings controller, created (with its window) on first use.
fn controller(mtm: MainThreadMarker) -> Retained<SettingsWindowController> {
    CONTROLLER.with(|cell| {
        cell.get_or_init(|| SettingsWindowController::new(mtm))
            .clone()
    })
}

/// Shows the settings window on the Shortcuts pane (Help > Keyboard
/// Shortcuts; decision 50): the searchable list of every shortcut.
pub fn show_shortcuts(mtm: MainThreadMarker) {
    show_on(Pane::Shortcuts, mtm);
}

/// Shows the settings window on the Passwords pane (the field menu's
/// Manage Passwords…; decision 80).
pub fn show_passwords(mtm: MainThreadMarker) {
    show_on(Pane::Passwords, mtm);
}

/// Shows the settings window on `pane`. Visiting the pane builds the
/// contents already, so the window is only brought forward.
fn show_on(pane: Pane, mtm: MainThreadMarker) {
    let controller = controller(mtm);
    controller.visit(pane);
    controller.bring_forward();
}

/// Shows the settings window, creating it on first use.
pub fn show(mtm: MainThreadMarker) {
    let controller = controller(mtm);
    controller.rebuild();
    controller.bring_forward();
}

/// Rebuilds the window if it exists, so it shows a change made elsewhere
/// (the language, an extension loaded, the passwords or account).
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
        // The recorder listening is outlined in the accent. Drawn on the
        // capsule in place: rebuilding the list would scroll it back to
        // its top.
        // SAFETY: a plain view hierarchy read on the main thread.
        let capsule = unsafe { sender.superview() };
        if let Some(capsule) = capsule
            .as_ref()
            .and_then(|view| view.downcast_ref::<crate::ui::design::shape::ShapeView>())
        {
            capsule.set_rim(Some((
                palette::ACCENT,
                crate::ui::design::colors::FOCUS_OUTLINE_WIDTH,
            )));
        }
    }
}

impl SettingsWindowController {
    /// The controller and its window, not yet shown; it opens on the pane
    /// shown last time.
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SettingsWindowState {
            window: OnceCell::new(),
            // Reopens on the pane last shown (decision 50).
            history: RefCell::new(PaneHistory::new(
                settings::last_settings_pane()
                    .and_then(|identifier| Pane::from_identifier(&identifier))
                    .unwrap_or_default(),
            )),
            recording: RefCell::new(None),
            shortcut_query: RefCell::new(String::new()),
            shortcut_filter: Cell::new(0),
            shortcut_preset: Cell::new(0),
            shortcut_conflict: RefCell::new(None),
            shortcut_search: RefCell::new(None),
            shortcut_list: RefCell::new(Vec::new()),
            content_scroll: RefCell::new(None),
            password_query: RefCell::new(String::new()),
            password_search: RefCell::new(None),
            password_rows: RefCell::new(Vec::new()),
            never_rows: RefCell::new(Vec::new()),
            revealed: RefCell::new(None),
            reveal_generation: Cell::new(0),
            password_flagged_only: Cell::new(false),
        });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(layout::WINDOW_WIDTH, layout::MINIMUM_HEIGHT),
                ),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Miniaturizable
                    | NSWindowStyleMask::FullSizeContentView,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        // The content reaches the window's top edge: the floating sidebar
        // holds the traffic lights, and the header draws the title. An
        // empty unified toolbar gives the title bar LookAway's height, so
        // the traffic lights sit level with the back and forward capsule.
        window.setTitlebarAppearsTransparent(true);
        window.setTitleVisibility(objc2_app_kit::NSWindowTitleVisibility::Hidden);
        window.setTitlebarSeparatorStyle(objc2_app_kit::NSTitlebarSeparatorStyle::None);
        let toolbar = objc2_app_kit::NSToolbar::initWithIdentifier(
            objc2_app_kit::NSToolbar::alloc(mtm),
            &NSString::from_str("WongSettingsToolbar"),
        );
        window.setToolbar(Some(&toolbar));
        window.setToolbarStyle(objc2_app_kit::NSWindowToolbarStyle::Unified);
        window.setBackgroundColor(Some(&palette::WINDOW.color()));
        window.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&*this)));
        let _ = this.ivars().window.set(window);
        this
    }

    /// Centres the window and makes it the key window.
    fn bring_forward(&self) {
        if let Some(window) = self.ivars().window.get() {
            window.center();
            window.makeKeyAndOrderFront(None);
        }
    }

    /// Goes to `pane`, remembering it for the back and forward capsule
    /// and for the next time Settings opens.
    fn visit(&self, pane: Pane) {
        self.ivars().history.borrow_mut().visit(pane);
        self.show_pane(pane);
    }

    /// Shows `pane`, the history's current one, and remembers it.
    fn show_pane(&self, pane: Pane) {
        crate::services::crash_journal::note(format!("settings pane: {}", pane.identifier()));
        settings::set_last_settings_pane(pane.identifier());
        // A shortcut being recorded belongs to the pane left behind, and
        // so does a password shown in Settings > Passwords.
        self.ivars().recording.borrow_mut().take();
        self.ivars().revealed.borrow_mut().take();
        self.rebuild();
    }

    /// Recreates all controls from the current settings.
    fn rebuild(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let mtm = self.mtm();
        let (pane, can_go_back, can_go_forward) = {
            let history = self.ivars().history.borrow();
            (
                history.current(),
                history.can_go_back(),
                history.can_go_forward(),
            )
        };
        // Kept only while the same pane is rebuilt in place.
        let scroll_offset = self
            .ivars()
            .content_scroll
            .borrow_mut()
            .take()
            .filter(|(shown, _)| *shown == pane)
            .map(|(_, scroll)| scroll.contentView().bounds().origin.y);
        // Like macOS's settings windows, the title names the pane (the
        // Window menu and Mission Control show it).
        window.setTitle(&NSString::from_str(text(pane.title())));

        let mut content = PaneContent::new(mtm);
        self.fill_pane(pane, &mut content, mtm);
        let column = content.into_view();
        let (root, scroll) =
            layout::window_content(pane, (can_go_back, can_go_forward), &column, self, mtm);
        let column_height = column.fittingSize().height;
        window.setContentView(Some(&root));
        let screen_limit = window.screen().map_or(layout::MAXIMUM_HEIGHT, |screen| {
            screen.visibleFrame().size.height
        });
        let height = layout::window_height(column_height, screen_limit);
        self.resize_keeping_top(window, NSSize::new(layout::WINDOW_WIDTH, height));
        if let Some(offset) = scroll_offset {
            root.layoutSubtreeIfNeeded();
            let clip = scroll.contentView();
            clip.scrollToPoint(NSPoint::new(0.0, offset));
            scroll.reflectScrolledClipView(&clip);
        }
        *self.ivars().content_scroll.borrow_mut() = Some((pane, scroll));
    }

    /// Fills `content` with the sections of `pane`.
    fn fill_pane(&self, pane: Pane, content: &mut PaneContent, mtm: MainThreadMarker) {
        match pane {
            Pane::General => self.general_pane(content, mtm),
            Pane::Search => self.search_shortcuts_pane(content, mtm),
            Pane::Tabs => self.tabs_pane(content, mtm),
            Pane::NewTabPage => self.new_tab_pane(content, mtm),
            Pane::Websites => self.websites_pane(content, mtm),
            Pane::Privacy => self.privacy_pane(content, mtm),
            Pane::Passwords => self.passwords_pane(content, mtm),
            Pane::Containers => self.containers_pane(content, mtm),
            Pane::Extensions => self.extensions_pane(content, mtm),
            Pane::Shortcuts => self.shortcuts_pane(content, mtm),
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
        let left = frame.origin.x + (frame.size.width - new_frame.size.width) / 2.0;
        let resized = NSRect::new(
            NSPoint::new(left, top - new_frame.size.height),
            new_frame.size,
        );
        window.setFrame_display_animate(resized, true, window.isVisible());
    }
}

/// The password manager locked: a password shown in Settings > Passwords
/// is hidden at once (decision 80, 2A), and so is the weak and reused
/// check, which the manager has dropped.
pub fn passwords_locked() {
    CONTROLLER.with(|cell| {
        if let Some(controller) = cell.get() {
            controller.hide_revealed_password();
            controller.rebuild();
        }
    });
}
