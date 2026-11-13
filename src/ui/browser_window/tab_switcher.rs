//! ⌃Tab: switching to recently used tabs (project decision 39), like Zen's
//! Ctrl+Tab panel.
//!
//! Each window remembers the order its tabs were last shown in. ⌃Tab opens
//! a small glass list of up to seven tabs, most recent first, with the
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
    NSColor, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSGlassEffectView,
    NSImageView, NSLayoutConstraint, NSLineBreakMode, NSStackView,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets};
use objc2_web_kit::WKWebView;

use super::{BrowserWindowController, OPEN_WINDOWS, page_key};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{radius, space, type_size};

/// Most tabs the list shows.
const MAXIMUM_ROWS: usize = 7;
const ROW_WIDTH: f64 = 380.0;
const ROW_HEIGHT: f64 = 32.0;
const TAB_KEY_CODE: u16 = 48;
const ESCAPE_KEY_CODE: u16 = 53;

thread_local! {
    static MONITOR_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// The open list: its view, the tabs it shows and which is highlighted.
pub struct TabSwitcher {
    overlay: Retained<NSView>,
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
                let highlighted = open.highlighted;
                highlight_row(&open.overlay, highlighted);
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
                let overlay = self.build_switcher(&tabs, &root);
                highlight_row(&overlay, highlighted);
                *switcher = Some(TabSwitcher {
                    overlay,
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

    fn build_switcher(&self, tabs: &[Retained<WKWebView>], root: &NSView) -> Retained<NSView> {
        let mtm = self.mtm();
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setSpacing(space::HAIRLINE);
        list.setEdgeInsets(NSEdgeInsets {
            top: space::SMALL,
            left: space::SMALL,
            bottom: space::SMALL,
            right: space::SMALL,
        });
        for tab in tabs {
            let host = unsafe { tab.URL() }
                .and_then(|url| url.host())
                .map(|host| host.to_string());
            let icon = host.as_deref().and_then(|host| self.site_icon(host));
            list.addArrangedSubview(&switcher_row(
                &self.display_title(tab),
                icon.as_deref(),
                mtm,
            ));
        }
        let glass = controls::glass_surface(radius::OVERLAY, mtm);
        // The glass sizes its content view to itself, so the padding comes
        // from a container around the list rather than the list's insets.
        let padded = NSView::new(mtm);
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        padded.addSubview(&list);
        for constraint in super::page_card::fill(&list, &padded) {
            constraint.setActive(true);
        }
        glass.setContentView(Some(&padded));
        glass.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(&glass);
        let constraints: [Retained<NSLayoutConstraint>; 2] = [
            glass
                .centerXAnchor()
                .constraintEqualToAnchor(&root.centerXAnchor()),
            glass
                .centerYAnchor()
                .constraintEqualToAnchor(&root.centerYAnchor()),
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        Retained::into_super(glass)
    }
}

/// One row: the site icon (if loaded) and the tab's name.
fn switcher_row(
    title: &str,
    icon: Option<&objc2_app_kit::NSImage>,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(space::SMALL);
    row.setEdgeInsets(NSEdgeInsets {
        top: space::SMALL,
        left: space::MEDIUM,
        bottom: space::SMALL,
        right: space::MEDIUM,
    });
    row.setWantsLayer(true);
    if let Some(layer) = row.layer() {
        layer.setCornerRadius(radius::CONTROL);
    }
    if let Some(icon) = icon {
        let image = NSImageView::imageViewWithImage(icon, mtm);
        image
            .widthAnchor()
            .constraintEqualToConstant(16.0)
            .setActive(true);
        image
            .heightAnchor()
            .constraintEqualToConstant(16.0)
            .setActive(true);
        row.addArrangedSubview(&image);
    }
    let label = controls::label(title, type_size::BODY, Weight::Regular, mtm);
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    row.addArrangedSubview(&label);
    row.widthAnchor()
        .constraintEqualToConstant(ROW_WIDTH)
        .setActive(true);
    row.heightAnchor()
        .constraintEqualToConstant(ROW_HEIGHT)
        .setActive(true);
    Retained::into_super(row)
}

/// Tints the row at `index` with the selection colour.
fn highlight_row(overlay: &NSView, index: usize) {
    let Some(glass) = overlay.downcast_ref::<NSGlassEffectView>() else {
        return;
    };
    let Some(list) = glass
        .contentView()
        .and_then(|padded| padded.subviews().firstObject())
        .and_then(|view| view.downcast::<NSStackView>().ok())
    else {
        return;
    };
    for (position, row) in list.arrangedSubviews().iter().enumerate() {
        if let Some(layer) = row.layer() {
            let color = if position == index {
                NSColor::selectedContentBackgroundColor()
            } else {
                NSColor::clearColor()
            };
            layer.setBackgroundColor(Some(&color.CGColor()));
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
