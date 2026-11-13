//! The sidebar's measurements (decision 43, item 3; airier since decision
//! 50), on a 4 and 8 point grid so rows, gaps and indents line up from top
//! to bottom. Every view
//! of the sidebar's lists takes its sizes from here; spacing and type come
//! from the design tokens (`ui::design`).

use crate::ui::design::density::pick;
use crate::ui::design::{space, type_size};
/// Space between the sidebar's edges and its rows.
pub fn side_padding() -> f64 {
    pick(space::MEDIUM, space::SMALL)
}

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
/// A live folder's header and its entries: smaller, a quieter section.
pub const LIVE_HEADER_HEIGHT: f64 = 28.0;
pub const LIVE_ENTRY_HEIGHT: f64 = 28.0;
/// How far a folder's rows sit in from its header.
pub const INDENT: f64 = space::LARGE;
/// Space between rows of one list.
pub const ROW_GAP: f64 = space::HAIRLINE;
/// Space between sections (live folders, pinned tiles, tabs).
pub const SECTION_GAP: f64 = space::SMALL;

/// Type sizes: tab and folder titles, section headings, entries.
pub const TITLE_SIZE: f64 = type_size::BODY;
pub const HEADING_SIZE: f64 = type_size::CAPTION;
pub const ENTRY_SIZE: f64 = type_size::CALLOUT;
