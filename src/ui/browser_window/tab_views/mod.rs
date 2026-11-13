//! The views that show a window's tabs: the horizontal strip under the
//! toolbar (top layout) and the vertical list in the sidebar (sidebar layout).
//!
//! Both are rebuilt from the tab list on every change. A window rarely holds
//! more than a few dozen tabs, so recreating a handful of buttons is cheaper
//! to reason about than diffing. Every tab is the same "pill" view in both
//! layouts: a rounded surface (tinted when selected), the page title and a
//! close button. Clicks go to the window controller with the tab index in the
//! button's tag.
//!
//! Rows are slim (decision 36): the selected tab is a filled surface,
//! others light up under the pointer, and the close button only shows on
//! the selected tab and under the pointer (it keeps its space, so titles do
//! not move). Tabs show the site's icon when one was loaded
//! (`site_icons`).
//!
//! Pinned tabs (decision 35, 10c) are compact: in the top strip a narrow
//! pill with the site's initial, in the sidebar a shorter row; neither has
//! a close button. A speaker button appears on tabs playing sound and on
//! muted tabs. Right-click (or Control-click) on a tab opens its menu: pin,
//! mute, close.
//!
//! Parts: `pill` (the tab view both layouts share and its menu), `strip`
//! (the top layout), `sidebar` (the sidebar layout). This file keeps what
//! all three use: sizes, the tab summary and small helpers.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSButton, NSColor, NSControl, NSControlSize, NSCursor,
    NSEvent, NSEventMask, NSEventType, NSFont, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSImage, NSImageSymbolConfiguration, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSLineBreakMode, NSScrollView, NSStackView,
    NSStackViewDistribution, NSTextAlignment, NSTextField, NSTitlebarAccessoryViewController,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSSize, NSString};

use super::tab_audio::AudioIndicator;
use crate::localization::{Text, text};
use crate::services::library::{BookmarkNode, NodeKind};

mod pill;
mod sidebar;
mod strip;

pub use pill::*;
pub use sidebar::*;
pub use strip::*;

/// Height of the strip under the toolbar in the top layout.
const TAB_STRIP_HEIGHT: f64 = 36.0;

const TAB_PILL_HEIGHT_TOP: f64 = 28.0;

const TAB_PILL_HEIGHT_SIDEBAR: f64 = super::sidebar_metrics::TAB_ROW_HEIGHT;

const TAB_CORNER_RADIUS: f64 = 8.0;

/// Width of a pinned tab in the top strip, without and with a speaker.
const PINNED_PILL_WIDTH: f64 = 40.0;

const PINNED_PILL_WIDTH_WITH_SPEAKER: f64 = 60.0;

/// Pinned rows in the sidebar are a little shorter than ordinary ones.
const PINNED_PILL_HEIGHT_SIDEBAR: f64 = super::sidebar_metrics::PINNED_ROW_HEIGHT;

/// Pinned tabs in the sidebar are tiles in a grid above the tab list
/// (decision 36, like Zen's "Essentials").
const PINNED_GRID_COLUMNS: usize = 4;

const PINNED_TILE_HEIGHT: f64 = 40.0;

const PINNED_TILE_ICON_SIZE: f64 = 20.0;

/// Site icons in tab rows, in points.
const SITE_ICON_SIZE: f64 = 16.0;

/// How strongly the workspace colour fills the selected row.
const SELECTED_ACCENT_ALPHA: f64 = 0.24;

/// What one tab pill shows.
pub struct TabSummary {
    pub title: String,
    pub is_selected: bool,
    pub is_pinned: bool,
    /// Shared by every workspace (decision 42); outlined in the grid.
    pub is_essential: bool,
    /// The shown workspace's colour, when it has one (decision 43).
    pub accent: Option<Retained<NSColor>>,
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
    /// The site's initial, shown instead of the title on compact pinned
    /// tabs without a site icon (see `pinned_badge`).
    pub badge: String,
    pub audio: AudioIndicator,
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

define_class!(
    /// A view whose origin is at the top left, so a stack view inside a
    /// scroll view starts at the top instead of the bottom.
    // SAFETY: NSView allows subclassing and FlippedView adds no state.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WongFlippedView"]
    pub struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl FlippedView {
    pub(super) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// An SF Symbol at `point_size`, semibold, for compact controls.
fn symbol_image(name: &str, point_size: f64, _mtm: MainThreadMarker) -> Retained<NSImage> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    )
    .expect("SF Symbols ship with macOS");
    let configuration =
        NSImageSymbolConfiguration::configurationWithPointSize_weight(point_size, unsafe {
            NSFontWeightSemibold
        });
    image
        .imageWithSymbolConfiguration(&configuration)
        .unwrap_or(image)
}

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
