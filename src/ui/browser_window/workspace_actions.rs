//! Creating, editing and deleting workspaces from the Window menu and the
//! sidebar, and site routes (decision 39): a site the user tied to a
//! workspace opens there, whichever workspace the window shows when it is
//! asked for.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use super::*;

impl BrowserWindowController {
    /// The workspace `url`'s site is routed to, when that is another
    /// workspace than the shown one (decision 39). Private windows have no
    /// workspaces and no routes.
    pub(super) fn routed_workspace(&self, url: &str) -> Option<String> {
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
    pub(super) fn open_in_routed_workspace(&self, url: &str) -> bool {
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
        self.give_page_focus();
        true
    }
}

impl BrowserWindowController {
    /// Asks for a new workspace's details, adds it and shows it here.
    pub(super) fn create_workspace(&self) {
        let Some(details) = workspace_dialogs::ask_details(None, self.mtm()) else {
            return;
        };
        let mut workspaces = settings::workspaces();
        let id = workspaces.add(&details.name, &details.symbol);
        workspaces.set_container(&id, &details.container);
        workspaces.set_color(&id, &details.color);
        settings::set_workspaces(&workspaces);
        Self::workspaces_changed();
        self.switch_workspace(&id);
    }

    /// Asks for new details of the shown workspace and stores them.
    pub(super) fn edit_shown_workspace(&self) {
        let mut workspaces = settings::workspaces();
        let id = self.workspace_id();
        let Some(current) = workspaces.get(&id).cloned() else {
            return;
        };
        let Some(details) = workspace_dialogs::ask_details(Some(&current), self.mtm()) else {
            return;
        };
        workspaces.edit(&id, &details.name, &details.symbol);
        // Tabs already open keep their store; new tabs use this one.
        workspaces.set_container(&id, &details.container);
        workspaces.set_color(&id, &details.color);
        settings::set_workspaces(&workspaces);
        Self::workspaces_changed();
    }

    /// Deletes the shown workspace after asking, with its site routes and
    /// live folders; every window closes its tabs. The last one stays.
    pub(super) fn delete_shown_workspace(&self) {
        let mut workspaces = settings::workspaces();
        let id = self.workspace_id();
        let Some(current) = workspaces.get(&id).cloned() else {
            return;
        };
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

    /// Ties the site of the tab `sender` names (its tag) to the workspace
    /// it names (its identifier), or unties it for an empty identifier.
    pub(super) fn route_site_from_menu_item(&self, sender: &NSMenuItem) {
        let Ok(index) = usize::try_from(sender.tag()) else {
            return;
        };
        let workspace = sender
            .identifier()
            .map(|id| id.to_string())
            .unwrap_or_default();
        let Some(web_view) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let Some(host) = self.page_url(&web_view).and_then(|url| url.host()) else {
            return;
        };
        let mut routes = settings::site_routes();
        if workspace.is_empty() {
            routes.remove(&crate::model::site_routes::route_domain(&host.to_string()));
        } else {
            routes.set(&host.to_string(), &workspace);
        }
        settings::set_site_routes(&routes);
        Self::workspaces_changed();
    }
}
