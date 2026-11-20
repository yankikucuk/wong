//! Keeping the window in step with the selected tab, and which commands
//! are available now.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use std::hash::{DefaultHasher, Hash, Hasher};

use objc2_app_kit::NSAppearanceCustomization;

use super::*;

/// How long `schedule_refresh_soon` waits: short enough to pass for
/// "at once", long enough to gather the changes of a busy page.
const LATER_REFRESH_SECONDS: f64 = 0.3;

impl BrowserWindowController {
    /// Whether the menu item or button with `action` can act now (menu and
    /// toolbar validation, the sidebar's buttons). Actions not listed are
    /// always available.
    pub(super) fn can_perform(&self, action: Option<objc2::runtime::Sel>) -> bool {
        let Some(action) = action else { return true };
        let selected = self.selected_web_view();
        if action == sel!(goBack:) {
            selected.is_some_and(|web_view| unsafe { web_view.canGoBack() })
        } else if action == sel!(goForward:) {
            selected.is_some_and(|web_view| unsafe { web_view.canGoForward() })
        } else if action == sel!(reopenClosedTab:) {
            Self::has_closed_tabs()
        } else if action == sel!(printPage:)
            || action == sel!(exportPDF:)
            || action == sel!(saveScreenshot:)
            || action == sel!(saveWholePageScreenshot:)
        {
            selected.is_some_and(|web_view| unsafe { web_view.URL() }.is_some())
        } else if action == sel!(stopLoading:) {
            selected.is_some_and(|web_view| unsafe { web_view.isLoading() })
        } else if action == sel!(toggleReader:)
            || action == sel!(addBookmark:)
            || action == sel!(copyPageAddress:)
            || action == sel!(copyPageAddressAsMarkdown:)
            || action == sel!(fillPassword:)
        {
            selected.is_some_and(|web_view| web_page_url(&web_view).is_some())
        } else if action == sel!(viewPageSource:) {
            selected.is_some_and(|web_view| self.can_view_source(&web_view))
        } else if action == sel!(sharePage:) {
            // Only a website has an address to share (`model::page_share`).
            selected.is_some_and(|web_view| self.shared_page(&web_view).is_some())
        } else if action == sel!(closeTab:) {
            // Off when ⌘W would do nothing: only pinned tabs are open.
            !matches!(
                self.ivars().tabs.borrow().close_shortcut(),
                Some(CloseShortcut::Stay) | None
            )
        } else if action == sel!(moveTabToNewWindow:) {
            let selected = self.ivars().tabs.borrow().selected_index();
            selected.is_some_and(|index| self.can_move_to_new_window(index))
        } else if action == sel!(clearWorkspaceTabs:) {
            self.clear_plan().is_some()
        } else if action == sel!(exportSplitView:) {
            self.ivars().mode == BrowsingMode::Standard
                && self.ivars().split_group.borrow().len() > 1
        } else if action == sel!(showSiteInformation:) {
            selected.is_some_and(|web_view| site_of(&web_view).is_some())
        } else if action == sel!(toggleLibrary:) || action == sel!(toggleCompactSidebar:) {
            self.ivars().layout.get() == TabLayout::Sidebar
        } else if action == sel!(showZappedElements:) {
            self.ivars().mode == BrowsingMode::Standard && self.has_zaps()
        } else if action == sel!(boostSite:) || action == sel!(zapElements:) {
            self.ivars().mode == BrowsingMode::Standard
                && selected.is_some_and(|web_view| site_of(&web_view).is_some())
        } else if action == sel!(newWorkspace:)
            || action == sel!(editWorkspaceTheme:)
            || action == sel!(newLiveFolder:)
            || action == sel!(editWorkspace:)
            || action == sel!(nextWorkspace:)
            || action == sel!(previousWorkspace:)
            || action == sel!(selectWorkspaceByNumber:)
            || action == sel!(exportWorkspace:)
        {
            // Private windows have no workspaces.
            self.ivars().mode == BrowsingMode::Standard
        } else if action == sel!(deleteWorkspace:) {
            self.ivars().mode == BrowsingMode::Standard && settings::workspaces().list.len() > 1
        } else if action == sel!(selectNextTab:)
            || action == sel!(selectPreviousTab:)
            || action == sel!(closeOtherTabs:)
            || action == sel!(moveTabLeft:)
            || action == sel!(moveTabRight:)
            || action == sel!(splitWithPreviousTab:)
        {
            self.ivars().tabs.borrow().len() > 1
        } else if action == sel!(closeSplitView:)
            || action == sel!(focusNextPane:)
            || action == sel!(focusPreviousPane:)
        {
            self.shown_web_views().len() > 1
        } else {
            true
        }
    }

    // MARK: Refreshing the interface
    /// Queues `refresh_now` for the next run loop pass. Used from delegate
    /// and observer callbacks, and so that a button is never removed while
    /// its own action is still running.
    pub(super) fn schedule_refresh(&self) {
        if self.ivars().refresh_scheduled.replace(true) {
            return;
        }
        let none: Option<&AnyObject> = None;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(performScheduledRefresh),
                withObject: none,
                afterDelay: 0.0f64
            ];
        }
    }

    /// Queues `refresh_now` for a little later, unless a refresh is
    /// queued already. For changes nobody waits for (a background tab's
    /// title): what arrives within the delay is shown by one refresh.
    pub(super) fn schedule_refresh_soon(&self) {
        let ivars = self.ivars();
        if ivars.refresh_scheduled.get() || ivars.later_refresh_scheduled.replace(true) {
            return;
        }
        let none: Option<&AnyObject> = None;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(performScheduledRefresh),
                withObject: none,
                afterDelay: LATER_REFRESH_SECONDS
            ];
        }
    }

    /// Brings tab pills, address field and window title in line with the
    /// tab list.
    pub(super) fn refresh_now(&self) {
        let ivars = self.ivars();
        let workspaces = settings::workspaces();
        let shown_workspace = (ivars.mode == BrowsingMode::Standard).then(|| self.workspace_id());
        let move_targets: std::rc::Rc<Vec<(String, String)>> = std::rc::Rc::new(
            workspaces
                .list
                .iter()
                .filter(|workspace| Some(&workspace.id) != shown_workspace.as_ref())
                .filter(|_| shown_workspace.is_some())
                .map(|workspace| (workspace.id.clone(), workspace.name.clone()))
                .collect(),
        );
        let routes = settings::site_routes();
        // The shown workspace's theme or colour over the window background.
        if let Some(window_layout) = ivars.window_layout.get() {
            let tint = shown_workspace
                .as_deref()
                .and_then(|id| workspaces.get(id))
                .and_then(|workspace| match &workspace.theme {
                    Some(theme) => Some(window_layout::Tint::theme(theme)),
                    None if !workspace.color.is_empty() => Some(window_layout::Tint::single(
                        crate::ui::dialogs::container_ui::color(&workspace.color),
                        &workspace.color,
                    )),
                    None => None,
                });
            window_layout.set_tint(tint);
        }
        // The workspace list was read once above; asking `accent()`
        // three times read and parsed it three more times per refresh
        // (ADR 0035, F15).
        let accent = self.accent_among(&workspaces);
        if let Some((bar, _)) = ivars.loading_bar.get() {
            bar.setFillColor(&accent);
        }
        let address_field = ivars.address_field.get().and_then(|field| {
            field
                .downcast_ref::<address_field::AddressField>()
                .map(|field| field.retain())
        });
        if let Some(address_field) = address_field {
            address_field.set_accent(Some(accent.clone()));
        }
        let route_choices: std::rc::Rc<Vec<(String, String)>> =
            std::rc::Rc::new(if shown_workspace.is_some() && workspaces.list.len() > 1 {
                workspaces
                    .list
                    .iter()
                    .map(|workspace| (workspace.id.clone(), workspace.name.clone()))
                    .collect()
            } else {
                Vec::new()
            });
        // Asked once: per tab it went over the whole tab list for every
        // tab, at each refresh.
        let multi_selected = self.multi_selected_indices();
        let shown = self.shown_web_views();
        self.tidy_folders();
        let folder_summaries = self.folder_summaries();
        // Folders are drawn by the sidebar list only.
        let folder_choices = (ivars.layout.get() == TabLayout::Sidebar)
            .then(|| std::rc::Rc::new(self.shown_folder_choices()));
        let summaries: Vec<TabSummary> = {
            let tabs = ivars.tabs.borrow();
            let audio = ivars.tab_audio.borrow();
            let selected = tabs.selected_index();
            tabs.iter()
                .enumerate()
                .map(|(index, web_view)| {
                    let title = self.display_title(web_view);
                    let host = self
                        .page_url(web_view)
                        .and_then(|url| url.host())
                        .map(|host| host.to_string());
                    let folder_id = self.folder_id_of(web_view);
                    let in_shown = shown.iter().any(|pane| ptr::eq(&**pane, &**web_view));
                    TabSummary {
                        folder: folder_summaries.get(&folder_id).cloned(),
                        folder_choices: folder_choices
                            .as_ref()
                            .filter(|_| !tabs.is_pinned(index))
                            .map(std::rc::Rc::clone),
                        selection_count: if multi_selected.contains(&index) {
                            multi_selected.len()
                        } else {
                            0
                        },
                        is_sleeping: self.is_asleep(web_view),
                        badge: tab_views::pinned_badge(host.as_deref(), &title),
                        title,
                        // Every pane of a shown split view looks selected.
                        is_selected: Some(index) == selected || (shown.len() > 1 && in_shown),
                        // `can_split_with`, with what is shown asked once.
                        can_split: selected.is_some_and(|selected| selected != index)
                            && shown.len() < split_view::MAXIMUM_PANES
                            && !in_shown,
                        can_move_to_new_window: self.can_move_to_new_window(index),
                        is_pinned: tabs.is_pinned(index),
                        is_essential: self.is_essential(web_view),
                        accent: accent.clone(),
                        can_go_home: tabs.is_pinned(index) && self.has_left_home(web_view),
                        offers_essentials: ivars.mode == BrowsingMode::Standard,
                        audio: audio.indicator(page_key(web_view)),
                        capture: tab_capture::capture_of(web_view),
                        icon: host.as_deref().and_then(|host| self.site_icon(host)),
                        move_targets: std::rc::Rc::clone(&move_targets),
                        route_choices: if host.is_some() {
                            std::rc::Rc::clone(&route_choices)
                        } else {
                            std::rc::Rc::new(Vec::new())
                        },
                        routed_to: host
                            .as_deref()
                            .and_then(|host| routes.workspace_for(host))
                            .map(str::to_string),
                    }
                })
                .collect()
        };

        let mtm = self.mtm();
        // Rebuilding the tab list would remove the rename field under the
        // typing; the list catches up when renaming ends.
        let rebuild_tabs = !self.is_renaming();
        match ivars.layout.get() {
            _ if !rebuild_tabs => {}
            TabLayout::Top => {
                if let Some(strip) = ivars.tab_strip.get() {
                    tab_views::rebuild(
                        &strip.stack,
                        &summaries,
                        NSUserInterfaceLayoutOrientation::Horizontal,
                        0,
                        self,
                        mtm,
                    );
                    self.reveal_new_rows(&strip.stack);
                    self.refresh_tab_strip_visibility();
                }
            }
            TabLayout::Sidebar => {
                if let Some(sidebar) = ivars.sidebar.get() {
                    // Pinned tabs come first in the tab list; they get the grid.
                    let pinned_count = ivars.tabs.borrow().pinned_count().min(summaries.len());
                    let (pinned, unpinned) = summaries.split_at(pinned_count);
                    let rail = sidebar.rail.get();
                    let columns = if rail {
                        1
                    } else {
                        tab_views::PINNED_GRID_COLUMNS
                    };
                    tab_views::rebuild_pinned_grid(
                        &sidebar.pinned_grid,
                        pinned,
                        columns,
                        self,
                        mtm,
                    );
                    self.refresh_media_card(&sidebar.media_slot);
                    let can_clear = self.clear_plan().is_some();
                    let workspaces_look = self.fingerprint_of(|hasher| {
                        workspaces.to_json().hash(hasher);
                        for container in &settings::containers().list {
                            (
                                &container.id,
                                &container.name,
                                &container.color,
                                &container.symbol,
                            )
                                .hash(hasher);
                        }
                        shown_workspace.hash(hasher);
                        can_clear.hash(hasher);
                    });
                    // The header and the marks are made again only when
                    // something they show changed.
                    if ivars.built_workspaces.replace(Some(workspaces_look))
                        != Some(workspaces_look)
                    {
                        tab_views::rebuild_workspaces(
                            sidebar,
                            &workspaces.list,
                            shown_workspace.as_deref(),
                            &accent,
                            can_clear,
                            self,
                            mtm,
                        );
                    }
                    if rail {
                        tab_views::rebuild_rail_list(
                            &sidebar.stack,
                            unpinned,
                            pinned_count,
                            self,
                            mtm,
                        );
                    } else {
                        tab_views::rebuild(
                            &sidebar.stack,
                            unpinned,
                            NSUserInterfaceLayoutOrientation::Vertical,
                            pinned_count,
                            self,
                            mtm,
                        );
                        self.refresh_live_folders(&sidebar.stack);
                    }
                    self.reveal_new_rows(&sidebar.root);
                    // The database is read again only after the library
                    // changed (`library_did_change`), not on every refresh.
                    if ivars.bookmarks_stale.replace(false) {
                        *ivars.sidebar_bookmarks.borrow_mut() =
                            library::with_library(library::Library::bookmark_tree)
                                .unwrap_or_default();
                    }
                    // The rows are made again only when a bookmark, an
                    // icon or the look changed. Every refresh used to
                    // make them all again: 200 rows for each title
                    // change of any tab (ADR 0035, F15).
                    let bookmarks = ivars.sidebar_bookmarks.borrow();
                    let icons: Vec<Option<Retained<NSImage>>> = bookmarks
                        .iter()
                        .map(|node| self.bookmark_icon(node))
                        .collect();
                    let bookmarks_look = self.fingerprint_of(|hasher| {
                        for (node, icon) in bookmarks.iter().zip(&icons) {
                            (node.id, &node.title, &node.url).hash(hasher);
                            (node.kind == library::NodeKind::Folder).hash(hasher);
                            // Which image, not what it shows: a new icon
                            // is a new object.
                            icon.as_ref()
                                .map(|icon| Retained::as_ptr(icon) as usize)
                                .hash(hasher);
                        }
                    });
                    if ivars.built_bookmarks.replace(Some(bookmarks_look)) != Some(bookmarks_look) {
                        let icon_of = |node: &library::BookmarkNode| {
                            bookmarks
                                .iter()
                                .position(|listed| listed.id == node.id)
                                .and_then(|index| icons[index].clone())
                        };
                        tab_views::rebuild_bookmarks(sidebar, &bookmarks, &icon_of, self, mtm);
                    }
                }
            }
        }

        // The shield and the sidebar controls are refreshed once each:
        // the address field's refresh used to do the shield a second
        // time, and `refresh_loading_state` does the sidebar controls.
        self.refresh_address_text();
        self.refresh_window_title();
        self.refresh_address_shield();
        self.refresh_capture_badge();
        self.refresh_reader_item();
        self.refresh_waiting_view();
        self.refresh_loading_state();
        self.refresh_insecure_warning();
    }

    /// A number that changes when what `describe` hashes changes, or when
    /// the look every row depends on does: the language, the density,
    /// the appearance, the layout and the icon rail. Parts of the
    /// sidebar are built again only when their number changed.
    fn fingerprint_of(&self, describe: impl FnOnce(&mut DefaultHasher)) -> u64 {
        let ivars = self.ivars();
        let mut hasher = DefaultHasher::new();
        crate::localization::active_language()
            .code()
            .hash(&mut hasher);
        (design::density::current() == design::density::Density::Compact).hash(&mut hasher);
        (ivars.layout.get() == TabLayout::Sidebar).hash(&mut hasher);
        ivars
            .sidebar
            .get()
            .is_some_and(|sidebar| sidebar.rail.get())
            .hash(&mut hasher);
        ivars
            .window
            .get()
            .map(|window| window.effectiveAppearance().name().to_string())
            .hash(&mut hasher);
        describe(&mut hasher);
        hasher.finish()
    }

    /// Whether the selected tab's page is loading (Reload turns into Stop).
    pub(super) fn selected_is_loading(&self) -> bool {
        self.selected_web_view()
            .is_some_and(|web_view| unsafe { web_view.isLoading() })
    }

    /// With tabs on top, the strip shows only from two tabs on, as in
    /// Safari: a single page needs no tab (decision 45). Focus mode hides it
    /// too.
    pub(super) fn refresh_tab_strip_visibility(&self) {
        let ivars = self.ivars();
        let Some(strip) = ivars.tab_strip.get() else {
            return;
        };
        let single = ivars.tabs.borrow().len() < 2;
        let hidden = self.is_focus_mode() || single;
        if strip.accessory.isHidden() != hidden {
            strip.accessory.setHidden(hidden);
        }
    }

    /// The shown workspace's colour for selections and outlines (decision
    /// 43): its theme's first colour, else its plain colour; `None` when it
    /// has neither, and in a private window, which shows no workspace and
    /// keeps its own accent.
    pub(super) fn workspace_accent(&self) -> Option<Retained<objc2_app_kit::NSColor>> {
        self.workspace_accent_among(&settings::workspaces())
    }

    /// [`Self::workspace_accent`] for a caller that has the workspace
    /// list at hand.
    fn workspace_accent_among(
        &self,
        workspaces: &crate::model::workspaces::Workspaces,
    ) -> Option<Retained<objc2_app_kit::NSColor>> {
        if self.is_private() {
            return None;
        }
        let workspace = workspaces.get(&self.workspace_id())?;
        if let Some((red, green, blue)) = workspace
            .theme
            .as_ref()
            .and_then(|theme| theme.components().first().copied())
        {
            return Some(crate::ui::design::theme::shade::user_color(
                red, green, blue,
            ));
        }
        (!workspace.color.is_empty())
            .then(|| crate::ui::dialogs::container_ui::color(&workspace.color))
    }

    /// The window's one accent (decision 55): the shown workspace's
    /// colour, or the window's accent token (the default one, or a
    /// private window's), which follows the appearance.
    pub(super) fn accent(&self) -> Retained<objc2_app_kit::NSColor> {
        self.accent_among(&settings::workspaces())
    }

    /// [`Self::accent`] for a caller that has the workspace list at hand.
    fn accent_among(
        &self,
        workspaces: &crate::model::workspaces::Workspaces,
    ) -> Retained<objc2_app_kit::NSColor> {
        self.workspace_accent_among(workspaces)
            .unwrap_or_else(|| self.surfaces().accent.color())
    }

    /// The window's title (Window menu, Mission Control): the shown tab's
    /// name, marked in a private window.
    pub(super) fn refresh_window_title(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let page_title = self
            .selected_web_view()
            .map(|web_view| self.display_title(&web_view))
            .unwrap_or_else(|| text(Text::NewTabTitle).to_string());
        let title = match self.ivars().mode {
            BrowsingMode::Standard => page_title,
            BrowsingMode::Private => {
                format!("{page_title} · {}", text(Text::PrivateWindowTitleSuffix))
            }
        };
        window.setTitle(&NSString::from_str(&title));
    }
}

impl BrowserWindowController {
    /// Runs the refresh queued by `schedule_refresh` or `schedule_refresh_soon`;
    /// a later refresh still queued is cancelled, as this one does its work.
    pub(super) fn run_scheduled_refresh(&self) {
        self.ivars().refresh_scheduled.set(false);
        if self.ivars().later_refresh_scheduled.replace(false) {
            // This refresh does the later one's work too.
            unsafe {
                let none: Option<&AnyObject> = None;
                let _: () = msg_send![
                    objc2::class!(NSObject),
                    cancelPreviousPerformRequestsWithTarget: self,
                    selector: sel!(performScheduledRefresh),
                    object: none
                ];
            }
        }
        self.refresh_now();
        if self.ivars().navigation_alignment_due.replace(false) {
            self.align_navigation_row();
        }
    }
}

impl BrowserWindowController {
    /// Whether a menu item can act now; its title and check mark are
    /// brought up to date on the way (reader, tab menu, focus mode,
    /// library).
    pub(super) fn menu_item_is_enabled(&self, item: &NSMenuItem) -> bool {
        self.update_reader_menu_title(item);
        self.update_tab_menu_titles(item);
        if item.action() == Some(sel!(toggleFocusMode:)) {
            set_checked(item, self.is_focus_mode());
        }
        if item.action() == Some(sel!(toggleLibrary:)) {
            // A check mark while the sidebar shows the library.
            set_checked(item, self.is_library_open());
        }
        if item.action() == Some(sel!(pageMenuCommand:)) {
            // An item of a page's context menu (`page_menu`).
            self.page_menu_item_is_enabled(item)
        } else {
            self.can_perform(item.action())
        }
    }
}
