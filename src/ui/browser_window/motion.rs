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
use objc2::rc::Retained;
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
        // Each row with the page key of the tab it shows.
        let keyed_rows: Vec<(Retained<TabRow>, usize)> = {
            let tabs = self.ivars().tabs.borrow();
            tab_rows(root)
                .into_iter()
                .filter_map(|row| {
                    let key = page_key(tabs.get(row.ivars().tab_index)?);
                    Some((row, key))
                })
                .collect()
        };
        let listed: HashSet<usize> = keyed_rows.iter().map(|(_, key)| *key).collect();
        let before = self.ivars().listed_rows.replace(listed);
        // The first build of a window shows everything at once.
        if before.is_empty() || !allowed() {
            return;
        }
        let fresh: Vec<Retained<TabRow>> = keyed_rows
            .into_iter()
            .filter(|(_, key)| !before.contains(key))
            .map(|(row, _)| row)
            .collect();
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
                    let proxy: Retained<NSView> =
                        unsafe { Retained::cast_unchecked(row.animator()) };
                    proxy.setAlphaValue(1.0);
                }
            });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, None);
    }
}

/// Every tab row below `root`.
pub(super) fn tab_rows(root: &NSView) -> Vec<Retained<TabRow>> {
    let mut rows = Vec::new();
    for child in root.subviews().iter() {
        match child.downcast::<TabRow>() {
            Ok(row) => rows.push(row),
            Err(view) => rows.extend(tab_rows(&view)),
        }
    }
    rows
}
