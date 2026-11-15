//! What the window does with tab folders (project decision 39); the model
//! is `crate::model::tab_folders`, the sidebar views `folder_views`.
//!
//! Folders belong to the window and its workspaces: a tab moved to another
//! workspace leaves its folder, and a folder goes away with its last tab.
//! Putting tabs in a folder moves them next to each other in the tab list,
//! because the sidebar draws a folder as one block.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use objc2::{DefinedClass, MainThreadOnly};
use objc2_web_kit::WKWebView;

use super::folder_views::FolderSummary;
use super::workspace_tabs::WaitingTabs;
use super::{BrowserWindowController, page_key};
use crate::localization::{Text, text};
use crate::model::session::SavedFolder;
use crate::model::tab_folders::Folder;

impl BrowserWindowController {
    /// Brings the folders in line with the tab list (see
    /// `Folders::tidy`) and drops folders whose tabs are all gone. Runs
    /// before every tab list refresh.
    pub(super) fn tidy_folders(&self) {
        let ivars = self.ivars();
        let (order, pinned) = {
            let tabs = ivars.tabs.borrow();
            let order: Vec<usize> = tabs.iter().map(|tab| page_key(tab)).collect();
            (order, tabs.pinned_count())
        };
        let mut alive: HashSet<usize> = order.iter().copied().collect();
        let mut referenced: HashSet<String> = HashSet::new();
        for workspace in ivars.waiting_workspaces.borrow().iter() {
            match &workspace.tabs {
                WaitingTabs::Open(tabs) => alive.extend(tabs.iter().map(|tab| page_key(tab))),
                WaitingTabs::Saved { tabs, .. } => referenced.extend(
                    tabs.iter()
                        .filter(|tab| !tab.folder.is_empty())
                        .map(|tab| tab.folder.clone()),
                ),
            }
        }
        let mut folders = ivars.folders.borrow_mut();
        folders.tidy(&order, pinned);
        folders.retain_alive(&alive, &referenced);
    }

    /// The folder of each folder in use, once, for the tab list's summaries.
    pub(super) fn folder_summaries(&self) -> HashMap<String, Rc<FolderSummary>> {
        self.ivars()
            .folders
            .borrow()
            .all()
            .iter()
            .map(|folder| {
                (
                    folder.id.clone(),
                    Rc::new(FolderSummary {
                        id: folder.id.clone(),
                        name: folder.name.clone(),
                        collapsed: folder.collapsed,
                    }),
                )
            })
            .collect()
    }

    /// The id of `web_view`'s folder, empty when it has none.
    pub(super) fn folder_id_of(&self, web_view: &WKWebView) -> String {
        self.ivars()
            .folders
            .borrow()
            .folder_of(page_key(web_view))
            .map(|folder| folder.id.clone())
            .unwrap_or_default()
    }

    /// Folders of the shown workspace (id, name), in tab order, for the
    /// tab menu's Add to Folder.
    pub(super) fn shown_folder_choices(&self) -> Vec<(String, String)> {
        let folders = self.ivars().folders.borrow();
        let mut choices: Vec<(String, String)> = Vec::new();
        for tab in self.ivars().tabs.borrow().iter() {
            if let Some(folder) = folders.folder_of(page_key(tab))
                && !choices.iter().any(|(id, _)| *id == folder.id)
            {
                choices.push((folder.id.clone(), folder.name.clone()));
            }
        }
        choices
    }

    /// The window's folders as the session stores them.
    pub(super) fn saved_folders(&self) -> Vec<SavedFolder> {
        self.ivars()
            .folders
            .borrow()
            .all()
            .iter()
            .map(|folder| SavedFolder {
                id: folder.id.clone(),
                name: folder.name.clone(),
                collapsed: folder.collapsed,
            })
            .collect()
    }

    /// Restores the folders of a saved window (their tabs follow with
    /// `restore_tab_states`).
    pub(super) fn restore_folders(&self, saved: &[SavedFolder]) {
        let mut folders = self.ivars().folders.borrow_mut();
        for folder in saved {
            folders.insert(Folder {
                id: folder.id.clone(),
                name: folder.name.clone(),
                collapsed: folder.collapsed,
            });
        }
    }

    /// Puts a restored tab back in its folder.
    pub(super) fn restore_folder_membership(&self, web_view: &WKWebView, id: &str) {
        if !id.is_empty() {
            self.ivars()
                .folders
                .borrow_mut()
                .add(page_key(web_view), id);
        }
    }

    /// The tab left the window's tab list for another workspace, or closed.
    pub(super) fn forget_folder_membership(&self, web_view: &WKWebView) {
        self.ivars().folders.borrow_mut().remove(page_key(web_view));
    }

    /// A sleeping tab got a new web view.
    pub(super) fn move_folder_membership(&self, old: &WKWebView, new: &WKWebView) {
        self.ivars()
            .folders
            .borrow_mut()
            .rekey(page_key(old), page_key(new));
    }

    /// Tab menu > Add to Folder > New Folder…, or New Folder with N Tabs:
    /// asks for a name and gathers the tab (or the selected tabs) in a new
    /// folder where the first of them is.
    pub(super) fn new_folder_from_tab(&self, index: usize) {
        let selected = self.multi_selected_indices();
        let indices = if selected.contains(&index) {
            selected
        } else {
            vec![index]
        };
        let keys = self.unpinned_keys(&indices);
        if keys.is_empty() {
            return;
        }
        let Some(name) = crate::ui::dialogs::folder_dialogs::ask_folder_name(
            text(Text::FolderDefaultName),
            self.mtm(),
        ) else {
            return;
        };
        self.clear_multi_selection();
        self.create_folder_with(&name, &keys);
    }

    /// Makes a folder named `name` holding the tabs `keys` (page keys, in
    /// order), gathered where the first of them is. Returns its id.
    pub(super) fn create_folder_with(&self, name: &str, keys: &[usize]) -> String {
        let id = crate::ui::dialogs::container_ui::new_container_id();
        self.ivars().folders.borrow_mut().insert(Folder {
            id: id.clone(),
            name: name.to_string(),
            collapsed: false,
        });
        if let Some((first, rest)) = keys.split_first() {
            self.gather_after(rest, *first);
        }
        let mut folders = self.ivars().folders.borrow_mut();
        for key in keys {
            folders.add(*key, &id);
        }
        drop(folders);
        self.schedule_refresh();
        id
    }

    /// The name of `web_view`'s folder, empty when it has none.
    pub(super) fn folder_name_of(&self, web_view: &WKWebView) -> String {
        self.ivars()
            .folders
            .borrow()
            .folder_of(page_key(web_view))
            .map(|folder| folder.name.clone())
            .unwrap_or_default()
    }

    /// Page keys of folder `id`'s tabs in the shown tab list.
    pub(super) fn folder_member_keys(&self, id: &str) -> Vec<usize> {
        let order = self.tab_keys();
        self.ivars().folders.borrow().members_in(id, &order)
    }

    /// Adds a folder for saved tabs of a workspace not opened yet; their
    /// `folder` field names its id. Returns the id.
    pub(super) fn register_folder(&self, name: &str) -> String {
        let id = crate::ui::dialogs::container_ui::new_container_id();
        self.ivars().folders.borrow_mut().insert(Folder {
            id: id.clone(),
            name: name.to_string(),
            collapsed: false,
        });
        id
    }

    /// Tab menu > Add to Folder > (a folder): the tab moves after the
    /// folder's last tab and joins it.
    pub(super) fn add_tab_to_folder(&self, index: usize, id: &str) {
        let keys = self.unpinned_keys(&[index]);
        let Some(key) = keys.first().copied() else {
            return;
        };
        let order = self.tab_keys();
        let Some(last) = self
            .ivars()
            .folders
            .borrow()
            .members_in(id, &order)
            .last()
            .copied()
        else {
            return;
        };
        self.gather_after(&[key], last);
        self.ivars().folders.borrow_mut().add(key, id);
        self.schedule_refresh();
    }

    /// Tab menu > Remove from Folder: the tab moves just below the folder,
    /// so the folder's tabs stay together.
    pub(super) fn remove_tab_from_folder(&self, index: usize) {
        let Some(key) = self.tab_keys().get(index).copied() else {
            return;
        };
        let id = self
            .ivars()
            .folders
            .borrow()
            .folder_of(key)
            .map(|folder| folder.id.clone());
        let Some(id) = id else { return };
        let order = self.tab_keys();
        let last = self
            .ivars()
            .folders
            .borrow()
            .members_in(&id, &order)
            .last()
            .copied();
        if let Some(last) = last.filter(|last| *last != key) {
            self.gather_after(&[key], last);
        }
        self.ivars().folders.borrow_mut().remove(key);
        self.schedule_refresh();
    }

    /// Clicking a folder's header opens or closes it.
    pub(super) fn toggle_folder(&self, id: &str) {
        self.ivars().folders.borrow_mut().toggle_collapsed(id);
        self.schedule_refresh();
    }

    /// Folder menu > Rename Folder….
    pub(super) fn rename_folder(&self, id: &str) {
        let current = self
            .ivars()
            .folders
            .borrow()
            .get(id)
            .map(|folder| folder.name.clone());
        let Some(current) = current else { return };
        if let Some(name) =
            crate::ui::dialogs::folder_dialogs::ask_folder_name(&current, self.mtm())
        {
            self.ivars().folders.borrow_mut().rename(id, &name);
            self.schedule_refresh();
        }
    }

    /// Folder menu > Remove Folder: the tabs stay where they are.
    pub(super) fn remove_folder(&self, id: &str) {
        self.ivars().folders.borrow_mut().delete(id);
        self.schedule_refresh();
    }

    /// Folder menu > Close Tabs in Folder.
    pub(super) fn close_folder_tabs(&self, id: &str) {
        let order = self.tab_keys();
        let members: HashSet<usize> = self
            .ivars()
            .folders
            .borrow()
            .members_in(id, &order)
            .into_iter()
            .collect();
        let tabs_in_folder: Vec<objc2::rc::Retained<WKWebView>> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|tab| members.contains(&page_key(tab)))
            .cloned()
            .collect();
        self.close_tabs_together(&tabs_in_folder);
    }

    fn tab_keys(&self) -> Vec<usize> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .map(|tab| page_key(tab))
            .collect()
    }

    /// Page keys of the tabs at `indices` that are not pinned, in order.
    fn unpinned_keys(&self, indices: &[usize]) -> Vec<usize> {
        let tabs = self.ivars().tabs.borrow();
        let mut sorted = indices.to_vec();
        sorted.sort_unstable();
        sorted
            .into_iter()
            .filter(|index| !tabs.is_pinned(*index))
            .filter_map(|index| tabs.get(index).map(|tab| page_key(tab)))
            .collect()
    }

    /// Moves the tabs `keys` one after another right behind the tab
    /// `anchor`, keeping their order.
    fn gather_after(&self, keys: &[usize], anchor: usize) {
        let mut previous = anchor;
        for key in keys {
            let order = self.tab_keys();
            let position = |wanted: usize| order.iter().position(|key| *key == wanted);
            let (Some(from), Some(after)) = (position(*key), position(previous)) else {
                continue;
            };
            // Taking the tab out first shifts later positions down by one.
            let to = if from > after { after + 1 } else { after };
            self.ivars().tabs.borrow_mut().move_tab(from, to);
            previous = *key;
        }
    }
}
