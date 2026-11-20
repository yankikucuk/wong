//! The window's content view: one opaque ground with the sidebar and the
//! page card on it (project decision 36; opaque since decision 55).
//!
//! This replaces an `NSSplitViewController`, which keeps its content pane
//! below the title bar even when the window has no toolbar, so the card
//! could not reach the top of the window in the sidebar layout, and which
//! gives the sidebar its own separate material.
//!
//! - The ground (the window colour token, `design::colors::WINDOW`) fills
//!   the window; the sidebar view is transparent and sits on it, so sidebar
//!   and margins are one surface. A workspace's colour or theme is drawn
//!   over the ground as a see-through gradient (`WorkspaceTint`).
//! - The sidebar has a width the user can drag (a thin handle on its right
//!   edge), remembered in the settings.
//! - With tabs on top the sidebar is not shown and the card starts under the
//!   toolbar and tab strip.
//!
//! Compact mode (View > Show or Hide Sidebar in the sidebar layout, like
//! Zen's): the sidebar and the window buttons hide and the card fills the
//! window. Moving the pointer to the window's left edge slides the sidebar
//! in as a floating panel over the card; leaving the panel slides it out.
//! The window controller decides when (it also keeps the panel open while
//! the address field is being edited); this module does the moving.

use std::cell::Cell;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, Sel};
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAppearanceCustomization, NSBox, NSBoxType,
    NSColor, NSCursor, NSEvent, NSLayoutConstraint, NSResponder, NSTitlePosition, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSWindow, NSWindowButton,
};
use objc2_foundation::{MainThreadMarker, NSRect, NSSize};

use crate::services::settings::{self, TabLayout};
use crate::ui::design::constraints::fill;
use crate::ui::design::corners::ConcentricView;
use crate::ui::design::{colors, radius, space};

/// Space between the card and the window edges.
const MARGIN: f64 = space::SMALL;
/// Space above the card under the top-tabs strip, which already separates
/// the card from the toolbar.
const MARGIN_UNDER_TAB_STRIP: f64 = space::HAIRLINE;
/// Next to the sidebar half a margin is enough: the sidebar has its own
/// inner padding.
const MARGIN_BESIDE_SIDEBAR: f64 = space::EXTRA_SMALL;
/// The narrowest the user can drag the sidebar.
const SIDEBAR_MINIMUM_WIDTH: f64 = 180.0;
/// The widest the user can drag the sidebar.
const SIDEBAR_MAXIMUM_WIDTH: f64 = 420.0;
/// The sidebar's width until the user drags it.
const SIDEBAR_DEFAULT_WIDTH: f64 = 248.0;
/// The icon rail (decision 50): wide enough for the window's three buttons
/// at its top, with tab icons below.
const RAIL_WIDTH: f64 = 76.0;
/// How far the floating sidebar's shadow spreads: less than a panel's,
/// because the sidebar stands at the window's edge.
const FLOATING_SHADOW_RADIUS: f64 = space::MEDIUM;
/// How far the floating sidebar's shadow falls below it.
const FLOATING_SHADOW_DROP: f64 = space::HAIRLINE;
/// Width of the invisible drag area on the sidebar's right edge.
const HANDLE_WIDTH: f64 = 6.0;
/// Width of the invisible strip on the left edge that reveals the sidebar
/// in compact mode.
const REVEAL_EDGE_WIDTH: f64 = 8.0;
/// Corner radius of the floating sidebar panel, matching the card.
const PANEL_CORNER_RADIUS: f64 = radius::CARD;

/// Where the sidebar is in the sidebar layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SidebarState {
    /// Beside the card (the usual sidebar layout).
    Docked,
    /// Compact mode, sidebar out of sight.
    Hidden,
    /// Compact mode, sidebar slid in over the card.
    Floating,
}

/// The window's content view and the constraints that place the sidebar
/// and the page card in each layout and mode.
pub struct WindowLayout {
    /// The window's content view.
    pub root: Retained<NSView>,
    /// The shown workspace's colour over the background (decision 39).
    tint: Retained<WorkspaceTint>,
    sidebar: Retained<NSView>,
    /// Background of the floating panel; hidden while docked, where the
    /// window's ground shows through the sidebar.
    panel: Retained<NSBox>,
    handle: Retained<SidebarResizeHandle>,
    reveal_edge: Retained<HoverArea>,
    sidebar_width: Retained<NSLayoutConstraint>,
    sidebar_leading: Retained<NSLayoutConstraint>,
    sidebar_top: Retained<NSLayoutConstraint>,
    sidebar_bottom: Retained<NSLayoutConstraint>,
    card_top_from_window_edge: Retained<NSLayoutConstraint>,
    card_top_below_toolbar: Retained<NSLayoutConstraint>,
    card_leading_beside_sidebar: Retained<NSLayoutConstraint>,
    card_leading_from_edge: Retained<NSLayoutConstraint>,
    card_trailing: Retained<NSLayoutConstraint>,
    card_bottom: Retained<NSLayoutConstraint>,
    /// The card (its frame view), to drop its rounding in focus mode.
    card: Retained<NSView>,
    /// Shared with the slide-out animation, which checks it when it ends.
    state: Rc<Cell<SidebarState>>,
    /// Whether the docked sidebar is the icon rail (`set_rail`), whose
    /// width is fixed: the resize handle stays hidden while it is.
    rail: Cell<bool>,
}

impl WindowLayout {
    /// `controller` receives `revealCompactSidebar:` when the pointer
    /// reaches the left edge in compact mode and `compactSidebarExited:`
    /// when it leaves the sidebar.
    pub fn new(
        sidebar: &NSView,
        card: &NSView,
        controller: &AnyObject,
        ground: colors::Token,
        mtm: MainThreadMarker,
    ) -> WindowLayout {
        let root = NSView::new(mtm);
        let background = make_background(ground, mtm);
        sidebar.setTranslatesAutoresizingMaskIntoConstraints(false);
        sidebar.setWantsLayer(true);
        let panel = make_panel(ground, mtm);
        let sidebar_hover = HoverArea::new(
            controller,
            objc2::sel!(compactSidebarEntered:),
            objc2::sel!(compactSidebarExited:),
            mtm,
        );
        // Behind everything in the sidebar: the panel background, and the
        // area that reports the pointer leaving the sidebar.
        sidebar.addSubview_positioned_relativeTo(
            &panel,
            objc2_app_kit::NSWindowOrderingMode::Below,
            None,
        );
        sidebar.addSubview_positioned_relativeTo(
            &sidebar_hover,
            objc2_app_kit::NSWindowOrderingMode::Below,
            None,
        );

        let reveal_edge = HoverArea::new(
            controller,
            objc2::sel!(revealCompactSidebar:),
            objc2::sel!(compactEdgeExited:),
            mtm,
        );
        reveal_edge.setHidden(true);

        let sidebar_width = sidebar
            .widthAnchor()
            .constraintEqualToConstant(chosen_sidebar_width());
        let handle = SidebarResizeHandle::new(sidebar_width.clone(), mtm);

        // Back to front: background, card, sidebar (it floats over the card
        // in compact mode), resize handle, reveal edge.
        let tint = WorkspaceTint::new(mtm);
        root.addSubview(&background);
        root.addSubview(&tint);
        root.addSubview(card);
        root.addSubview(sidebar);
        root.addSubview(&handle);
        root.addSubview(&reveal_edge);

        let sidebar_leading = sidebar
            .leadingAnchor()
            .constraintEqualToAnchor(&root.leadingAnchor());
        let sidebar_top = sidebar
            .topAnchor()
            .constraintEqualToAnchor(&root.topAnchor());
        let sidebar_bottom = sidebar
            .bottomAnchor()
            .constraintEqualToAnchor(&root.bottomAnchor());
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

        let card_trailing = card
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -MARGIN);
        let card_bottom = card
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&root.bottomAnchor(), -MARGIN);
        let mut constraints = vec![
            sidebar_width.clone(),
            sidebar_leading.clone(),
            sidebar_top.clone(),
            sidebar_bottom.clone(),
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
            reveal_edge
                .leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            reveal_edge
                .widthAnchor()
                .constraintEqualToConstant(REVEAL_EDGE_WIDTH),
            reveal_edge
                .topAnchor()
                .constraintEqualToAnchor(&root.topAnchor()),
            reveal_edge
                .bottomAnchor()
                .constraintEqualToAnchor(&root.bottomAnchor()),
            card_trailing.clone(),
            card_bottom.clone(),
            card_top_from_window_edge.clone(),
            card_leading_beside_sidebar.clone(),
        ];
        constraints.extend(fill(&background, &root));
        constraints.extend(fill(&tint, &root));
        constraints.extend(fill(&panel, sidebar));
        constraints.extend(fill(&sidebar_hover, sidebar));
        for constraint in constraints {
            constraint.setActive(true);
        }

        WindowLayout {
            root,
            tint,
            sidebar: sidebar.retain(),
            panel,
            handle,
            reveal_edge,
            sidebar_width,
            sidebar_leading,
            sidebar_top,
            sidebar_bottom,
            card_top_from_window_edge,
            card_top_below_toolbar,
            card_leading_beside_sidebar,
            card_leading_from_edge,
            card_trailing,
            card_bottom,
            card: card.retain(),
            state: Rc::new(Cell::new(SidebarState::Docked)),
            rail: Cell::new(false),
        }
    }

    /// Tints the window background with `tint` (the shown workspace's
    /// colour or theme), or removes the tint.
    pub fn set_tint(&self, tint: Option<Tint>) {
        let changed = {
            let current = self.tint.ivars().tint.borrow();
            current.as_ref().map(|tint| &tint.key) != tint.as_ref().map(|tint| &tint.key)
        };
        if changed {
            *self.tint.ivars().tint.borrow_mut() = tint;
            self.tint.setNeedsDisplay(true);
        }
    }

    /// Focus mode (decision 43): the card runs to the window's edges with
    /// square corners, so only the page is left; off restores the margins
    /// and rounding. The window's own corners still round the page.
    pub fn set_focus(&self, on: bool, layout: TabLayout, window: &NSWindow) {
        let margin = if on { 0.0 } else { MARGIN };
        if layout == TabLayout::Top {
            // With the toolbar hidden the card climbs to the window's top.
            switch(
                &self.card_top_from_window_edge,
                &self.card_top_below_toolbar,
                on,
            );
        }
        self.card_top_from_window_edge.setConstant(margin);
        self.card_leading_from_edge.setConstant(margin);
        self.card_trailing.setConstant(-margin);
        self.card_bottom.setConstant(-margin);
        let radius = if on {
            0.0
        } else {
            super::page_card::CORNER_RADIUS
        };
        for view in std::iter::once(self.card.clone()).chain(self.card.subviews().iter()) {
            if let Some(layer) = view.layer() {
                layer.setCornerRadius(radius);
            }
            // No hairline round a page that runs to the window's edges.
            if let Some(surface) = view.downcast_ref::<ConcentricView>() {
                surface.set_outline_shown(!on);
            }
        }
        set_window_buttons_hidden(window, on || self.state.get() == SidebarState::Hidden);
    }

    /// Narrows the docked sidebar to the icon rail, or gives it back the
    /// width the user chose. The resize handle only works at full width.
    pub fn set_rail(&self, on: bool) {
        let width = if on {
            RAIL_WIDTH
        } else {
            chosen_sidebar_width()
        };
        self.sidebar_width.setConstant(width);
        self.rail.set(on);
        self.handle.setHidden(on);
    }

    /// Whether the sidebar is slid in over the card (compact mode).
    pub fn is_floating(&self) -> bool {
        self.state.get() == SidebarState::Floating
    }

    /// Places everything for `layout`. In the sidebar layout,
    /// `sidebar_shown` false means compact mode.
    pub fn apply(&self, layout: TabLayout, sidebar_shown: bool, window: &NSWindow) {
        match layout {
            TabLayout::Top => {
                self.sidebar.setHidden(true);
                self.handle.setHidden(true);
                self.reveal_edge.setHidden(true);
                set_window_buttons_hidden(window, false);
                switch(
                    &self.card_top_below_toolbar,
                    &self.card_top_from_window_edge,
                    true,
                );
                switch(
                    &self.card_leading_from_edge,
                    &self.card_leading_beside_sidebar,
                    true,
                );
                self.state.set(SidebarState::Docked);
            }
            TabLayout::Sidebar if sidebar_shown => {
                self.sidebar.setHidden(false);
                // Docking again (after focus mode, or when the settings
                // are applied) must not bring the handle back on the
                // rail: dragging it there widened the rail and stored
                // that width as the sidebar's.
                self.handle.setHidden(self.rail.get());
                self.reveal_edge.setHidden(true);
                self.panel.setHidden(true);
                self.set_floating_look(false);
                set_window_buttons_hidden(window, false);
                self.sidebar_leading.setConstant(0.0);
                self.sidebar_top.setConstant(0.0);
                self.sidebar_bottom.setConstant(0.0);
                switch(
                    &self.card_top_from_window_edge,
                    &self.card_top_below_toolbar,
                    true,
                );
                switch(
                    &self.card_leading_beside_sidebar,
                    &self.card_leading_from_edge,
                    true,
                );
                self.state.set(SidebarState::Docked);
            }
            TabLayout::Sidebar => {
                switch(
                    &self.card_top_from_window_edge,
                    &self.card_top_below_toolbar,
                    true,
                );
                switch(
                    &self.card_leading_from_edge,
                    &self.card_leading_beside_sidebar,
                    true,
                );
                self.handle.setHidden(true);
                self.move_out_of_sight();
                self.sidebar.setHidden(true);
                self.reveal_edge.setHidden(false);
                set_window_buttons_hidden(window, true);
                self.state.set(SidebarState::Hidden);
            }
        }
    }

    /// Compact mode: slides the sidebar in over the card.
    pub fn reveal_floating(&self, window: &NSWindow) {
        if self.state.get() != SidebarState::Hidden {
            return;
        }
        self.state.set(SidebarState::Floating);
        self.panel.setHidden(false);
        self.set_floating_look(true);
        self.sidebar_top.setConstant(MARGIN);
        self.sidebar_bottom.setConstant(-MARGIN);
        self.move_out_of_sight();
        self.sidebar.setHidden(false);
        self.root.layoutSubtreeIfNeeded();
        set_window_buttons_hidden(window, false);
        let leading = self.sidebar_leading.clone();
        animate(move || leading.animator().setConstant(MARGIN), None::<fn()>);
    }

    /// Compact mode: slides the floating sidebar out again.
    pub fn conceal_floating(&self, window: &NSWindow) {
        if self.state.get() != SidebarState::Floating {
            return;
        }
        self.state.set(SidebarState::Hidden);
        set_window_buttons_hidden(window, true);
        let leading = self.sidebar_leading.clone();
        let distance = self.out_of_sight_offset();
        let sidebar = self.sidebar.clone();
        let state = Rc::clone(&self.state);
        animate(
            move || leading.animator().setConstant(distance),
            Some(move || {
                // Only hide if nothing revealed it again meanwhile.
                if state.get() == SidebarState::Hidden {
                    sidebar.setHidden(true);
                }
            }),
        );
    }

    /// Whether the pointer is over the sidebar right now.
    pub fn pointer_is_over_sidebar(&self, window: &NSWindow) -> bool {
        let point = window.mouseLocationOutsideOfEventStream();
        let local = self.sidebar.convertPoint_fromView(point, None);
        !self.sidebar.isHidden() && objc2_foundation::NSPointInRect(local, self.sidebar.bounds())
    }

    /// Puts the sidebar left of the window at once, where a slide in
    /// starts from.
    fn move_out_of_sight(&self) {
        self.sidebar_leading.setConstant(self.out_of_sight_offset());
    }

    /// Far enough left that the panel and its shadow are off the window.
    fn out_of_sight_offset(&self) -> f64 {
        -(self.sidebar_width.constant() + 2.0 * MARGIN + PANEL_CORNER_RADIUS)
    }

    /// Rounded corners and a shadow while floating; flat while docked.
    /// The shadow is the floating surfaces' (decision 55: only what
    /// floats has one), as strong as the appearance asks for at the
    /// moment the sidebar comes out.
    fn set_floating_look(&self, floating: bool) {
        if let Some(layer) = self.sidebar.layer() {
            layer.setCornerRadius(if floating { PANEL_CORNER_RADIUS } else { 0.0 });
            let shadow = if colors::is_dark(&self.sidebar.effectiveAppearance()) {
                colors::FLOATING_SHADOW.dark
            } else {
                colors::FLOATING_SHADOW.light
            };
            layer.setShadowOpacity(if floating { shadow.opacity as f32 } else { 0.0 });
            layer.setShadowRadius(FLOATING_SHADOW_RADIUS);
            layer.setShadowOffset(NSSize::new(0.0, -FLOATING_SHADOW_DROP));
        }
    }
}

/// The sidebar width the user dragged to (or the default), kept within
/// the sidebar's limits.
fn chosen_sidebar_width() -> f64 {
    settings::sidebar_width()
        .unwrap_or(SIDEBAR_DEFAULT_WIDTH)
        .clamp(SIDEBAR_MINIMUM_WIDTH, SIDEBAR_MAXIMUM_WIDTH)
}

/// Runs `changes` as an animation, then `completion` if given.
fn animate(changes: impl Fn() + 'static, completion: Option<impl Fn() + 'static>) {
    let changes = RcBlock::new(move |context: std::ptr::NonNull<NSAnimationContext>| {
        // SAFETY: AppKit passes the current animation context.
        let context = unsafe { context.as_ref() };
        // Reduce Motion makes it instant (decision 43).
        context.setDuration(super::motion::duration(super::motion::SLIDE_DURATION));
        context.setAllowsImplicitAnimation(true);
        changes();
    });
    let completion = completion.map(RcBlock::new);
    NSAnimationContext::runAnimationGroup_completionHandler(&changes, completion.as_deref());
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

/// Hides or shows the close, minimize and zoom buttons: compact mode hides
/// them with the sidebar, whose top they stand in.
fn set_window_buttons_hidden(window: &NSWindow, hidden: bool) {
    for kind in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        if let Some(button) = window.standardWindowButton(kind) {
            button.setHidden(hidden);
        }
    }
}

/// The window's ground: the opaque window colour (`ground`, the standard
/// or the private window token) behind everything.
fn make_background(ground: colors::Token, mtm: MainThreadMarker) -> Retained<NSBox> {
    let background = plain_box(mtm);
    background.setBorderWidth(0.0);
    background.setFillColor(&ground.color());
    background
}

/// The floating panel's own background: the window colour again, with a
/// hairline, because the panel sits over the page instead of on the
/// window's ground.
fn make_panel(ground: colors::Token, mtm: MainThreadMarker) -> Retained<NSBox> {
    let panel = plain_box(mtm);
    panel.setCornerRadius(PANEL_CORNER_RADIUS);
    panel.setBorderWidth(colors::HAIRLINE_WIDTH);
    panel.setBorderColor(&colors::HAIRLINE.color());
    panel.setFillColor(&ground.color());
    panel.setHidden(true);
    panel
}

/// An `NSBox` that only draws its fill and border. A box takes its colours
/// as dynamic colours, so it follows light and dark appearance by itself.
fn plain_box(mtm: MainThreadMarker) -> Retained<NSBox> {
    let plain = NSBox::new(mtm);
    plain.setBoxType(NSBoxType::Custom);
    plain.setTitlePosition(NSTitlePosition::NoTitle);
    plain.setTranslatesAutoresizingMaskIntoConstraints(false);
    plain
}

/// What the window background is tinted with.
pub struct Tint {
    /// Colours from the strong end (top left) to the faint end.
    pub colors: Vec<Retained<NSColor>>,
    /// Opacity at the strong end.
    pub strong: f64,
    /// Opacity at the faint end.
    pub faint: f64,
    /// Identifies the tint, so an unchanged one is not redrawn.
    pub key: String,
}

impl Tint {
    /// A single workspace colour (decision 39).
    pub fn single(color: Retained<NSColor>, name: &str) -> Tint {
        Tint {
            colors: vec![color],
            strong: TINT_STRONG,
            faint: TINT_FAINT,
            key: format!("color:{name}"),
        }
    }

    /// A gradient theme (decision 42).
    pub fn theme(theme: &crate::model::workspace_themes::Theme) -> Tint {
        let (strong, faint) = theme.opacities();
        Tint {
            colors: theme
                .components()
                .into_iter()
                .map(|(red, green, blue)| {
                    crate::ui::design::theme::shade::user_color(red, green, blue)
                })
                .collect(),
            strong,
            faint,
            key: format!("theme:{}:{}", theme.colors.join(","), theme.intensity),
        }
    }
}

/// The tint drawn.
pub struct TintIvars {
    tint: std::cell::RefCell<Option<Tint>>,
}

define_class!(
    /// A see-through gradient of the shown workspace's colour or theme
    /// colours over the window background, strong at the top left and
    /// fading to the bottom right, like Zen's workspace gradients. Clicks
    /// pass through.
    // SAFETY: NSView has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongWorkspaceTint"]
    #[ivars = TintIvars]
    pub struct WorkspaceTint;

    impl WorkspaceTint {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            if let Some(gradient) = self.ivars().tint.borrow().as_ref().and_then(gradient_of) {
                gradient.drawInRect_angle(self.bounds(), -35.0);
            }
        }

        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: objc2_foundation::NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }
    }
);

/// The gradient for `tint`: its colours evenly spread, fading from the
/// strong opacity to the faint one. One colour fades into itself.
fn gradient_of(tint: &Tint) -> Option<Retained<objc2_app_kit::NSGradient>> {
    let colors: Vec<Retained<NSColor>> = match tint.colors.as_slice() {
        [] => return None,
        [only] => vec![only.clone(), only.clone()],
        many => many.to_vec(),
    };
    let last = (colors.len() - 1) as f64;
    let faded: Vec<Retained<NSColor>> = colors
        .iter()
        .enumerate()
        .map(|(position, color)| {
            let share = position as f64 / last;
            color.colorWithAlphaComponent(tint.strong + (tint.faint - tint.strong) * share)
        })
        .collect();
    objc2_app_kit::NSGradient::initWithColors(
        objc2_app_kit::NSGradient::alloc(),
        &objc2_foundation::NSArray::from_retained_slice(&faded),
    )
}

/// Opacity of the tint at its strong end.
const TINT_STRONG: f64 = 0.32;
/// Opacity of the tint at its faint end.
const TINT_FAINT: f64 = 0.06;

impl WorkspaceTint {
    /// An empty tint, sized by constraints; `WindowLayout::set_tint`
    /// gives it its colours.
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TintIvars {
            tint: std::cell::RefCell::new(None),
        });
        let tint: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        tint.setTranslatesAutoresizingMaskIntoConstraints(false);
        tint
    }
}

/// Where a hover area sends its pointer events.
pub struct HoverIvars {
    target: Weak<AnyObject>,
    entered: Sel,
    exited: Sel,
}

define_class!(
    /// An invisible view that tells a target when the pointer enters and
    /// leaves it (while its window is key), by sending `entered` and
    /// `exited` with itself as the argument. Clicks pass through to the
    /// views behind.
    // SAFETY: NSView has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSView, NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongHoverArea"]
    #[ivars = HoverIvars]
    pub struct HoverArea;

    impl HoverArea {
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            for area in self.trackingAreas().iter() {
                self.removeTrackingArea(&area);
            }
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveInKeyWindow
                | NSTrackingAreaOptions::InVisibleRect;
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    NSRect::ZERO,
                    options,
                    Some(self),
                    None,
                )
            };
            self.addTrackingArea(&area);
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.send(self.ivars().entered);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.send(self.ivars().exited);
        }

        /// Never the target of a click: the views underneath get it.
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: objc2_foundation::NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }
    }
);

impl HoverArea {
    /// A hover area that sends `entered` and `exited` to `target`, which
    /// it holds weakly: the controller owns the views, not the other way
    /// round.
    fn new(target: &AnyObject, entered: Sel, exited: Sel, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(HoverIvars {
            target: Weak::from(target),
            entered,
            exited,
        });
        let area: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        area.setTranslatesAutoresizingMaskIntoConstraints(false);
        area
    }

    /// Sends `action` to the target, if it still exists.
    fn send(&self, action: Sel) {
        if let Some(target) = self.ivars().target.load() {
            let _: *mut AnyObject =
                unsafe { msg_send![&*target, performSelector: action, withObject: self] };
        }
    }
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
    /// A handle that drags the sidebar's `width` constraint.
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
