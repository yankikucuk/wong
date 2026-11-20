//! A window's workspaces (project decision 37).
//!
//! A standard window shows the tabs of one workspace in its tab list
//! (`ivars.tabs`, which every other part of the controller uses). The tabs
//! of its other workspaces wait here: either open (web views that were
//! shown before and keep their state) or saved (addresses from the last
//! session, opened only when the user switches to that workspace, so a
//! launch does not load every workspace's pages).
//!
//! Switching swaps the shown tab list with a waiting one. The workspace
//! list itself (names, icons) is shared by all windows; see `workspaces`.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_web_kit::WKWebView;

use super::{BrowserWindowController, BrowsingMode, OPEN_WINDOWS, page_key};
use crate::model::search_shortcuts::WindowScope;
use crate::model::session::{SavedTab, WorkspaceTabs};
use crate::model::tab_list::{AfterClose, TabList};
use crate::services::settings;

/// Tabs of a workspace the window does not show right now.
pub enum WaitingTabs {
    /// Shown before in this run; the web views keep their pages.
    Open(TabList<Retained<WKWebView>>),
    /// From the saved session; opened on the first switch.
    Saved {
        /// The saved tabs, in tab order.
        tabs: Vec<SavedTab>,
        /// Index of the tab that was selected when the session was saved.
        selected: usize,
    },
}

impl WaitingTabs {
    /// Whether the workspace waits with no tabs at all.
    fn is_empty(&self) -> bool {
        match self {
            WaitingTabs::Open(tabs) => tabs.is_empty(),
            WaitingTabs::Saved { tabs, .. } => tabs.is_empty(),
        }
    }
}

/// A workspace this window does not show right now, with its tabs.
pub struct WaitingWorkspace {
    /// The workspace's id (`model::workspaces`).
    pub id: String,
    /// The workspace's tabs, open or saved.
    pub tabs: WaitingTabs,
    /// The workspace's split view, for open tabs (decision 38); saved tabs
    /// carry it in their `split` flags.
    pub split: Vec<Retained<WKWebView>>,
}

impl BrowserWindowController {
    /// The workspace this window shows (empty for private windows).
    pub fn workspace_id(&self) -> String {
        self.ivars().workspace.borrow().clone()
    }

    /// Sets the workspace a new or restored window shows, falling back to
    /// the first workspace for ids that no longer exist.
    pub(super) fn start_in_workspace(&self, id: &str) {
        if self.ivars().mode == BrowsingMode::Private {
            return;
        }
        let workspaces = settings::workspaces();
        let id = workspaces
            .get(id)
            .map(|workspace| workspace.id.clone())
            .unwrap_or_else(|| workspaces.first_id().to_string());
        *self.ivars().workspace.borrow_mut() = id;
    }

    /// Keeps the saved tabs of the window's other workspaces for later.
    pub(super) fn keep_saved_workspaces(&self, others: &[WorkspaceTabs]) {
        let workspaces = settings::workspaces();
        let mut waiting = self.ivars().waiting_workspaces.borrow_mut();
        for other in others {
            if workspaces.get(&other.workspace).is_none() {
                continue;
            }
            waiting.push(WaitingWorkspace {
                id: other.workspace.clone(),
                tabs: WaitingTabs::Saved {
                    tabs: other.tabs.clone(),
                    selected: other.selected,
                },
                split: Vec::new(),
            });
        }
    }

    /// Shows workspace `id` in this window: the current tabs wait, the
    /// target's tabs come back (or open, or a new tab when it has none).
    pub fn switch_workspace(&self, id: &str) {
        self.switch_workspace_opening(id, None);
    }

    /// Like [`Self::switch_workspace`]; a workspace without tabs opens
    /// `first` instead of an empty new tab. Returns whether `first` was
    /// opened that way (otherwise the caller opens it where it wants).
    pub fn switch_workspace_opening(&self, id: &str, first: Option<&str>) -> bool {
        let ivars = self.ivars();
        if ivars.mode == BrowsingMode::Private || *ivars.workspace.borrow() == id {
            return false;
        }
        self.hide_suggestions();
        self.close_address_palette();
        if let Some(bar) = ivars.find_bar.get() {
            bar.hide();
        }
        // The tabs on screen are left now: their idle time for tab
        // sleeping counts from here, not from when they were last left
        // inside their workspace.
        for shown in self.shown_web_views() {
            self.stamp_left(page_key(&shown));
        }
        // Each workspace keeps its own split view (as in Zen).
        let current_split = std::mem::take(&mut *ivars.split_group.borrow_mut());
        // Essentials go along to the workspace shown next (decision 42).
        let essentials = self.take_essentials();

        let current_tabs = std::mem::take(&mut *ivars.tabs.borrow_mut());
        let current_id = ivars.workspace.replace(id.to_string());
        let target = {
            let mut waiting = ivars.waiting_workspaces.borrow_mut();
            if !current_tabs.is_empty() {
                waiting.push(WaitingWorkspace {
                    id: current_id,
                    tabs: WaitingTabs::Open(current_tabs),
                    split: current_split,
                });
            }
            waiting
                .iter()
                .position(|workspace| workspace.id == id)
                .map(|index| waiting.remove(index))
        };
        let opened_first = match target.map(|workspace| (workspace.tabs, workspace.split)) {
            Some((WaitingTabs::Open(tabs), split)) => {
                *ivars.tabs.borrow_mut() = tabs;
                *ivars.split_group.borrow_mut() = split;
                false
            }
            Some((WaitingTabs::Saved { tabs, selected }, _)) => {
                self.open_saved_tabs(&tabs, selected);
                false
            }
            None => {
                self.open_new_tab(first);
                first.is_some()
            }
        };
        self.bring_essentials(essentials);
        self.show_selected_tab();
        self.schedule_refresh();
        opened_first
    }

    /// The container of workspace `id` (the shown one for `None`), or empty
    /// for the shared cookies, private windows and deleted containers.
    pub(super) fn workspace_container(&self, id: Option<&str>) -> String {
        if self.ivars().mode == BrowsingMode::Private {
            return String::new();
        }
        let id = id
            .map(str::to_string)
            .unwrap_or_else(|| self.workspace_id());
        let container = settings::workspaces()
            .get(&id)
            .map(|workspace| workspace.container.clone())
            .unwrap_or_default();
        if settings::containers().get(&container).is_some() {
            container
        } else {
            String::new()
        }
    }

    /// Where text typed in this window is searched from, for search
    /// shortcuts (decision 60d): the container of the current workspace,
    /// the shared store for a workspace without one, or a private window.
    pub(super) fn search_scope(&self) -> WindowScope {
        if self.ivars().mode == BrowsingMode::Private {
            return WindowScope::Private;
        }
        match self.workspace_container(None) {
            container if container.is_empty() => WindowScope::Shared,
            container => WindowScope::Container(container),
        }
    }

    /// The search engines for text typed in this window, with the search
    /// shortcuts that apply where it is ([`Self::search_scope`]).
    pub(super) fn search_engines(&self) -> crate::model::search_engine::SearchEngines {
        settings::search_engines_for(&self.search_scope())
    }

    /// The data store for tabs of `container` (empty: the window's own).
    pub(super) fn data_store_for_container(
        &self,
        container: &str,
    ) -> Retained<objc2_web_kit::WKWebsiteDataStore> {
        if container.is_empty() {
            return self.ivars().data_store.clone();
        }
        crate::services::web_view_configuration::container_data_store(container, self.mtm())
            .unwrap_or_else(|| self.ivars().data_store.clone())
    }

    /// Next (`step` 1) or previous (`step` -1) workspace, wrapping around.
    pub fn switch_to_neighbour_workspace(&self, step: isize) {
        let next = settings::workspaces()
            .neighbour(&self.workspace_id(), step)
            .to_string();
        self.switch_workspace(&next);
    }

    /// Opens saved tabs as the shown tab list, with their pins and mutes.
    ///
    /// Like a restored window (`open_selecting`), every tab starts asleep
    /// and only the one shown loads. Opening each as a new tab loaded all
    /// of a workspace's pages at once, forty pages and forty rebuilds of
    /// the tab list for a workspace of forty tabs (ADR 0035, F08).
    fn open_saved_tabs(&self, saved: &[SavedTab], selected: usize) {
        for tab in saved {
            self.add_sleeping_tab(&tab.address);
        }
        if self.ivars().tabs.borrow().is_empty() {
            self.open_new_tab(None);
            return;
        }
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            if !tabs.select(selected) {
                tabs.select(0);
            }
        }
        self.restore_tab_states(saved);
    }

    /// Moves the tab at `index` into workspace `id`. When it is the last tab
    /// shown, a new tab takes its place so the window stays open.
    pub fn move_tab_to_workspace(&self, index: usize, id: &str) {
        let ivars = self.ivars();
        if *ivars.workspace.borrow() == id || settings::workspaces().get(id).is_none() {
            return;
        }
        if ivars.tabs.borrow().len() == 1 {
            self.open_new_tab(None);
        }
        if let Some(tab) = ivars.tabs.borrow().get(index) {
            self.forget_in_split(tab);
            // Folders are per workspace; an Essential moved to one
            // workspace belongs to it alone.
            self.forget_folder_membership(tab);
            self.forget_pinned_state(tab);
        }
        let closed = ivars.tabs.borrow_mut().close(index);
        let web_view = match closed {
            Some(AfterClose::Closed(web_view) | AfterClose::ClosedLast(web_view)) => web_view,
            None => return,
        };
        // Leaves the screen; the next shown tab takes its place.
        web_view.removeFromSuperview();
        // A web view cannot change its data store: into a workspace with
        // another container the page moves by address and opens there.
        if self.workspace_container(None) != self.workspace_container(Some(id)) {
            self.move_page_to_container_workspace(&web_view, id);
        } else {
            self.move_web_view_to_waiting_workspace(web_view, id);
        }
        self.show_selected_tab();
        self.schedule_refresh();
    }

    /// Second half of moving a tab into a workspace with the same
    /// container: the web view itself joins that workspace's open tabs,
    /// or, when the workspace was never opened, only its address is kept
    /// and the web view is released.
    fn move_web_view_to_waiting_workspace(&self, web_view: Retained<WKWebView>, id: &str) {
        let mut waiting = self.ivars().waiting_workspaces.borrow_mut();
        match waiting.iter_mut().find(|workspace| workspace.id == id) {
            Some(WaitingWorkspace {
                tabs: WaitingTabs::Open(tabs),
                ..
            }) => {
                tabs.insert_after_selected(web_view, false);
            }
            Some(WaitingWorkspace {
                tabs: WaitingTabs::Saved { tabs, .. },
                ..
            }) => {
                if let Some(address) = self.address_to_keep(&web_view) {
                    tabs.push(SavedTab::plain(address));
                }
                drop(waiting);
                self.release_web_view(&web_view);
            }
            None => {
                let mut tabs = TabList::new();
                tabs.push_and_select(web_view);
                waiting.push(WaitingWorkspace {
                    id: id.to_string(),
                    tabs: WaitingTabs::Open(tabs),
                    split: Vec::new(),
                });
            }
        }
    }

    /// Second half of moving a tab into a workspace with another container:
    /// the address goes there (opened in the target's store if that
    /// workspace's tabs are open, kept as an address otherwise) and the old
    /// web view is released.
    fn move_page_to_container_workspace(&self, web_view: &WKWebView, id: &str) {
        let address = self.address_to_keep(web_view);
        self.release_web_view(web_view);
        let Some(address) = address else {
            return;
        };
        let target_store = self.data_store_for_container(&self.workspace_container(Some(id)));
        let mut waiting = self.ivars().waiting_workspaces.borrow_mut();
        match waiting.iter_mut().find(|workspace| workspace.id == id) {
            Some(WaitingWorkspace {
                tabs: WaitingTabs::Open(tabs),
                ..
            }) => {
                let url = objc2_foundation::NSURL::URLWithString(
                    &objc2_foundation::NSString::from_str(&address),
                );
                let moved =
                    self.make_tab_in_store(&target_store, self.sound_needs_a_click(url.as_deref()));
                if let Some(url) = url {
                    self.load_on_wongs_behalf(&moved, &url);
                }
                tabs.insert_after_selected(moved, false);
            }
            Some(WaitingWorkspace {
                tabs: WaitingTabs::Saved { tabs, .. },
                ..
            }) => tabs.push(SavedTab::plain(address)),
            None => waiting.push(WaitingWorkspace {
                id: id.to_string(),
                tabs: WaitingTabs::Saved {
                    tabs: vec![SavedTab::plain(address)],
                    selected: 0,
                },
                split: Vec::new(),
            }),
        }
    }

    /// The tabs of `tabs` as the session stores them, and the selection;
    /// members of `split` are marked as the split view.
    pub(super) fn saved_tabs(
        &self,
        tabs: &TabList<Retained<WKWebView>>,
        split: &[Retained<WKWebView>],
    ) -> (Vec<SavedTab>, usize) {
        let audio = self.ivars().tab_audio.borrow();
        let saved: Vec<SavedTab> = tabs
            .iter()
            .enumerate()
            .filter_map(|(index, tab)| {
                self.address_to_keep(tab).map(|address| SavedTab {
                    address,
                    pinned: tabs.is_pinned(index),
                    muted: audio.is_muted(page_key(tab)),
                    split: split.len() > 1
                        && split.iter().any(|member| std::ptr::eq(&**member, &**tab)),
                    title: self.custom_title(tab),
                    folder: self.folder_id_of(tab),
                    essential: self.is_essential(tab),
                    home: if tabs.is_pinned(index) {
                        self.pinned_home(tab).unwrap_or_default()
                    } else {
                        String::new()
                    },
                })
            })
            .collect();
        let selected = tabs
            .selected_index()
            .unwrap_or(0)
            .min(saved.len().saturating_sub(1));
        (saved, selected)
    }

    /// The waiting workspaces as the session stores them.
    pub(super) fn saved_waiting_workspaces(&self) -> Vec<WorkspaceTabs> {
        self.ivars()
            .waiting_workspaces
            .borrow()
            .iter()
            .filter_map(|workspace| {
                let (tabs, selected) = match &workspace.tabs {
                    WaitingTabs::Open(tabs) => self.saved_tabs(tabs, &workspace.split),
                    WaitingTabs::Saved { tabs, selected } => (tabs.clone(), *selected),
                };
                (!tabs.is_empty()).then(|| WorkspaceTabs {
                    workspace: workspace.id.clone(),
                    tabs,
                    selected,
                })
            })
            .collect()
    }

    /// Whether `web_view` belongs to this window: a shown tab, an open
    /// tab of a workspace that is not shown, or the link preview. For
    /// messages from pages, which arrive whether or not the page is on
    /// screen.
    pub(super) fn holds_web_view(&self, web_view: &WKWebView) -> bool {
        let is_preview = self
            .ivars()
            .glance
            .borrow()
            .as_ref()
            .is_some_and(|glance| std::ptr::eq(&*glance.web_view, web_view));
        is_preview
            || self
                .every_web_view()
                .iter()
                .any(|held| std::ptr::eq(&**held, web_view))
    }

    /// The workspace to show when the shown one just lost its last tab:
    /// the next one this window still holds tabs for
    /// (`Workspaces::next_with_tabs`). `None` in private windows, which
    /// have no workspaces, and when no other workspace has tabs.
    pub(super) fn next_workspace_with_tabs(&self) -> Option<String> {
        let waiting = self.ivars().waiting_workspaces.borrow();
        let has_tabs = |id: &str| {
            waiting
                .iter()
                .any(|workspace| workspace.id == id && !workspace.tabs.is_empty())
        };
        settings::workspaces()
            .next_with_tabs(&self.workspace_id(), has_tabs)
            .map(str::to_string)
    }

    /// Releases the web views of every waiting workspace (window closing).
    pub(super) fn release_waiting_workspaces(&self) {
        let waiting = std::mem::take(&mut *self.ivars().waiting_workspaces.borrow_mut());
        for workspace in waiting {
            self.release_waiting_workspace(workspace);
        }
    }

    /// Releases the open web views of a waiting workspace that goes.
    fn release_waiting_workspace(&self, workspace: WaitingWorkspace) {
        if let WaitingTabs::Open(tabs) = workspace.tabs {
            for web_view in tabs.iter() {
                self.release_web_view(web_view);
            }
        }
    }

    /// After workspace `id` was deleted: windows showing it switch to
    /// `replacement`, and every window drops its waiting tabs for it.
    pub fn workspace_deleted(id: &str, replacement: &str) {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            if controller.ivars().mode == BrowsingMode::Private {
                continue;
            }
            if controller.workspace_id() == id {
                controller.switch_workspace(replacement);
            }
            let removed: Vec<WaitingWorkspace> = controller
                .ivars()
                .waiting_workspaces
                .borrow_mut()
                .extract_if(.., |workspace| workspace.id == id)
                .collect();
            for workspace in removed {
                controller.release_waiting_workspace(workspace);
            }
            controller.schedule_refresh();
        }
    }

    /// Redraws every window after the workspace list changed (new, edit).
    pub fn workspaces_changed() {
        let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
        for controller in windows {
            controller.schedule_refresh();
        }
    }
}
