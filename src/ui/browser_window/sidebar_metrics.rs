//! The sidebar's measurements (decision 43, item 3), on a 4 and 8 point
//! grid so rows, gaps and indents line up from top to bottom. Every view
//! of the sidebar's lists takes its sizes from here.

/// A tab row in the sidebar list.
pub const TAB_ROW_HEIGHT: f64 = 32.0;
/// A pinned tab shown as a row (the grid is the usual place).
pub const PINNED_ROW_HEIGHT: f64 = 24.0;
/// A folder's header row.
pub const FOLDER_HEADER_HEIGHT: f64 = 28.0;
/// A live folder's header and its entries: smaller, a quieter section.
pub const LIVE_HEADER_HEIGHT: f64 = 24.0;
pub const LIVE_ENTRY_HEIGHT: f64 = 24.0;
/// How far a folder's rows sit in from its header.
pub const INDENT: f64 = 16.0;
/// Space between rows of one list.
pub const ROW_GAP: f64 = 2.0;
/// Space between sections (live folders, pinned tiles, tabs).
pub const SECTION_GAP: f64 = 8.0;

/// Type sizes: tab and folder titles, section headings, entries.
pub const TITLE_SIZE: f64 = 13.0;
pub const HEADING_SIZE: f64 = 11.0;
pub const ENTRY_SIZE: f64 = 12.0;
