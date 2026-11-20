//! Moving a tab out of its window (decision 57, ADR 0036 "Moving tabs
//! between windows"): into a new window of its own, or into another open
//! window at the place it was dropped. The rules are in
//! `model::tab_moves`; this file takes the tab out of one window and
//! puts it into the other.
//!
//! - A loaded page moves as it is: the web view leaves this controller
//!   (`unwire_web_view`) and the other one takes it over
//!   (`wire_web_view`). Nothing reloads; its history, what was typed
//!   into it, its sound and its own name come along.
//! - A sleeping tab, one of wong's own pages, and a tab whose data store
//!   is not the one the target gives its tabs (another container) move
//!   as an address: it is opened there and the tab here is closed.
//! - Pinned tabs and Essentials stay in their window. A tab leaves its
//!   folder, its split view and a selection of several tabs behind.
//! - Standard and private never mix. A private tab's new window is made
//!   with the same private data store, so the page stays signed in; it
//!   is the only kind of window that shares a private window's store.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use objc2_app_kit::NSStackView;

use super::workspace_tabs::WaitingTabs;
use super::*;
use crate::model::tab_moves::{
    self, Carry, DropOutcome, DropSpot, MovingPage, MovingTab, WindowKind,
};

/// How far down and to the right of its old window a tab's new window
/// opens when no drop point says where.
const NEW_WINDOW_STEP: f64 = space::EXTRA_LARGE;

/// A tab on its way from one window to another.
pub(super) struct MovedTab {
    carried: Carried,
    /// The name the user gave the tab; empty for none.
    custom_title: String,
    /// The site icon the old window had loaded for the tab's host.
    icon: Option<(String, Option<Retained<NSImage>>)>,
}

/// What of the tab travels (`tab_moves::Carry`).
enum Carried {
    /// The web view with its page, and the page's sound state.
    Page(
        Retained<WKWebView>,
        Option<tab_audio::TabAudioState<Retained<WKFrameInfo>>>,
    ),
    /// The address to open (`None` for a new tab page) and whether the
    /// user had muted the tab. The page's frames stay behind, but muting is
    /// the user's choice for the tab and lasts across its page loads, so
    /// it travels like the tab's name does.
    Address {
        address: Option<String>,
        muted: bool,
    },
}

impl BrowserWindowController {
    /// What kind of window this is for a moving tab: standard, or
    /// private with its data store's identity.
    pub(super) fn window_kind(&self) -> WindowKind {
        match self.ivars().mode {
            BrowsingMode::Standard => WindowKind::Standard,
            BrowsingMode::Private => WindowKind::Private {
                store: Retained::as_ptr(&self.ivars().data_store) as usize,
            },
        }
    }

    /// What the rules need to know about the tab at `index`.
    pub(super) fn moving_tab(&self, index: usize) -> Option<MovingTab> {
        let tabs = self.ivars().tabs.borrow();
        let web_view = tabs.get(index)?;
        let waiting: usize = self
            .ivars()
            .waiting_workspaces
            .borrow()
            .iter()
            .map(|workspace| match &workspace.tabs {
                WaitingTabs::Open(tabs) => tabs.len(),
                WaitingTabs::Saved { tabs, .. } => tabs.len(),
            })
            .sum();
        Some(MovingTab {
            is_pinned: tabs.is_pinned(index) || self.is_essential(web_view),
            tabs_in_window: tabs.len() + waiting,
        })
    }

    /// Whether the tab at `index` may get a window of its own: what the
    /// tab menu and Window > Move Tab to New Window ask.
    pub(super) fn can_move_to_new_window(&self, index: usize) -> bool {
        self.moving_tab(index)
            .is_some_and(|tab| tab_moves::may_move_to_new_window(tab).is_ok())
    }

    /// Moves the tab at `index` into a new window of this window's kind.
    /// `top_left` is where the window's corner goes, in screen
    /// coordinates (the point a dragged tab was dropped at); without it
    /// the window opens where new windows do.
    pub(super) fn move_tab_to_new_window(&self, index: usize, top_left: Option<NSPoint>) {
        if !self.can_move_to_new_window(index) {
            return;
        }
        // The new window shows this window's workspace and, when
        // private, uses this window's data store: the tab's page is at
        // home there and can move as it is.
        let Some(moved) = self.take_tab_for_move(index, true) else {
            return;
        };
        let mtm = self.mtm();
        let store =
            (self.ivars().mode == BrowsingMode::Private).then(|| self.ivars().data_store.clone());
        let controller = Self::new(self.ivars().mode, store, mtm);
        controller.start_in_workspace(&self.workspace_id());
        controller.build_window(mtm);
        OPEN_WINDOWS.with_borrow_mut(|windows| windows.push(controller.clone()));
        if self.ivars().mode == BrowsingMode::Standard {
            extensions::window_opened(&controller);
        }
        // At the drop point, or a step down and to the right of this
        // window, so that the new window does not hide it exactly.
        let top_left = top_left.or_else(|| {
            let frame = self.ivars().window.get()?.frame();
            Some(NSPoint::new(
                frame.origin.x + NEW_WINDOW_STEP,
                frame.origin.y + frame.size.height - NEW_WINDOW_STEP,
            ))
        });
        if let (Some(window), Some(top_left)) = (controller.ivars().window.get(), top_left) {
            window.setFrameTopLeftPoint(top_left);
        }
        controller.adopt_moved_tab(moved, None);
        self.after_tab_moved_away();
    }

    /// Moves the tab at `index` into `target`, another open window, at
    /// `dropped_before` (a place in its tab list) or at the end.
    pub(super) fn move_tab_to_window(
        &self,
        index: usize,
        target: &BrowserWindowController,
        dropped_before: Option<usize>,
    ) {
        let allowed = self.moving_tab(index).is_some_and(|tab| {
            tab_moves::may_move_to_window(tab, self.window_kind(), target.window_kind()).is_ok()
        });
        if !allowed || ptr::eq(self, target) {
            return;
        }
        let same_store = {
            let tabs = self.ivars().tabs.borrow();
            tabs.get(index)
                .is_some_and(|web_view| target.gives_tabs_the_store_of(web_view))
        };
        let Some(moved) = self.take_tab_for_move(index, same_store) else {
            return;
        };
        target.adopt_moved_tab(moved, dropped_before);
        self.after_tab_moved_away();
    }

    /// A dragged tab was let go at `screen_point`, outside this window.
    /// What is under the pointer decides (`tab_moves::drop_outcome`):
    /// another browser window takes the tab, the desktop or another app
    /// gives it a new window, anything else leaves it where it was.
    pub(super) fn tab_dropped_outside(&self, index: usize, screen_point: NSPoint) {
        let Some(tab) = self.moving_tab(index) else {
            return;
        };
        let mtm = self.mtm();
        let window_number =
            NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(screen_point, 0, mtm);
        let target = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| {
                    controller
                        .ivars()
                        .window
                        .get()
                        .is_some_and(|window| window.windowNumber() == window_number)
                })
                .cloned()
        });
        let spot = match &target {
            Some(target) => DropSpot::BrowserWindow(target.window_kind()),
            None if NSApplication::sharedApplication(mtm)
                .windowWithWindowNumber(window_number)
                .is_some() =>
            {
                DropSpot::OtherWongWindow
            }
            None => DropSpot::Outside,
        };
        match (
            tab_moves::drop_outcome(tab, self.window_kind(), spot),
            target,
        ) {
            (DropOutcome::MoveToWindow, Some(target)) => {
                let dropped_before = target.tab_list_position_at(screen_point);
                self.move_tab_to_window(index, &target, dropped_before);
            }
            (DropOutcome::NewWindow, _) => self.move_tab_to_new_window(index, Some(screen_point)),
            _ => {}
        }
    }

    /// Whether a new tab of the shown workspace would get the data store
    /// `web_view` has, so that the web view can live here.
    fn gives_tabs_the_store_of(&self, web_view: &WKWebView) -> bool {
        let own = self.data_store_for_container(&self.workspace_container(None));
        let theirs = unsafe { web_view.configuration().websiteDataStore() };
        ptr::eq(&*own, &*theirs)
    }

    /// What the tab shows, for `tab_moves::carry`.
    fn moving_page(&self, web_view: &WKWebView) -> MovingPage {
        let key = page_key(web_view);
        let ivars = self.ivars();
        let generated = ivars.reader_pages.borrow().original(key).is_some()
            || ivars.error_pages.borrow().original(key).is_some();
        let is_web_or_file = unsafe { web_view.URL() }
            .and_then(|url| url.scheme())
            .is_some_and(|scheme| matches!(scheme.to_string().as_str(), "http" | "https" | "file"));
        if self.is_asleep(web_view) {
            MovingPage::Asleep
        } else if generated || !is_web_or_file || Self::held_address(web_view).is_some() {
            MovingPage::OwnPage
        } else {
            MovingPage::Loaded
        }
    }

    /// Takes the tab at `index` out of this window for a move. The tab is
    /// not remembered as closed: it is still open, elsewhere.
    fn take_tab_for_move(&self, index: usize, same_data_store: bool) -> Option<MovedTab> {
        self.dismiss_tab_preview();
        let web_view = self.ivars().tabs.borrow().get(index).cloned()?;
        let carry = tab_moves::carry(self.moving_page(&web_view), same_data_store);
        let address = self.address_to_keep(&web_view);
        let custom_title = self.custom_title(&web_view);
        let icon = self
            .page_url(&web_view)
            .and_then(|url| url.host())
            .map(|host| host.to_string())
            .and_then(|host| {
                let icon = self.ivars().site_icons.borrow().get(&host).cloned()?;
                Some((host, icon))
            });
        let audio = self
            .ivars()
            .tab_audio
            .borrow_mut()
            .take(page_key(&web_view));
        self.ivars().tabs.borrow_mut().close(index)?;
        let carried = match carry {
            Carry::Page => {
                self.unwire_web_view(&web_view);
                Carried::Page(web_view, audio)
            }
            Carry::Address => {
                self.release_web_view(&web_view);
                Carried::Address {
                    address,
                    muted: audio.is_some_and(|state| state.is_muted()),
                }
            }
        };
        Some(MovedTab {
            carried,
            custom_title,
            icon,
        })
    }

    /// After a tab left: the window shows its next tab, or, when that
    /// was its last one, its next workspace with tabs, or closes.
    fn after_tab_moved_away(&self) {
        if self.ivars().tabs.borrow().is_empty() {
            self.after_last_tab_closed();
        } else {
            self.show_selected_tab();
        }
    }

    /// Takes a moved tab into this window's shown workspace, selects it
    /// and brings the window to the front.
    fn adopt_moved_tab(&self, moved: MovedTab, dropped_before: Option<usize>) {
        let (web_view, address) = match moved.carried {
            Carried::Page(web_view, audio) => {
                self.wire_web_view(&web_view);
                if let Some(audio) = audio {
                    self.ivars()
                        .tab_audio
                        .borrow_mut()
                        .put(page_key(&web_view), audio);
                }
                (web_view, None)
            }
            Carried::Address { address, muted } => {
                let address = address.unwrap_or_else(|| self.start_page_address().to_string());
                let web_view = self.make_tab(None);
                if muted {
                    // No frame has reported yet; each asks for the state
                    // when it does, so recording it is enough.
                    self.ivars()
                        .tab_audio
                        .borrow_mut()
                        .set_muted(page_key(&web_view), true);
                }
                (web_view, Some(address))
            }
        };
        if let Some((host, icon)) = moved.icon {
            self.ivars()
                .site_icons
                .borrow_mut()
                .entry(host)
                .or_insert(icon);
        }
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let index = tab_moves::landing_index(dropped_before, tabs.pinned_count(), tabs.len());
            tabs.insert_and_select(index, web_view.clone());
        }
        if !moved.custom_title.is_empty() {
            self.set_custom_title(&web_view, &moved.custom_title);
        }
        self.report_tab_opened(&web_view);
        self.show_selected_tab();
        if let Some(address) = address {
            self.load_in_selected_tab(&address);
        }
        if let Some(window) = self.ivars().window.get() {
            window.makeKeyAndOrderFront(None);
        }
    }

    /// Where in this window's tab list `screen_point` is, counted in
    /// tabs from the start of the list; `None` when the point is not on
    /// the list (the page, the toolbar), so a tab dropped there goes to
    /// the end.
    fn tab_list_position_at(&self, screen_point: NSPoint) -> Option<usize> {
        let ivars = self.ivars();
        let window = ivars.window.get()?;
        let point = window.convertPointFromScreen(screen_point);
        let (stack, area): (Retained<NSStackView>, Retained<NSView>) = match ivars.layout.get() {
            TabLayout::Sidebar => {
                let sidebar = ivars.sidebar.get()?;
                (
                    sidebar.stack.clone(),
                    Retained::into_super(sidebar.scroll.clone()),
                )
            }
            TabLayout::Top => {
                let strip = ivars.tab_strip.get()?;
                (
                    strip.stack.clone(),
                    Retained::into_super(strip.stack.clone()),
                )
            }
        };
        let in_area = area.convertPoint_fromView(point, None);
        if area.isHiddenOrHasHiddenAncestor() || !area.mouse_inRect(in_area, area.bounds()) {
            return None;
        }
        Some(tab_views::tab_position_at(
            &stack,
            stack.convertPoint_fromView(point, None),
            ivars.tabs.borrow().pinned_count(),
        ))
    }
}
