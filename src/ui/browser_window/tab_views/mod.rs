//! The views that show a window's tabs: the horizontal strip under the
//! toolbar (top layout) and the vertical list in the sidebar (sidebar layout).
//!
//! Both are rebuilt from the tab list on every change. A window rarely holds
//! more than a few dozen tabs, so recreating a handful of buttons is cheaper
//! to reason about than diffing. Every tab is the same "pill" view in both
//! layouts: a rounded surface (a neutral fill when selected), the page title and a
//! close button. Clicks go to the window controller with the tab index in the
//! button's tag.
//!
//! Rows are slim (decision 36): the selected tab is a filled surface,
//! others light up under the pointer, and the close button only shows on
//! the selected tab and under the pointer (it keeps its space, so titles do
//! not move). Tabs show the site's icon when the window loaded it or it
//! is kept on disk (`site_icons`, `site_icon_store`) and a neutral
//! placeholder otherwise, in the sidebar and in the top strip alike, so a
//! tab always leads with an icon. A sleeping tab keeps icon and title,
//! both dimmed.
//!
//! In the top strip (decision 55, step S8) the pills stand at the leading
//! end, as wide as `TOP_PILL_WIDTH` while there is room, with the title
//! left-aligned after the icon: the sidebar's row laid on its side, in
//! the same colours.
//!
//! Pinned tabs (decision 35, 10c) are compact: in the top strip a narrow
//! pill with the site's initial, in the sidebar a tile in a grid of four
//! columns (decision 55), the active one outlined in the accent; neither
//! has a close button. A speaker button appears on tabs playing sound and on
//! muted tabs, and a camera or microphone (or both) on a tab whose page
//! holds one; clicking that stops the capture. Right-click (or
//! Control-click) on a tab opens its menu (`pill::tab_menu`), built when
//! asked.
//!
//! Parts: `pill` (the tab view both layouts share and its menu), `strip`
//! (the top layout), `sidebar` (the sidebar layout). This file keeps what
//! all three use: sizes, the tab summary and small helpers.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSButton, NSColor, NSControl, NSControlSize, NSCursor,
    NSEvent, NSEventMask, NSEventType, NSImage, NSLayoutAttribute, NSLayoutConstraintOrientation,
    NSLineBreakMode, NSScrollView, NSStackView, NSStackViewDistribution, NSTextAlignment,
    NSTextField, NSTitlebarAccessoryViewController, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSCopying, NSEdgeInsets, NSSize, NSString};

use super::tab_audio::AudioIndicator;
use crate::localization::{Text, text};
use crate::services::library::{BookmarkNode, NodeKind};
use crate::ui::design::controls::{self, Weight};
use crate::ui::design::{colors, radius, space, symbol_size};

mod pill;
mod sidebar;
mod strip;

pub use pill::*;
pub use sidebar::*;
pub use strip::*;

/// Height of the strip under the toolbar in the top layout.
fn tab_strip_height() -> f64 {
    crate::ui::design::density::pick(44.0, 36.0)
}

/// Height of a tab pill in the top strip, which leaves even room above
/// and below it in the strip.
fn tab_pill_height_top() -> f64 {
    crate::ui::design::density::pick(32.0, 28.0)
}

/// Height of a tab row in the sidebar list (`sidebar_metrics`).
fn tab_pill_height_sidebar() -> f64 {
    super::sidebar_metrics::tab_row_height()
}

/// Corner radius of every tab's surface, row or tile.
const TAB_CORNER_RADIUS: f64 = radius::ROW;

/// Width of a tab pill in the top strip while the strip has room: wide
/// enough for an icon, a few words and the close button. With more tabs
/// than fit, the pills shrink together.
const TOP_PILL_WIDTH: f64 = 200.0;

/// Width of a pinned tab in the top strip, without indicators.
const PINNED_PILL_WIDTH: f64 = 40.0;

/// How much wider a pinned tab in the top strip gets for a speaker, and
/// for a camera or microphone indicator.
const PINNED_PILL_INDICATOR_WIDTH: f64 = 20.0;

/// What camera and microphone side by side need beyond one indicator.
const PINNED_PILL_PAIR_EXTRA_WIDTH: f64 = 12.0;

/// Pinned rows in the sidebar are a little shorter than ordinary ones.
fn pinned_pill_height_sidebar() -> f64 {
    super::sidebar_metrics::pinned_row_height()
}

/// Pinned tabs in the sidebar are tiles in a grid above the tab list
/// (decision 36, like Zen's "Essentials").
pub const PINNED_GRID_COLUMNS: usize = 4;

/// Height of a tile in the sidebar's pinned grid and the icon rail.
fn pinned_tile_height() -> f64 {
    super::sidebar_metrics::pinned_tile_height()
}

/// Site icons in tab rows, pinned tiles and bookmark rows, in points.
pub(in crate::ui::browser_window) const SITE_ICON_SIZE: f64 = 16.0;

/// The outline of the active pinned tile, in the accent (decision 55).
const ACTIVE_TILE_OUTLINE_WIDTH: f64 = 1.5;

/// How strongly a sleeping tab's site icon is drawn.
const SLEEPING_ICON_OPACITY: f64 = 0.55;

/// The symbol a row shows while wong has no icon for its site: neutral,
/// so rows keep one line of icons and one of titles.
const PLACEHOLDER_ICON_SYMBOL: &str = "globe";

/// What one tab pill shows.
#[derive(Clone)]
pub struct TabSummary {
    /// The name shown: the user's, the page's title, or a sleeping
    /// tab's remembered one.
    pub title: String,
    /// Whether this is the tab on screen (with tabs on top, or in the
    /// sidebar, the one the page card shows).
    pub is_selected: bool,
    /// Pinned tabs are compact and have no close button.
    pub is_pinned: bool,
    /// Shared by every workspace (decision 42); the grid outlines it
    /// with a hairline.
    pub is_essential: bool,
    /// The window's accent (decision 55): outlines the active pinned tile.
    pub accent: Retained<NSColor>,
    /// A pinned tab away from the address it was pinned on.
    pub can_go_home: bool,
    /// Whether the menu offers Essentials (standard windows only).
    pub offers_essentials: bool,
    /// How many tabs are selected together when this one is among them
    /// (⌘/⇧-click; decision 39), else 0.
    pub selection_count: usize,
    /// Asleep (decision 39): shown dimmed; selecting it loads it again.
    pub is_sleeping: bool,
    /// Whether the tab menu offers Open in Split View (not the selected
    /// tab, not already in its group, group not full).
    pub can_split: bool,
    /// Whether the tab menu offers Move to New Window (not for pinned
    /// tabs or the window's only tab; `model::tab_moves`).
    pub can_move_to_new_window: bool,
    /// The site's initial, shown instead of the title on compact pinned
    /// tabs without a site icon (see `pinned_badge`).
    pub badge: String,
    /// The speaker shown on the tab, if any.
    pub audio: AudioIndicator,
    /// What the tab's page holds of camera and microphone (decision 57).
    pub capture: crate::model::media_capture::TabCapture,
    /// The site's icon, once loaded.
    pub icon: Option<Retained<NSImage>>,
    /// Workspaces this tab can move to (id, name), shared by all tabs of a
    /// window; empty in private windows and with one workspace.
    pub move_targets: std::rc::Rc<Vec<(String, String)>>,
    /// Workspaces the tab's site can be routed to (id, name); empty when
    /// routing does not apply (private window, one workspace, no site).
    pub route_choices: std::rc::Rc<Vec<(String, String)>>,
    /// The workspace the tab's site is routed to now.
    pub routed_to: Option<String>,
    /// The tab's folder (decision 39), shared by the folder's tabs.
    pub folder: Option<std::rc::Rc<super::folder_views::FolderSummary>>,
    /// Folders of the shown workspace (id, name) for Add to Folder; `None`
    /// where folders do not apply (pinned tabs, the top layout).
    pub folder_choices: Option<std::rc::Rc<Vec<(String, String)>>>,
}

/// The letter a pinned tab shows while it has no site icon: the first
/// letter or digit of the host without a leading "www.", or of the title
/// when there is no host.
pub fn pinned_badge(host: Option<&str>, title: &str) -> String {
    let source = host
        .map(|host| host.strip_prefix("www.").unwrap_or(host))
        .filter(|host| !host.is_empty())
        .unwrap_or(title);
    source
        .chars()
        .find(|character| character.is_alphanumeric())
        .map(|character| character.to_uppercase().collect())
        .unwrap_or_else(|| "•".to_string())
}

/// Lists in scroll views start at the top (`design::flipped_view`).
pub use crate::ui::design::flipped_view::FlippedView;

/// The icon a row shows for a site: its own icon at row size when one is
/// known, else the neutral placeholder.
pub(in crate::ui::browser_window) fn row_icon(
    icon: Option<&Retained<NSImage>>,
) -> Retained<NSImage> {
    match icon {
        Some(icon) => site_icon_at_row_size(icon),
        None => quiet_row_symbol(PLACEHOLDER_ICON_SYMBOL),
    }
}

/// A copy of a site icon at row size. Site icons come from the window's
/// icon cache and are shown in several places at once (pills, the library,
/// the media card), so resizing the cached image itself would resize it
/// everywhere; the copy shares the pictures and has a size of its own.
pub(in crate::ui::browser_window) fn site_icon_at_row_size(icon: &NSImage) -> Retained<NSImage> {
    let sized: Retained<NSImage> = icon.copy();
    sized.setSize(NSSize::new(SITE_ICON_SIZE, SITE_ICON_SIZE));
    sized
}

/// A symbol in the secondary colour where a row's icon goes (the
/// placeholder, a bookmark folder, the library's folder and file rows), on
/// a canvas as large as a site icon so titles line up.
pub(in crate::ui::browser_window) fn quiet_row_symbol(name: &str) -> Retained<NSImage> {
    icon_sized(&controls::tinted_symbol_image(
        name,
        symbol_size::MEDIUM,
        Weight::Regular,
        &colors::TEXT_SECONDARY.color(),
    ))
}

/// `symbol` centred on a canvas as large as a site icon. Symbols differ
/// in width, and a button starts its title right after its image, so
/// without this the titles of rows with symbols and rows with icons would
/// not line up.
fn icon_sized(symbol: &NSImage) -> Retained<NSImage> {
    let source = symbol.retain();
    let draw = block2::RcBlock::new(move |bounds: objc2_foundation::NSRect| {
        let size = source.size();
        let centred = objc2_foundation::NSRect::new(
            objc2_foundation::NSPoint::new(
                bounds.origin.x + (bounds.size.width - size.width) / 2.0,
                bounds.origin.y + (bounds.size.height - size.height) / 2.0,
            ),
            size,
        );
        source.drawInRect(centred);
        objc2::runtime::Bool::YES
    });
    let canvas = NSImage::imageWithSize_flipped_drawingHandler(
        NSSize::new(SITE_ICON_SIZE, SITE_ICON_SIZE),
        false,
        &draw,
    );
    // A template symbol stays one, so the control around it tints it.
    canvas.setTemplate(symbol.isTemplate());
    canvas
}

/// `icon` drawn at `opacity`, for rows that are at rest (sleeping tabs).
fn faded(icon: &NSImage, opacity: f64) -> Retained<NSImage> {
    let source = icon.retain();
    let draw = block2::RcBlock::new(move |bounds: objc2_foundation::NSRect| {
        source.drawInRect_fromRect_operation_fraction(
            bounds,
            objc2_foundation::NSRect::ZERO,
            objc2_app_kit::NSCompositingOperation::SourceOver,
            opacity,
        );
        objc2::runtime::Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(icon.size(), false, &draw)
}

/// Takes every arranged view out of `stack` (and off the screen), before
/// the stack is filled again.
pub(in crate::ui::browser_window) fn clear_arranged(stack: &NSStackView) {
    for old in stack.arrangedSubviews().iter() {
        stack.removeArrangedSubview(&old);
        old.removeFromSuperview();
    }
}

/// Activates every constraint in `constraints`, for the long lists the
/// sidebar builds at once.
fn activate(constraints: &[Retained<objc2_app_kit::NSLayoutConstraint>]) {
    for constraint in constraints {
        constraint.setActive(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_badges_use_the_site_initial() {
        assert_eq!(pinned_badge(Some("www.github.com"), "GitHub"), "G");
        assert_eq!(pinned_badge(Some("mail.example.org"), "Inbox"), "M");
        assert_eq!(pinned_badge(Some("ılık.com.tr"), ""), "I");
        assert_eq!(pinned_badge(None, "  9gag"), "9");
        assert_eq!(pinned_badge(Some(""), "New Tab"), "N");
        assert_eq!(pinned_badge(None, "…"), "•");
    }
}
