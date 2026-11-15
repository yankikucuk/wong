//! ⌃Tab: switching to recently used tabs (project decision 39), like Zen's
//! Ctrl+Tab panel.
//!
//! Each window remembers the order its tabs were last shown in. ⌃Tab opens
//! a small list of up to seven tabs on one of the round's floating
//! surfaces (decision 55, ADR 0034), most recent first, with the
//! previous tab highlighted; more Tab presses (⇧ to go back) move the
//! highlight while ⌃ is held, and letting go of ⌃ shows the highlighted
//! tab. Esc closes the list without switching.
//!
//! The keys are watched with an app-wide local event monitor, because a
//! page's web view would otherwise receive ⌃Tab and the release of ⌃.

use std::cell::Cell;
use std::ptr;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType,
    NSImageView, NSLayoutConstraint, NSLineBreakMode, NSStackView, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSSize};
use objc2_web_kit::WKWebView;

use super::{BrowserWindowController, OPEN_WINDOWS, page_key};
use crate::ui::design::colors;
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::surface::FloatingSurface;
use crate::ui::design::{radius, space, type_size};

/// Most tabs the list shows.
const MAXIMUM_ROWS: usize = 7;
const ROW_WIDTH: f64 = 380.0;
/// As high as a row of the address palette, the same family of list.
const ROW_HEIGHT: f64 = 38.0;
/// A row's distance from the surface's edge, as in the address palette.
const ROW_MARGIN: f64 = space::TIGHT;
const TAB_KEY_CODE: u16 = 48;
const ESCAPE_KEY_CODE: u16 = 53;

thread_local! {
    static MONITOR_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// The open list: its view, its rows, the tabs it shows and which is
/// highlighted.
pub struct TabSwitcher {
    overlay: Retained<NSView>,
    rows: Vec<Retained<NSBox>>,
    tabs: Vec<Retained<WKWebView>>,
    highlighted: usize,
}

impl BrowserWindowController {
    /// ⌃Tab in tab order: the next (or previous) tab, without the list.
    pub(super) fn step_in_tab_order(&self, backwards: bool) {
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            if backwards {
                tabs.select_previous();
            } else {
                tabs.select_next();
            }
        }
        self.show_selected_tab();
    }

    /// Moves `web_view` to the front of the recently-used order.
    pub(super) fn note_tab_shown(&self, web_view: &WKWebView) {
        let key = page_key(web_view);
        let previous = self.ivars().recent_tabs.borrow().first().copied();
        if let Some(previous) = previous.filter(|previous| *previous != key) {
            // The tab that was in front was just left (for tab sleeping).
            self.stamp_left(previous);
        }
        let mut order = self.ivars().recent_tabs.borrow_mut();
        order.retain(|existing| *existing != key);
        order.insert(0, key);
    }

    /// Open tabs, most recently shown first (tabs never shown come last,
    /// in tab order).
    fn tabs_by_recent_use(&self) -> Vec<Retained<WKWebView>> {
        let order = self.ivars().recent_tabs.borrow();
        let mut tabs: Vec<Retained<WKWebView>> =
            self.ivars().tabs.borrow().iter().cloned().collect();
        tabs.sort_by_key(|tab| {
            order
                .iter()
                .position(|key| *key == page_key(tab))
                .unwrap_or(usize::MAX)
        });
        tabs
    }

    /// ⌃Tab (or ⌃⇧Tab): opens the list, or moves its highlight.
    fn step_tab_switcher(&self, backwards: bool) {
        let mut switcher = self.ivars().tab_switcher.borrow_mut();
        match switcher.as_mut() {
            Some(open) => {
                let count = open.tabs.len();
                open.highlighted = if backwards {
                    (open.highlighted + count - 1) % count
                } else {
                    (open.highlighted + 1) % count
                };
                highlight_row(&open.rows, open.highlighted);
            }
            None => {
                let tabs: Vec<Retained<WKWebView>> = self
                    .tabs_by_recent_use()
                    .into_iter()
                    .take(MAXIMUM_ROWS)
                    .collect();
                if tabs.len() < 2 {
                    return;
                }
                let highlighted = if backwards { tabs.len() - 1 } else { 1 };
                let Some(root) = self
                    .ivars()
                    .window_layout
                    .get()
                    .map(|layout| layout.root.clone())
                else {
                    return;
                };
                let (overlay, rows) = self.build_switcher(&tabs, &root);
                highlight_row(&rows, highlighted);
                *switcher = Some(TabSwitcher {
                    overlay,
                    rows,
                    tabs,
                    highlighted,
                });
            }
        }
    }

    /// Closes the list; shows the highlighted tab when `switch`.
    fn close_tab_switcher(&self, switch: bool) {
        let Some(switcher) = self.ivars().tab_switcher.borrow_mut().take() else {
            return;
        };
        switcher.overlay.removeFromSuperview();
        if !switch {
            return;
        }
        let target = &switcher.tabs[switcher.highlighted];
        let index = self
            .ivars()
            .tabs
            .borrow()
            .position(|tab| ptr::eq(&**tab, &**target));
        if let Some(index) = index {
            self.ivars().tabs.borrow_mut().select(index);
            self.show_selected_tab();
        }
    }

    fn is_tab_switcher_open(&self) -> bool {
        self.ivars().tab_switcher.borrow().is_some()
    }

    /// Builds the list in the middle of `root`: the surface and its rows.
    fn build_switcher(
        &self,
        tabs: &[Retained<WKWebView>],
        root: &NSView,
    ) -> (Retained<NSView>, Vec<Retained<NSBox>>) {
        let mtm = self.mtm();
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setSpacing(space::HAIRLINE);
        list.setEdgeInsets(NSEdgeInsets {
            top: ROW_MARGIN,
            left: ROW_MARGIN,
            bottom: ROW_MARGIN,
            right: ROW_MARGIN,
        });
        let mut rows = Vec::new();
        for tab in tabs {
            // `page_url` also knows a sleeping tab's address.
            let host = self
                .page_url(tab)
                .and_then(|url| url.host())
                .map(|host| host.to_string());
            let icon = host.as_deref().and_then(|host| self.site_icon(host));
            let row = switcher_row(&self.display_title(tab), icon.as_ref(), mtm);
            list.addArrangedSubview(&row);
            rows.push(row);
        }
        let surface = FloatingSurface::new(self.surfaces().floating, true, mtm);
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        surface.addSubview(&list);
        for constraint in super::page_card::fill(&list, &surface) {
            constraint.setActive(true);
        }
        root.addSubview(&surface);
        let constraints: [Retained<NSLayoutConstraint>; 2] = [
            surface
                .centerXAnchor()
                .constraintEqualToAnchor(&root.centerXAnchor()),
            surface
                .centerYAnchor()
                .constraintEqualToAnchor(&root.centerYAnchor()),
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        (Retained::into_super(surface), rows)
    }
}

/// One row: the site's icon (or the neutral placeholder, so titles line
/// up) and the tab's name.
fn switcher_row(
    title: &str,
    icon: Option<&Retained<objc2_app_kit::NSImage>>,
    mtm: MainThreadMarker,
) -> Retained<NSBox> {
    let content = NSStackView::new(mtm);
    content.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    content.setSpacing(space::SMALL);
    content.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: space::MEDIUM,
        bottom: 0.0,
        right: space::MEDIUM,
    });
    let image = NSImageView::imageViewWithImage(&super::tab_views::row_icon(icon), mtm);
    for constraint in [
        image
            .widthAnchor()
            .constraintEqualToConstant(super::tab_views::SITE_ICON_SIZE),
        image
            .heightAnchor()
            .constraintEqualToConstant(super::tab_views::SITE_ICON_SIZE),
    ] {
        constraint.setActive(true);
    }
    content.addArrangedSubview(&image);
    let label = controls::label(title, type_size::BODY, Weight::Regular, mtm);
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    content.addArrangedSubview(&label);

    // A box, not a layer: its colours are tokens that follow the
    // appearance by themselves.
    let row = NSBox::new(mtm);
    row.setBoxType(NSBoxType::Custom);
    row.setTitlePosition(NSTitlePosition::NoTitle);
    row.setContentViewMargins(NSSize::new(0.0, 0.0));
    row.setCornerRadius(radius::ROW);
    row.setBorderColor(&colors::HAIRLINE.color());
    row.setContentView(Some(&content));
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        row.widthAnchor().constraintEqualToConstant(ROW_WIDTH),
        row.heightAnchor().constraintEqualToConstant(ROW_HEIGHT),
    ] {
        constraint.setActive(true);
    }
    row
}

/// Shows the row at `index` as the highlighted one: the selected-row fill
/// with a hairline, as in the address palette (decision 55: a selection
/// is a neutral fill, not the system's blue).
fn highlight_row(rows: &[Retained<NSBox>], index: usize) {
    for (position, row) in rows.iter().enumerate() {
        if position == index {
            row.setFillColor(&colors::SELECTED_ROW.color());
            row.setBorderWidth(colors::HAIRLINE_WIDTH);
        } else {
            row.setFillColor(&NSColor::clearColor());
            row.setBorderWidth(0.0);
        }
    }
}

/// Installs the key watcher once: ⌃Tab / ⌃⇧Tab step, releasing ⌃ switches,
/// Esc cancels. Events it handles are not passed on.
pub fn install_monitor() {
    if MONITOR_INSTALLED.get() {
        return;
    }
    MONITOR_INSTALLED.set(true);
    let handler = RcBlock::new(|event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        let Some(mtm) = MainThreadMarker::new() else {
            return event.as_ptr();
        };
        let Some(window) = event_ref.window(mtm) else {
            return event.as_ptr();
        };
        let controller = OPEN_WINDOWS.with_borrow(|windows| {
            windows
                .iter()
                .find(|controller| {
                    controller
                        .ivars()
                        .window
                        .get()
                        .is_some_and(|own| ptr::eq(&**own, &*window))
                })
                .cloned()
        });
        let Some(controller) = controller else {
            return event.as_ptr();
        };
        let flags = event_ref.modifierFlags();
        let control = flags.contains(NSEventModifierFlags::Control);
        match event_ref.r#type() {
            NSEventType::KeyDown if control && event_ref.keyCode() == TAB_KEY_CODE => {
                let backwards = flags.contains(NSEventModifierFlags::Shift);
                if crate::services::settings::control_tab_in_tab_order() {
                    // Tab order (Settings > Tabs, decision 50): like ⇧⌘] / ⇧⌘[.
                    controller.step_in_tab_order(backwards);
                } else {
                    controller.step_tab_switcher(backwards);
                }
                std::ptr::null_mut()
            }
            NSEventType::KeyDown
                if controller.is_tab_switcher_open() && event_ref.keyCode() == ESCAPE_KEY_CODE =>
            {
                controller.close_tab_switcher(false);
                std::ptr::null_mut()
            }
            NSEventType::FlagsChanged if !control && controller.is_tab_switcher_open() => {
                controller.close_tab_switcher(true);
                event.as_ptr()
            }
            _ => event.as_ptr(),
        }
    });
    let _token = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::KeyDown | NSEventMask::FlagsChanged,
            &handler,
        )
    };
}
