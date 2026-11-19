//! The sidebar's measurements (decision 43, item 3; airier since decision
//! 50), on a 4 and 8 point grid so rows, gaps and indents line up from top
//! to bottom. Every view of the sidebar's lists takes its sizes from here;
//! spacing and type come from the design tokens (`ui::design`). The
//! functions follow the density setting (`design::density`).

use crate::ui::design::density::pick;
use crate::ui::design::{space, type_size};

/// Space between the sidebar's edges and its rows.
pub fn side_padding() -> f64 {
    pick(space::MEDIUM, space::SMALL)
}

/// The header row at the top of the sidebar (decision 55): the window
/// buttons and, beside them, back, forward and reload. Its height is
/// fixed, so the address field below it starts at the same place in every
/// state of the window.
pub fn header_height() -> f64 {
    pick(44.0, 40.0)
}

/// A tile of the pinned grid (decision 55; 44 before).
pub fn pinned_tile_height() -> f64 {
    pick(40.0, 34.0)
}

/// Space between the tiles of the pinned grid.
pub const PINNED_TILE_GAP: f64 = space::TIGHT;

/// How far a row's icon and a section's label sit in from the list's edge,
/// so icons, titles and labels share two lines down the sidebar.
pub const ROW_INSET: f64 = space::SMALL;

/// A section's label row ("Main … Clear", "Bookmarks").
pub const SECTION_LABEL_HEIGHT: f64 = 24.0;

/// Space above the footer's buttons, under its hairline.
pub const FOOTER_TOP_PADDING: f64 = space::SMALL;

/// A tab row in the sidebar list.
pub fn tab_row_height() -> f64 {
    pick(34.0, 28.0)
}

/// A pinned tab shown as a row (the grid is the usual place).
pub fn pinned_row_height() -> f64 {
    pick(32.0, 26.0)
}

/// A folder's header row: as tall as a tab row.
pub fn folder_header_height() -> f64 {
    tab_row_height()
}

/// A live folder's header: smaller than a tab row, a quieter section.
pub const LIVE_HEADER_HEIGHT: f64 = 28.0;
/// A live folder's entry, as high as its header.
pub const LIVE_ENTRY_HEIGHT: f64 = 28.0;
/// How far a folder's rows sit in from its header.
pub const INDENT: f64 = space::LARGE;
/// Space between rows of one list.
pub const ROW_GAP: f64 = space::HAIRLINE;
/// Space between sections (live folders, pinned tiles, tabs, bookmarks).
pub const SECTION_GAP: f64 = space::SMALL;

/// Tab and folder titles.
pub const TITLE_SIZE: f64 = type_size::BODY;
/// Section labels, the Clear button and quiet details.
pub const HEADING_SIZE: f64 = type_size::CAPTION;
/// Live folder entries.
pub const ENTRY_SIZE: f64 = type_size::CALLOUT;
