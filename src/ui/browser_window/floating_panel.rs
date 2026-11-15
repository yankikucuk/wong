//! Showing a panel in the window (decision 55, ADR 0034 step S6).
//!
//! The site information panel, the Boost editor, the workspace theme
//! panel and the downloads list are all built from `design::panel` and
//! shown the same way: inside the browser window, over a corner of the
//! page card, one at a time. They used to be two system popovers, a
//! titled utility window and a menu.
//!
//! A panel is part of the window's view tree, as the address palette is,
//! so its text fields and pop-up buttons work without a second key
//! window, and the system colour panel can be used while the theme panel
//! stays open. A see-through button under the panel covers the rest of
//! the window: a click anywhere else closes the panel, and so does Esc.
//!
//! Part of `BrowserWindowController`; see `mod.rs` for the class and its
//! Objective-C methods.

use std::cell::Cell;
use std::ptr;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{NSButton, NSEvent, NSEventMask};
use objc2_foundation::{MainThreadMarker, NSString};

use super::{BrowserWindowController, OPEN_WINDOWS, TabLayout};
use crate::ui::design::panel::Panel;
use crate::ui::design::space;

/// Space between a panel and the edges of the page card.
const CARD_INSET: f64 = space::MEDIUM;
const ESCAPE_KEY_CODE: u16 = 53;

thread_local! {
    static ESCAPE_MONITOR_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Which panel is open. A window shows one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    /// The site information panel (`site_panel`).
    Site,
    /// The Boost editor (`site_style_views`).
    Boost,
    /// The workspace theme panel (`theme_panel`).
    Theme,
    /// The downloads list (`downloads_panel`).
    Downloads,
    /// A connection's certificates (`certificate_panel`).
    Certificate,
}

impl PanelKind {
    /// Whether the panel is about the page in the shown tab, and so has
    /// to go when another tab is shown.
    fn belongs_to_the_page(self) -> bool {
        matches!(
            self,
            PanelKind::Site | PanelKind::Boost | PanelKind::Certificate
        )
    }
}

/// The corner of the page card a panel sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Corner {
    TopLeading,
    TopTrailing,
    BottomLeading,
}

/// The panel on screen.
pub struct OpenPanel {
    pub kind: PanelKind,
    pub panel: Panel,
    /// Covers the window under the panel; a click on it closes the panel.
    click_catcher: Retained<NSButton>,
}

impl BrowserWindowController {
    /// Shows `panel` as the window's one open panel, in the corner of the
    /// page card nearest to the control that opens its kind.
    pub(super) fn present_panel(&self, kind: PanelKind, panel: Panel) {
        self.dismiss_panel();
        let ivars = self.ivars();
        let (Some(layout), Some(card)) = (ivars.window_layout.get(), ivars.page_container.get())
        else {
            return;
        };
        let mtm = self.mtm();
        let root = &layout.root;
        let click_catcher = make_click_catcher(self, mtm);
        root.addSubview(&click_catcher);
        for constraint in super::page_card::fill(&click_catcher, root) {
            constraint.setActive(true);
        }
        let surface = panel.view();
        root.addSubview(surface);
        let corner = self.corner_for(kind);
        let vertical = match corner {
            Corner::TopLeading | Corner::TopTrailing => surface
                .topAnchor()
                .constraintEqualToAnchor_constant(&card.topAnchor(), CARD_INSET),
            Corner::BottomLeading => surface
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&card.bottomAnchor(), -CARD_INSET),
        };
        let horizontal = match corner {
            Corner::TopLeading | Corner::BottomLeading => surface
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&card.leadingAnchor(), CARD_INSET),
            Corner::TopTrailing => surface
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&card.trailingAnchor(), -CARD_INSET),
        };
        vertical.setActive(true);
        horizontal.setActive(true);
        install_escape_monitor();
        *ivars.open_panel.borrow_mut() = Some(OpenPanel {
            kind,
            panel,
            click_catcher,
        });
    }

    /// Where a panel of `kind` goes. With the sidebar, the controls that
    /// open panels are in it: the shield at its top, the downloads button
    /// at its bottom, so panels sit at the card's near edge. With tabs on
    /// top those controls are in the toolbar's far end.
    fn corner_for(&self, kind: PanelKind) -> Corner {
        match (self.ivars().layout.get(), kind) {
            (TabLayout::Top, _) => Corner::TopTrailing,
            (TabLayout::Sidebar, PanelKind::Downloads) => Corner::BottomLeading,
            (TabLayout::Sidebar, _) => Corner::TopLeading,
        }
    }

    /// Closes the open panel, if there is one. Editing in it ends first,
    /// so a text field in the panel hands its text on before it goes.
    pub(super) fn dismiss_panel(&self) {
        let Some(open) = self.ivars().open_panel.borrow_mut().take() else {
            return;
        };
        if let Some(window) = self.ivars().window.get() {
            let editing_in_panel = window
                .firstResponder()
                .and_then(|responder| responder.downcast::<objc2_app_kit::NSView>().ok())
                .is_some_and(|view| view.isDescendantOf(open.panel.view()));
            if editing_in_panel {
                window.makeFirstResponder(None);
            }
        }
        open.panel.view().removeFromSuperview();
        open.click_catcher.removeFromSuperview();
        match open.kind {
            PanelKind::Boost => *self.ivars().boost_site.borrow_mut() = None,
            PanelKind::Theme => self.theme_panel_closed(),
            PanelKind::Certificate => *self.ivars().shown_connection.borrow_mut() = None,
            PanelKind::Site | PanelKind::Downloads => {}
        }
    }

    /// Closes a panel that is about the shown page; called when another
    /// tab is shown.
    pub(super) fn dismiss_page_panel(&self) {
        if self
            .open_panel_kind()
            .is_some_and(PanelKind::belongs_to_the_page)
        {
            self.dismiss_panel();
        }
    }

    /// The kind of the open panel.
    pub(super) fn open_panel_kind(&self) -> Option<PanelKind> {
        self.ivars()
            .open_panel
            .borrow()
            .as_ref()
            .map(|open| open.kind)
    }

    /// Runs `refill` on the open panel when it is of `kind`: the panel is
    /// emptied and filled again where it stands.
    pub(super) fn refill_panel(&self, kind: PanelKind, refill: impl FnOnce(&Panel)) {
        let open = self.ivars().open_panel.borrow();
        if let Some(open) = open.as_ref().filter(|open| open.kind == kind) {
            open.panel.clear();
            refill(&open.panel);
        }
    }
}

/// A see-through button as large as the window's content; it sends
/// `dismissPanel:`.
fn make_click_catcher(
    target: &BrowserWindowController,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::new(),
            Some(target),
            Some(sel!(dismissPanel:)),
            mtm,
        )
    };
    button.setTransparent(true);
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    // Nothing to announce: the panel's own controls are what is there.
    objc2_app_kit::NSAccessibility::setAccessibilityElement(&*button, false);
    button
}

/// Installs, once, the key watcher that lets Esc close what is open in a
/// window: first its panel, then the library in the sidebar. Other keys,
/// and Esc with neither open, pass through unchanged.
pub(super) fn install_escape_monitor() {
    if ESCAPE_MONITOR_INSTALLED.get() {
        return;
    }
    ESCAPE_MONITOR_INSTALLED.set(true);
    let handler = RcBlock::new(|event: ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event for the duration of the call.
        let event_ref = unsafe { event.as_ref() };
        let Some(mtm) = MainThreadMarker::new() else {
            return event.as_ptr();
        };
        if event_ref.keyCode() != ESCAPE_KEY_CODE {
            return event.as_ptr();
        }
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
        match controller {
            Some(controller) if controller.open_panel_kind().is_some() => {
                controller.dismiss_panel();
                ptr::null_mut()
            }
            Some(controller) if controller.escape_closes_library() => {
                controller.toggle_library();
                ptr::null_mut()
            }
            _ => event.as_ptr(),
        }
    });
    let _token = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
    };
}
