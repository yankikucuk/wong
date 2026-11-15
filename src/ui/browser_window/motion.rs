//! Gentle motion (decision 43, item 7): one place for how long things
//! move and whether they may move at all.
//!
//! The tab list is rebuilt from the tab model on every change, so rows are
//! new views each time; sliding them from their old places would make
//! fresh views fly in from a corner. Instead, rows that were not in the
//! list before (a new tab, a folder's tabs when it opens) fade in, and the
//! compact sidebar keeps its slide. With the system's Reduce Motion
//! setting on, nothing animates.

use std::collections::HashSet;

use objc2::DefinedClass;
use objc2_app_kit::{NSAnimatablePropertyContainer, NSAnimationContext, NSView, NSWorkspace};

use super::tab_views::TabRow;
use super::{BrowserWindowController, page_key};

/// How long the sidebar slides in or out (seconds).
pub const SLIDE_DURATION: f64 = 0.2;
/// How long a new row takes to appear (seconds).
const APPEAR_DURATION: f64 = 0.18;

/// Whether things may move (the system's Reduce Motion is off).
pub fn allowed() -> bool {
    !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// `duration`, or no time at all with Reduce Motion on.
pub fn duration(duration: f64) -> f64 {
    if allowed() { duration } else { 0.0 }
}

impl BrowserWindowController {
    /// After the tab list in `root` was rebuilt: rows of tabs that were not
    /// listed last time fade in. Remembers what is listed now.
    pub(super) fn reveal_new_rows(&self, root: &NSView) {
        let rows = tab_rows(root);
        let tabs = self.ivars().tabs.borrow();
        let listed: HashSet<usize> = rows
            .iter()
            .filter_map(|row| tabs.get(row.ivars().tab_index).map(|tab| page_key(tab)))
            .collect();
        drop(tabs);
        let before = self.ivars().listed_rows.replace(listed.clone());
        // The first build of a window shows everything at once.
        if before.is_empty() || !allowed() {
            return;
        }
        let tabs = self.ivars().tabs.borrow();
        let fresh: Vec<_> = rows
            .into_iter()
            .filter(|row| {
                tabs.get(row.ivars().tab_index)
                    .is_some_and(|tab| !before.contains(&page_key(tab)))
            })
            .collect();
        drop(tabs);
        if fresh.is_empty() {
            return;
        }
        for row in &fresh {
            row.setAlphaValue(0.0);
        }
        let changes =
            block2::RcBlock::new(move |context: std::ptr::NonNull<NSAnimationContext>| {
                // SAFETY: AppKit passes the current animation context.
                unsafe { context.as_ref() }.setDuration(APPEAR_DURATION);
                for row in &fresh {
                    // SAFETY: a view's animator proxy answers the view's own
                    // methods (AppKit's documented pattern), so it may be used
                    // as an NSView for setting animatable properties.
                    let proxy: objc2::rc::Retained<NSView> =
                        unsafe { objc2::rc::Retained::cast_unchecked(row.animator()) };
                    proxy.setAlphaValue(1.0);
                }
            });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, None);
    }
}

/// Every tab row below `root`.
pub(super) fn tab_rows(root: &NSView) -> Vec<objc2::rc::Retained<TabRow>> {
    let mut rows = Vec::new();
    for child in root.subviews().iter() {
        match child.downcast::<TabRow>() {
            Ok(row) => rows.push(row),
            Err(view) => rows.extend(tab_rows(&view)),
        }
    }
    rows
}
