//! The page card (project decision 36, design round inspired by Zen).
//!
//! Web pages do not touch the window edges. They sit on a card inset a few
//! points from the window, with rounded corners and a soft shadow, over a
//! background made of the same material as the sidebar, so the sidebar and
//! the space around the page read as one surface and the page as the thing
//! on it.
//!
//! Two views make the card because a layer cannot both clip its content to
//! rounded corners and draw a shadow outside them: `shadow` draws the
//! shadow, `content` (inside it, same size) clips the web view, the waiting
//! note, the loading line and the find bar.

use objc2::rc::Retained;
use objc2_app_kit::{
    NSLayoutConstraint, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::{MainThreadMarker, NSSize};

use crate::settings::TabLayout;

/// Space between the card and the window edges.
const MARGIN: f64 = 8.0;
/// Space above the card under the top-tabs strip, which already separates
/// the card from the toolbar.
const MARGIN_UNDER_TAB_STRIP: f64 = 2.0;
const CORNER_RADIUS: f64 = 10.0;

pub struct PageCard {
    /// The split view's content pane: the material background and the card.
    /// A plain view, because a visual effect view reports a different safe
    /// area under the top-tabs strip and the card would start too low.
    pub root: Retained<NSView>,
    /// Holds everything shown on the page; clips to the rounded corners.
    pub content: Retained<NSView>,
    top: Retained<NSLayoutConstraint>,
    leading: Retained<NSLayoutConstraint>,
}

impl PageCard {
    pub fn new(mtm: MainThreadMarker) -> PageCard {
        let root = NSView::new(mtm);
        let background = make_background(mtm);
        let shadow = make_shadow(mtm);
        let content = make_clipping_content(mtm);
        root.addSubview(&background);
        root.addSubview(&shadow);
        shadow.addSubview(&content);

        let top = shadow
            .topAnchor()
            .constraintEqualToAnchor_constant(&root.safeAreaLayoutGuide().topAnchor(), MARGIN);
        let leading = shadow
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&root.leadingAnchor(), MARGIN);
        let mut constraints = vec![
            top.clone(),
            leading.clone(),
            shadow
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&root.trailingAnchor(), -MARGIN),
            shadow
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&root.bottomAnchor(), -MARGIN),
        ];
        constraints.extend(fill(&background, &root));
        constraints.extend(fill(&content, &shadow));
        for constraint in constraints {
            constraint.setActive(true);
        }

        PageCard {
            root,
            content,
            top,
            leading,
        }
    }

    /// Adjusts the margins for `layout`. Under the top-tabs strip the card
    /// sits close to the strip; next to the sidebar half a margin is enough,
    /// because the sidebar has its own inner padding.
    pub fn apply_layout(&self, layout: TabLayout) {
        let (top, leading) = match layout {
            TabLayout::Top => (MARGIN_UNDER_TAB_STRIP, MARGIN),
            TabLayout::Sidebar => (MARGIN, MARGIN / 2.0),
        };
        self.top.setConstant(top);
        self.leading.setConstant(leading);
    }
}

/// The sidebar material behind the whole pane.
fn make_background(mtm: MainThreadMarker) -> Retained<NSVisualEffectView> {
    let background = NSVisualEffectView::new(mtm);
    background.setMaterial(NSVisualEffectMaterial::Sidebar);
    background.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    background.setState(NSVisualEffectState::FollowsWindowActiveState);
    background.setTranslatesAutoresizingMaskIntoConstraints(false);
    background
}

fn make_shadow(mtm: MainThreadMarker) -> Retained<NSView> {
    let shadow = NSView::new(mtm);
    shadow.setWantsLayer(true);
    shadow.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = shadow.layer() {
        layer.setShadowOpacity(0.22);
        layer.setShadowRadius(6.0);
        layer.setShadowOffset(NSSize::new(0.0, -1.0));
        layer.setCornerRadius(CORNER_RADIUS);
    }
    shadow
}

fn make_clipping_content(mtm: MainThreadMarker) -> Retained<NSView> {
    let content = NSView::new(mtm);
    content.setWantsLayer(true);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    if let Some(layer) = content.layer() {
        layer.setCornerRadius(CORNER_RADIUS);
        layer.setCornerCurve(unsafe { objc2_quartz_core::kCACornerCurveContinuous });
        layer.setMasksToBounds(true);
    }
    content
}

/// Constraints pinning `view` to every edge of `container`.
fn fill(view: &NSView, container: &NSView) -> [Retained<NSLayoutConstraint>; 4] {
    [
        view.topAnchor()
            .constraintEqualToAnchor(&container.topAnchor()),
        view.leadingAnchor()
            .constraintEqualToAnchor(&container.leadingAnchor()),
        view.trailingAnchor()
            .constraintEqualToAnchor(&container.trailingAnchor()),
        view.bottomAnchor()
            .constraintEqualToAnchor(&container.bottomAnchor()),
    ]
}
