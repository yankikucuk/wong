//! Selecting several tabs, and dragging a tab onto the page to split
//! (project decision 39), like Zen.
//!
//! - ⌘-click adds a tab to the selection or takes it out; ⇧-click selects
//!   the range from the shown tab. The tabs' menu then acts on all of
//!   them: Split N Tabs (two to four), Close N Tabs, Move to Workspace. A
//!   plain click ends the selection.
//! - Dragging a tab from the list over the page shows a hint on the page's
//!   right half; dropping it there opens the tab beside the shown one in a
//!   split view (`split_view`).

use std::ptr;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSBox, NSBoxType, NSView};
use objc2_foundation::{NSPoint, NSSize};
use objc2_web_kit::WKWebView;

use super::split_view::MAXIMUM_PANES;
use super::{BrowserWindowController, page_key};
use crate::ui::design::{colors, radius};

impl BrowserWindowController {
    /// ⌘-click: the tab joins the selection or leaves it. The first
    /// ⌘-click also selects the shown tab, so two tabs are selected.
    pub(super) fn toggle_in_selection(&self, index: usize) {
        let Some(tab) = self.ivars().tabs.borrow().get(index).cloned() else {
            return;
        };
        let shown = self.selected_web_view();
        let mut selection = self.ivars().multi_selection.borrow_mut();
        if selection.is_empty()
            && let Some(shown) = shown.filter(|shown| !ptr::eq(&**shown, &*tab))
        {
            selection.push(page_key(&shown));
        }
        let key = page_key(&tab);
        if let Some(position) = selection.iter().position(|selected| *selected == key) {
            selection.remove(position);
        } else {
            selection.push(key);
        }
        drop(selection);
        self.schedule_refresh();
    }

    /// ⇧-click: selects every tab from the shown one to `index`.
    pub(super) fn extend_selection(&self, index: usize) {
        let tabs = self.ivars().tabs.borrow();
        let anchor = tabs.selected_index().unwrap_or(index);
        let (first, last) = (anchor.min(index), anchor.max(index));
        let keys: Vec<usize> = (first..=last)
            .filter_map(|position| tabs.get(position).map(|tab| page_key(tab)))
            .collect();
        drop(tabs);
        *self.ivars().multi_selection.borrow_mut() = keys;
        self.schedule_refresh();
    }

    pub(super) fn clear_multi_selection(&self) {
        let had_selection = !self.ivars().multi_selection.borrow().is_empty();
        self.ivars().multi_selection.borrow_mut().clear();
        if had_selection {
            self.schedule_refresh();
        }
    }

    /// Indices of the selected tabs, in tab order (empty with fewer than two).
    pub(super) fn multi_selected_indices(&self) -> Vec<usize> {
        let selection = self.ivars().multi_selection.borrow();
        let tabs = self.ivars().tabs.borrow();
        let indices: Vec<usize> = tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| selection.contains(&page_key(tab)))
            .map(|(index, _)| index)
            .collect();
        if indices.len() < 2 {
            Vec::new()
        } else {
            indices
        }
    }

    pub(super) fn is_multi_selected(&self, web_view: &WKWebView) -> bool {
        self.multi_selected_indices().len() > 1
            && self
                .ivars()
                .multi_selection
                .borrow()
                .contains(&page_key(web_view))
    }

    /// Split N Tabs: the first selected tab is shown with the others beside.
    pub(super) fn split_multi_selection(&self) {
        let indices = self.multi_selected_indices();
        if !(2..=MAXIMUM_PANES).contains(&indices.len()) {
            return;
        }
        let tabs: Vec<Retained<WKWebView>> = indices
            .iter()
            .filter_map(|index| self.ivars().tabs.borrow().get(*index).cloned())
            .collect();
        self.ivars().tabs.borrow_mut().select(indices[0]);
        *self.ivars().split_group.borrow_mut() = tabs;
        self.clear_multi_selection();
        self.show_selected_tab();
    }

    /// Close N Tabs.
    pub(super) fn close_multi_selection(&self) {
        let indices = self.multi_selected_indices();
        self.clear_multi_selection();
        let selected: Vec<Retained<WKWebView>> = {
            let tabs = self.ivars().tabs.borrow();
            indices
                .iter()
                .filter_map(|index| tabs.get(*index).cloned())
                .collect()
        };
        self.close_tabs_together(&selected);
    }

    /// Move to Workspace with several tabs selected.
    pub(super) fn move_multi_selection(&self, workspace: &str) {
        let indices = self.multi_selected_indices();
        self.clear_multi_selection();
        for index in indices.into_iter().rev() {
            self.move_tab_to_workspace(index, workspace);
        }
    }

    /// A tab is dragged; `point` is in window coordinates. Shows the split
    /// hint while it is over the page. Returns whether it is.
    pub(super) fn tab_drag_moved(&self, point: NSPoint) -> bool {
        // A dragged tab needs no preview of its neighbours.
        self.dismiss_tab_preview();
        let Some(container) = self.ivars().page_container.get() else {
            return false;
        };
        let local = container.convertPoint_fromView(point, None);
        let over_page = objc2_foundation::NSPointInRect(local, container.bounds());
        self.show_split_hint(over_page);
        over_page
    }

    pub(super) fn tab_drag_finished(&self) {
        self.show_split_hint(false);
    }

    /// The tab at `index` was dropped on the page: split it in.
    pub(super) fn split_dropped_tab(&self, index: usize) {
        self.open_in_split_view(index);
    }

    /// A dimmed, outlined right half of the page while a dropped tab
    /// would split.
    fn show_split_hint(&self, shown: bool) {
        let Some(container) = self.ivars().page_container.get() else {
            return;
        };
        let mut hint = self.ivars().split_hint.borrow_mut();
        match (shown, hint.is_some()) {
            (true, false) => {
                let view = split_hint_view(self.mtm());
                container.addSubview(&view);
                let half = container.bounds();
                view.setFrame(objc2_foundation::NSRect::new(
                    NSPoint::new(half.size.width / 2.0, 0.0),
                    NSSize::new(half.size.width / 2.0, half.size.height),
                ));
                *hint = Some(view);
            }
            (false, true) => {
                if let Some(view) = hint.take() {
                    view.removeFromSuperview();
                }
            }
            _ => {}
        }
    }
}

fn split_hint_view(mtm: objc2_foundation::MainThreadMarker) -> Retained<NSView> {
    let hint = NSBox::new(mtm);
    hint.setBoxType(NSBoxType::Custom);
    // Neutral, like every selection of the round: the scrim colour with
    // an outline in the secondary colour, which shows over light and
    // dark pages alike. The accent is kept for the pane that has the
    // keyboard once the tab is dropped.
    hint.setBorderWidth(colors::FOCUS_OUTLINE_WIDTH);
    hint.setBorderColor(&colors::TEXT_SECONDARY.color());
    hint.setCornerRadius(radius::CARD);
    hint.setFillColor(&colors::SCRIM.color());
    hint.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
    Retained::into_super(hint)
}
