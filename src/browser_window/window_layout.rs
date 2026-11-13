//! The window's content view: one material background with the sidebar and
//! the page card on it (project decision 36).
//!
//! This replaces an `NSSplitViewController`, which keeps its content pane
//! below the title bar even when the window has no toolbar, so the card
//! could not reach the top of the window in the sidebar layout, and which
//! gives the sidebar its own separate material.
//!
//! - The background (sidebar material) fills the window; the sidebar view is
//!   transparent and sits on it, so sidebar and margins are one surface.
//! - The sidebar has a width the user can drag (a thin handle on its right
//!   edge), remembered in the settings.
//! - The card sits beside the sidebar, or a margin from the left edge when
//!   the sidebar is hidden or the tabs are on top. With tabs on top it
//!   starts under the toolbar and tab strip; otherwise a margin below the
//!   window's top edge.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSCursor, NSEvent, NSLayoutConstraint, NSResponder, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::{MainThreadMarker, NSRect};

use super::page_card::fill;
use crate::settings::{self, TabLayout};

/// Space between the card and the window edges.
const MARGIN: f64 = 8.0;
/// Space above the card under the top-tabs strip, which already separates
/// the card from the toolbar.
const MARGIN_UNDER_TAB_STRIP: f64 = 2.0;
/// Next to the sidebar half a margin is enough: the sidebar has its own
/// inner padding.
const MARGIN_BESIDE_SIDEBAR: f64 = 4.0;
pub const SIDEBAR_MINIMUM_WIDTH: f64 = 240.0;
pub const SIDEBAR_MAXIMUM_WIDTH: f64 = 400.0;
const SIDEBAR_DEFAULT_WIDTH: f64 = 260.0;
/// Width of the invisible drag area on the sidebar's right edge.
const HANDLE_WIDTH: f64 = 6.0;

pub struct WindowLayout {
    /// The window's content view.
    pub root: Retained<NSView>,
    sidebar: Retained<NSView>,
    handle: Retained<SidebarResizeHandle>,
    card_top_from_window_edge: Retained<NSLayoutConstraint>,
    card_top_below_toolbar: Retained<NSLayoutConstraint>,
    card_leading_beside_sidebar: Retained<NSLayoutConstraint>,
    card_leading_from_edge: Retained<NSLayoutConstraint>,
}

impl WindowLayout {
    pub fn new(sidebar: &NSView, card: &NSView, mtm: MainThreadMarker) -> WindowLayout {
        let root = NSView::new(mtm);
        let background = make_background(mtm);
        sidebar.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(&background);
        root.addSubview(sidebar);
        root.addSubview(card);

        let width = settings::sidebar_width()
            .unwrap_or(SIDEBAR_DEFAULT_WIDTH)
            .clamp(SIDEBAR_MINIMUM_WIDTH, SIDEBAR_MAXIMUM_WIDTH);
        let sidebar_width = sidebar.widthAnchor().constraintEqualToConstant(width);
        let handle = SidebarResizeHandle::new(sidebar_width.clone(), mtm);
        root.addSubview(&handle);

        let card_top_from_window_edge = card
            .topAnchor()
            .constraintEqualToAnchor_constant(&root.topAnchor(), MARGIN);
        let card_top_below_toolbar = card.topAnchor().constraintEqualToAnchor_constant(
            &root.safeAreaLayoutGuide().topAnchor(),
            MARGIN_UNDER_TAB_STRIP,
        );
        let card_leading_beside_sidebar = card
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), MARGIN_BESIDE_SIDEBAR);
        let card_leading_from_edge = card
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), MARGIN);

        let mut constraints = vec![
            sidebar_width,
            sidebar
                .topAnchor()
                .constraintEqualToAnchor(&root.topAnchor()),
            sidebar
                .bottomAnchor()
                .constraintEqualToAnchor(&root.bottomAnchor()),
            sidebar
                .leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            handle
                .centerXAnchor()
                .constraintEqualToAnchor(&sidebar.trailingAnchor()),
            handle.widthAnchor().constraintEqualToConstant(HANDLE_WIDTH),
            handle
                .topAnchor()
                .constraintEqualToAnchor(&root.topAnchor()),
            handle
                .bottomAnchor()
                .constraintEqualToAnchor(&root.bottomAnchor()),
            card.trailingAnchor()
                .constraintEqualToAnchor_constant(&root.trailingAnchor(), -MARGIN),
            card.bottomAnchor()
                .constraintEqualToAnchor_constant(&root.bottomAnchor(), -MARGIN),
            card_top_from_window_edge.clone(),
            card_leading_beside_sidebar.clone(),
        ];
        constraints.extend(fill(&background, &root));
        for constraint in constraints {
            constraint.setActive(true);
        }

        WindowLayout {
            root,
            sidebar: sidebar.retain(),
            handle,
            card_top_from_window_edge,
            card_top_below_toolbar,
            card_leading_beside_sidebar,
            card_leading_from_edge,
        }
    }

    /// Shows or hides the sidebar and places the card for `layout`.
    /// `sidebar_shown` only matters in the sidebar layout.
    pub fn apply(&self, layout: TabLayout, sidebar_shown: bool) {
        let shows_sidebar = layout == TabLayout::Sidebar && sidebar_shown;
        self.sidebar.setHidden(!shows_sidebar);
        self.handle.setHidden(!shows_sidebar);

        // Without a toolbar (sidebar layout) the card starts near the top
        // edge, unless the sidebar is hidden: then the window buttons need
        // the title bar's height above the card.
        let below_toolbar = layout == TabLayout::Top || !shows_sidebar;
        switch(
            &self.card_top_below_toolbar,
            &self.card_top_from_window_edge,
            below_toolbar,
        );
        switch(
            &self.card_leading_beside_sidebar,
            &self.card_leading_from_edge,
            shows_sidebar,
        );
    }
}

/// Activates `first` and deactivates `second` when `use_first`, and the
/// other way round, deactivating before activating so the two never
/// conflict.
fn switch(first: &NSLayoutConstraint, second: &NSLayoutConstraint, use_first: bool) {
    let (on, off) = if use_first {
        (first, second)
    } else {
        (second, first)
    };
    off.setActive(false);
    on.setActive(true);
}

/// The sidebar material behind the whole window.
fn make_background(mtm: MainThreadMarker) -> Retained<NSVisualEffectView> {
    let background = NSVisualEffectView::new(mtm);
    background.setMaterial(NSVisualEffectMaterial::Sidebar);
    background.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    background.setState(NSVisualEffectState::FollowsWindowActiveState);
    background.setTranslatesAutoresizingMaskIntoConstraints(false);
    background
}

/// State of a drag on the resize handle.
pub struct HandleIvars {
    width: Retained<NSLayoutConstraint>,
    /// Pointer x and sidebar width when the drag started.
    drag_start: Cell<Option<(f64, f64)>>,
}

define_class!(
    /// The invisible strip on the sidebar's right edge: shows the resize
    /// cursor and changes the sidebar width while dragged.
    // SAFETY: NSView has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongSidebarResizeHandle"]
    #[ivars = HandleIvars]
    pub struct SidebarResizeHandle;

    impl SidebarResizeHandle {
        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::columnResizeCursor());
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let start = (event.locationInWindow().x, self.ivars().width.constant());
            self.ivars().drag_start.set(Some(start));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let Some((start_x, start_width)) = self.ivars().drag_start.get() else {
                return;
            };
            let width = (start_width + event.locationInWindow().x - start_x)
                .clamp(SIDEBAR_MINIMUM_WIDTH, SIDEBAR_MAXIMUM_WIDTH);
            self.ivars().width.setConstant(width);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            if self.ivars().drag_start.take().is_some() {
                settings::set_sidebar_width(self.ivars().width.constant());
            }
        }
    }
);

impl SidebarResizeHandle {
    fn new(width: Retained<NSLayoutConstraint>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(HandleIvars {
            width,
            drag_start: Cell::new(None),
        });
        let handle: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        handle.setTranslatesAutoresizingMaskIntoConstraints(false);
        handle
    }
}
