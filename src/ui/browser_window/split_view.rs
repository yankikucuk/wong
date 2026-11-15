//! Split view (project decision 37, the second bigger feature): up to four
//! tabs shown side by side on the page card, like Zen's.
//!
//! A window has at most one split group: tabs of its shown workspace, in
//! the order they were added. While the selected tab belongs to the group,
//! every member is shown (two or three in a row, four in a 2×2 grid) with a
//! small gap between them; the selected one is the focused pane, outlined
//! in the accent colour, and the address field, reader and shield follow
//! it. Clicking in a pane selects its tab. Selecting a tab outside the
//! group shows that tab alone; selecting a member brings the group back.
//!
//! Each workspace keeps its own group while another is shown, and the
//! group is saved with the session (decision 38, as Zen does). It ends
//! when only one member is left or with View > Close Split View.

use std::cell::Cell;
use std::ptr;

use block2::RcBlock;
use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventMask, NSLayoutConstraint, NSView};
use objc2_web_kit::WKWebView;

use super::{BrowserWindowController, OPEN_WINDOWS};
use crate::ui::design::{colors, radius};

/// Most tabs in one split group.
pub const MAXIMUM_PANES: usize = 4;
/// Space between panes; the window background shows through it.
const GAP: f64 = crate::ui::design::space::TIGHT;

thread_local! {
    /// Whether the click monitor that focuses panes is installed (once per
    /// app, on the first split).
    static CLICK_MONITOR_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

impl BrowserWindowController {
    /// The web views to show: the split group when the selected tab is in
    /// it, otherwise just the selected tab.
    pub(super) fn shown_web_views(&self) -> Vec<Retained<WKWebView>> {
        let Some(selected) = self.selected_web_view() else {
            return Vec::new();
        };
        let group = self.split_members();
        if group.iter().any(|member| ptr::eq(&**member, &*selected)) {
            group
        } else {
            vec![selected]
        }
    }

    /// The group's members that are still tabs of this window.
    fn split_members(&self) -> Vec<Retained<WKWebView>> {
        let tabs = self.ivars().tabs.borrow();
        let members: Vec<Retained<WKWebView>> = self
            .ivars()
            .split_group
            .borrow()
            .iter()
            .filter(|member| tabs.iter().any(|tab| ptr::eq(&**tab, &***member)))
            .cloned()
            .collect();
        if members.len() < 2 {
            Vec::new()
        } else {
            members
        }
    }

    /// Whether `web_view` is in the split group being shown.
    pub(super) fn is_in_shown_split(&self, web_view: &WKWebView) -> bool {
        let shown = self.shown_web_views();
        shown.len() > 1 && shown.iter().any(|member| ptr::eq(&**member, web_view))
    }

    /// Whether the tab at `index` can join the selected tab's split view.
    pub(super) fn can_split_with(&self, index: usize) -> bool {
        let tabs = self.ivars().tabs.borrow();
        let (Some(tab), Some(selected)) = (tabs.get(index), tabs.selected()) else {
            return false;
        };
        if ptr::eq(&**tab, &**selected) {
            return false;
        }
        let shown = self.shown_web_views();
        shown.len() < MAXIMUM_PANES && !shown.iter().any(|member| ptr::eq(&**member, &**tab))
    }

    /// Tab menu > Open in Split View: shows the tab at `index` next to the
    /// selected tab (or adds it to the selected tab's group).
    pub(super) fn open_in_split_view(&self, index: usize) {
        if !self.can_split_with(index) {
            return;
        }
        let Some(tab) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let mut group = self.shown_web_views();
        group.push(tab);
        *self.ivars().split_group.borrow_mut() = group;
        install_click_monitor();
        self.show_selected_tab();
    }

    /// View > Close Split View: the selected tab is shown alone again.
    pub(super) fn close_split_view(&self) {
        self.ivars().split_group.borrow_mut().clear();
        self.show_selected_tab();
    }

    /// Drops a closed tab from the group. When it was on the card, the
    /// placed list is emptied so the next show places the rest again: the
    /// panes beside it were sized by constraints that went with it.
    pub(super) fn forget_in_split(&self, web_view: &WKWebView) {
        self.ivars()
            .split_group
            .borrow_mut()
            .retain(|member| !ptr::eq(&**member, web_view));
        let mut placed = self.ivars().placed_web_views.borrow_mut();
        if placed.iter().any(|view| ptr::eq(&**view, web_view)) {
            placed.clear();
        }
    }

    /// Puts `shown` into `container` unless exactly they are there already,
    /// then outlines the focused pane. Returns whether the web views were
    /// placed anew.
    pub(super) fn place_web_views(
        &self,
        container: &NSView,
        shown: &[Retained<WKWebView>],
        waiting_note: Option<&NSView>,
    ) -> bool {
        // Compared with what was placed last, not with what the container
        // holds now: closing a pane removes its web view and with it the
        // constraints the other panes were sized by, so a pane left alone
        // must be placed again.
        let unchanged = {
            let placed = self.ivars().placed_web_views.borrow();
            placed.len() == shown.len()
                && placed
                    .iter()
                    .zip(shown)
                    .all(|(placed, shown)| ptr::eq(&**placed, &**shown))
                && shown.iter().all(|web_view| {
                    unsafe { web_view.superview() }
                        .is_some_and(|parent| ptr::eq(&*parent, container))
                })
        };
        if !unchanged {
            for view in container.subviews().iter() {
                if view.downcast_ref::<WKWebView>().is_some() {
                    view.removeFromSuperview();
                }
            }
            for web_view in shown {
                match waiting_note {
                    Some(note) => container.addSubview_positioned_relativeTo(
                        web_view,
                        objc2_app_kit::NSWindowOrderingMode::Below,
                        Some(note),
                    ),
                    None => container.addSubview(web_view),
                }
            }
            for constraint in pane_constraints(container, shown) {
                constraint.setActive(true);
            }
            *self.ivars().placed_web_views.borrow_mut() = shown.to_vec();
        }
        if shown.len() > 1 {
            // Restored split views appear without "Open in Split View".
            install_click_monitor();
        }
        self.outline_focused_pane(shown);
        !unchanged
    }

    fn outline_focused_pane(&self, shown: &[Retained<WKWebView>]) {
        let selected = self.selected_web_view();
        let split = shown.len() > 1;
        for web_view in shown {
            web_view.setWantsLayer(true);
            let Some(layer) = web_view.layer() else {
                continue;
            };
            let focused = split
                && selected
                    .as_ref()
                    .is_some_and(|selected| ptr::eq(&**selected, &**web_view));
            // The pane that has the keyboard is outlined in the window's
            // accent (decision 55: the accent marks the keyboard focus),
            // never in the system's: the workspace's colour, a private
            // window's accent or the default one.
            layer.setBorderWidth(if focused {
                colors::FOCUS_OUTLINE_WIDTH
            } else {
                0.0
            });
            let outline = colors::resolved_for_view(&self.accent(), web_view);
            layer.setBorderColor(Some(&outline.CGColor()));
            layer.setCornerRadius(if split { radius::CARD } else { 0.0 });
            layer.setMasksToBounds(split);
        }
    }

    /// A click landed in this window at `point` (window coordinates): when
    /// it is in a split pane that is not the selected tab, select it.
    fn focus_pane_at(&self, point: objc2_foundation::NSPoint) {
        let shown = self.shown_web_views();
        if shown.len() < 2 {
            return;
        }
        let hit = shown.iter().find(|web_view| {
            let local = web_view.convertPoint_fromView(point, None);
            objc2_foundation::NSPointInRect(local, web_view.bounds())
        });
        let Some(hit) = hit else { return };
        let index = self
            .ivars()
            .tabs
            .borrow()
            .position(|tab| ptr::eq(&**tab, &**hit));
        let already_selected = self
            .selected_web_view()
            .is_some_and(|selected| ptr::eq(&*selected, &**hit));
        if let (Some(index), false) = (index, already_selected) {
            self.ivars().tabs.borrow_mut().select(index);
            self.show_selected_tab();
        }
    }
}

/// Constraints for two or three panes in a row, or four in a 2×2 grid,
/// filling `container` with [`GAP`] between them.
fn pane_constraints(
    container: &NSView,
    panes: &[Retained<WKWebView>],
) -> Vec<Retained<NSLayoutConstraint>> {
    let rows: Vec<&[Retained<WKWebView>]> = if panes.len() == MAXIMUM_PANES {
        panes.chunks(2).collect()
    } else {
        vec![panes]
    };
    let mut constraints = Vec::new();
    let row_count = rows.len();
    for (row_index, row) in rows.iter().enumerate() {
        for (column, pane) in row.iter().enumerate() {
            // Top: the container, or the pane above.
            constraints.push(match row_index {
                0 => pane
                    .topAnchor()
                    .constraintEqualToAnchor(&container.topAnchor()),
                _ => pane.topAnchor().constraintEqualToAnchor_constant(
                    &rows[row_index - 1][column].bottomAnchor(),
                    GAP,
                ),
            });
            if row_index + 1 == row_count {
                constraints.push(
                    pane.bottomAnchor()
                        .constraintEqualToAnchor(&container.bottomAnchor()),
                );
            }
            if row_index > 0 {
                constraints.push(
                    pane.heightAnchor()
                        .constraintEqualToAnchor(&rows[0][0].heightAnchor()),
                );
            }
            // Leading: the container, or the pane on the left.
            constraints.push(match column {
                0 => pane
                    .leadingAnchor()
                    .constraintEqualToAnchor(&container.leadingAnchor()),
                _ => pane
                    .leadingAnchor()
                    .constraintEqualToAnchor_constant(&row[column - 1].trailingAnchor(), GAP),
            });
            if column + 1 == row.len() {
                constraints.push(
                    pane.trailingAnchor()
                        .constraintEqualToAnchor(&container.trailingAnchor()),
                );
            }
            if column > 0 {
                constraints.push(
                    pane.widthAnchor()
                        .constraintEqualToAnchor(&row[0].widthAnchor()),
                );
            }
        }
    }
    constraints
}

/// Watches clicks in the app so a click in a split pane selects its tab.
/// The event itself is passed on unchanged.
fn install_click_monitor() {
    if CLICK_MONITOR_INSTALLED.get() {
        return;
    }
    CLICK_MONITOR_INSTALLED.set(true);
    let handler = RcBlock::new(|event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        // Local monitors run on the main thread; checked, not assumed.
        let Some(mtm) = objc2_foundation::MainThreadMarker::new() else {
            return event.as_ptr();
        };
        if let Some(window) = event_ref.window(mtm) {
            let point = event_ref.locationInWindow();
            let windows = OPEN_WINDOWS.with_borrow(|windows| windows.clone());
            for controller in windows {
                let is_this_window = controller
                    .ivars()
                    .window
                    .get()
                    .is_some_and(|own| ptr::eq(&**own, &*window));
                if is_this_window {
                    controller.focus_pane_at(point);
                }
            }
        }
        event.as_ptr()
    });
    // The monitor lives as long as the app; its token is not needed.
    let _token = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &handler)
    };
}
