//! Exporting and importing shared setups (project decision 42; the file
//! format is `share_format`).
//!
//! Export: Window > Export Workspace…, a folder's Export Folder…, View >
//! Export Split View… and the Boost editor's Export… write a `.wong` file
//! the user names. Import: File > Import… reads one, says what it holds
//! and asks before anything opens:
//!
//! - a workspace becomes a new workspace with its tabs (and folders), shown
//!   at once;
//! - a folder opens its tabs in a new folder of the shown workspace;
//! - a split view opens its tabs side by side;
//! - a Boost applies to its site (replacing that site's Boost and Zaps).
//!
//! Private windows import nothing that would be stored (workspaces,
//! Boosts) and export nothing.

use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSModalResponseOK, NSOpenPanel, NSSavePanel};
use objc2_foundation::NSString;

use crate::ui::design::dialog_window::{Dialog, DialogIcon};
use objc2_web_kit::WKWebView;

use super::workspace_tabs::{WaitingTabs, WaitingWorkspace};
use super::{BrowserWindowController, BrowsingMode, page_key};
use crate::localization::{Text, text};
use crate::model::session::SavedTab;
use crate::model::share_format::{self, ImportError, Shared, SharedTab};
use crate::services::settings;

/// Largest file read on import (bytes).
const MAXIMUM_FILE_BYTES: u64 = 1024 * 1024;

impl BrowserWindowController {
    /// Window > Export Workspace…: the shown workspace and its own tabs
    /// (Essentials belong to every workspace and are left out).
    pub(super) fn export_workspace(&self) {
        let Some(workspace) = settings::workspaces().get(&self.workspace_id()).cloned() else {
            return;
        };
        let tabs: Vec<Retained<WKWebView>> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|tab| !self.is_essential(tab))
            .cloned()
            .collect();
        let shared = Shared::Workspace {
            name: workspace.name.clone(),
            symbol: workspace.symbol.clone(),
            color: workspace.color.clone(),
            theme: workspace.theme.clone(),
            tabs: self.shared_tabs(&tabs, true),
        };
        self.save_shared(&workspace.name, shared);
    }

    /// A folder's Export Folder….
    pub(super) fn export_folder(&self, id: &str) {
        let keys = self.folder_member_keys(id);
        let tabs: Vec<Retained<WKWebView>> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|tab| keys.contains(&page_key(tab)))
            .cloned()
            .collect();
        let name = tabs
            .first()
            .map(|tab| self.folder_name_of(tab))
            .unwrap_or_default();
        let shared = Shared::Folder {
            name: name.clone(),
            tabs: self.shared_tabs(&tabs, false),
        };
        self.save_shared(&name, shared);
    }

    /// View > Export Split View….
    pub(super) fn export_split_view(&self) {
        let tabs = self.ivars().split_group.borrow().clone();
        if tabs.len() < 2 {
            return;
        }
        let shared = Shared::SplitView {
            tabs: self.shared_tabs(&tabs, false),
        };
        self.save_shared(text(Text::ShareSplitViewName), shared);
    }

    /// The Boost editor's Export…: the edited site's Boost and Zaps.
    pub(super) fn export_boost(&self) {
        let Some(site) = self.ivars().boost_site.borrow().clone() else {
            return;
        };
        let style = settings::site_styles().get(&site);
        self.save_shared(
            &site,
            Shared::Boost {
                site: site.clone(),
                style: share_format::shareable_style(style),
            },
        );
    }

    /// `tabs` as a shared file lists them: web addresses only (an http or
    /// https scheme, in any letter case; wong's own pages and local files
    /// stay out), with their own titles, pinned state and, when
    /// `with_folders`, the folder each is in.
    fn shared_tabs(&self, tabs: &[Retained<WKWebView>], with_folders: bool) -> Vec<SharedTab> {
        let list = self.ivars().tabs.borrow();
        tabs.iter()
            .filter_map(|tab| {
                let index = list.position(|candidate| std::ptr::eq(&**candidate, &**tab));
                self.address_to_keep(tab).map(|address| SharedTab {
                    address,
                    title: self.custom_title(tab),
                    pinned: index.is_some_and(|index| list.is_pinned(index)),
                    folder: if with_folders {
                        self.folder_name_of(tab)
                    } else {
                        String::new()
                    },
                })
            })
            .filter(|tab| crate::model::page_menu::is_web_address(&tab.address))
            .collect()
    }

    /// Asks where to save and writes the file.
    fn save_shared(&self, name: &str, shared: Shared) {
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        let panel = NSSavePanel::savePanel(self.mtm());
        let file_name = format!("{}.{}", file_safe(name), share_format::EXTENSION);
        panel.setNameFieldStringValue(&NSString::from_str(&file_name));
        panel.setCanCreateDirectories(true);
        if panel.runModal() != NSModalResponseOK {
            return;
        }
        let Some(path) = panel.URL().and_then(|url| url.path()) else {
            return;
        };
        if let Err(error) = std::fs::write(path.to_string(), share_format::write(shared)) {
            self.tell(Text::ShareFailed, &error.to_string());
        }
    }

    /// File > Import…: reads a shared file, says what it holds and applies
    /// it after the user agrees.
    pub(super) fn import_shared(&self) {
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        if panel.runModal() != NSModalResponseOK {
            return;
        }
        let Some(path) = panel
            .URL()
            .and_then(|url| url.path())
            .map(|path| path.to_string())
        else {
            return;
        };
        let too_large =
            std::fs::metadata(&path).map_or(true, |meta| meta.len() > MAXIMUM_FILE_BYTES);
        let contents = if too_large {
            None
        } else {
            std::fs::read_to_string(&path).ok()
        };
        let shared = match contents.as_deref().map(share_format::read) {
            Some(Ok(shared)) => shared,
            Some(Err(ImportError::TooNew)) => {
                self.tell(Text::ShareTooNew, "");
                return;
            }
            _ => {
                self.tell(Text::ShareUnreadable, "");
                return;
            }
        };
        if self.ivars().mode == BrowsingMode::Private
            && matches!(shared, Shared::Workspace { .. } | Shared::Boost { .. })
        {
            self.tell(Text::ShareNotInPrivate, "");
            return;
        }
        if !self.confirm_import(&shared) {
            return;
        }
        match shared {
            Shared::Workspace {
                name,
                symbol,
                color,
                theme,
                tabs,
            } => self.import_workspace(&name, &symbol, &color, theme, &tabs),
            Shared::Folder { name, tabs } => {
                let keys = self.open_shared_tabs(&tabs);
                self.create_folder_with(&name, &keys);
            }
            Shared::SplitView { tabs } => {
                let keys = self.open_shared_tabs(&tabs);
                let opened: Vec<Retained<WKWebView>> = self
                    .ivars()
                    .tabs
                    .borrow()
                    .iter()
                    .filter(|tab| keys.contains(&page_key(tab)))
                    .cloned()
                    .collect();
                *self.ivars().split_group.borrow_mut() = opened;
                self.show_selected_tab();
                self.schedule_refresh();
            }
            Shared::Boost { site, style } => {
                let mut styles = settings::site_styles();
                styles.set(&site, style);
                settings::set_site_styles(&styles);
                super::site_style_views::styles_changed(self.mtm());
            }
        }
    }

    /// "Import the workspace “Work” with 12 tabs?"
    fn confirm_import(&self, shared: &Shared) -> bool {
        let (template, name, count) = match shared {
            Shared::Workspace { name, tabs, .. } => {
                (Text::ShareImportWorkspace, name.clone(), tabs.len())
            }
            Shared::Folder { name, tabs } => (Text::ShareImportFolder, name.clone(), tabs.len()),
            Shared::SplitView { tabs } => (Text::ShareImportSplit, String::new(), tabs.len()),
            Shared::Boost { site, style } => {
                (Text::ShareImportBoost, site.clone(), style.zaps.len())
            }
        };
        Dialog::new(
            &text(template)
                .replace("{name}", &name)
                .replace("{count}", &count.to_string()),
        )
        .icon(DialogIcon::Symbol("square.and.arrow.down"))
        .message(text(Text::ShareImportNote))
        .confirm(text(Text::ShareImport))
        .cancel()
        .run_modal(self.mtm())
        .is_confirmed()
    }

    /// Opens `tabs` as new tabs of the shown workspace; returns their page
    /// keys in order.
    fn open_shared_tabs(&self, tabs: &[SharedTab]) -> Vec<usize> {
        let mut keys = Vec::new();
        for tab in tabs {
            self.open_new_tab(Some(&tab.address));
            if let Some(web_view) = self.selected_web_view() {
                if !tab.title.is_empty() {
                    self.set_custom_title(&web_view, &tab.title);
                }
                keys.push(page_key(&web_view));
            }
        }
        keys
    }

    /// A new workspace with the shared look, its tabs waiting as saved
    /// tabs (with their folders), then shown.
    fn import_workspace(
        &self,
        name: &str,
        symbol: &str,
        color: &str,
        theme: Option<crate::model::workspace_themes::Theme>,
        tabs: &[SharedTab],
    ) {
        let mut workspaces = settings::workspaces();
        let id = workspaces.add(name, symbol);
        workspaces.set_color(&id, color);
        workspaces.set_theme(&id, theme);
        settings::set_workspaces(&workspaces);
        let mut folder_ids: HashMap<String, String> = HashMap::new();
        let mut saved: Vec<SavedTab> = tabs
            .iter()
            .map(|tab| SavedTab {
                address: tab.address.clone(),
                pinned: tab.pinned,
                title: tab.title.clone(),
                folder: if tab.folder.is_empty() {
                    String::new()
                } else {
                    folder_ids
                        .entry(tab.folder.clone())
                        .or_insert_with(|| self.register_folder(&tab.folder))
                        .clone()
                },
                ..SavedTab::default()
            })
            .collect();
        // Pinned tabs come first in a tab list.
        saved.sort_by_key(|tab| !tab.pinned);
        if !saved.is_empty() {
            self.ivars()
                .waiting_workspaces
                .borrow_mut()
                .push(WaitingWorkspace {
                    id: id.clone(),
                    tabs: WaitingTabs::Saved {
                        tabs: saved,
                        selected: 0,
                    },
                    split: Vec::new(),
                });
        }
        Self::workspaces_changed();
        self.switch_workspace(&id);
    }

    /// A short message with an OK button.
    fn tell(&self, message: Text, detail: &str) {
        Dialog::titled(message)
            .icon(DialogIcon::Warning("exclamationmark.triangle"))
            .message(detail)
            .run_modal(self.mtm());
    }
}

/// `name` made usable as a file name: `/`, `:` and `\` become `-`, the
/// ends are trimmed, and an empty name becomes "wong".
fn file_safe(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| {
            if "/:\\".contains(character) {
                '-'
            } else {
                character
            }
        })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "wong".to_string()
    } else {
        cleaned.to_string()
    }
}
