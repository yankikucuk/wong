//! wong's colours, one file per appearance (decision 69(2), ADR 0045).
//!
//! **To change a colour, edit [`dark`] or [`light`] and nothing else.**
//!
//! - [`dark`] (`theme/dark.rs`): every colour in dark appearance.
//! - [`light`] (`theme/light.rs`): every colour in light appearance,
//!   under the same names.
//! - [`shade`]: the [`Shade`] value both files are written in, and the
//!   only code that turns colour values into `NSColor`s.
//! - [`page_tokens`]: writes the colour custom properties of
//!   `wong-pages.css` from the two files, so the `wong://` pages, error
//!   pages, the reader and the JSON viewer draw with the same values.
//!
//! The rest of wong reads colours through tokens that pair a dark and a
//! light constant: `palette` (the Settings window, transient surfaces,
//! dialogs) and `colors` (the browser window's chrome). A colour that is
//! the same in both appearances is still written in both files, so each
//! appearance can change alone.
//!
//! A test (`theme::stray_colours`) fails when a colour value appears
//! anywhere else under `src/`; its short allow-list names the few
//! exceptions and why.

pub mod dark;
pub mod light;
pub mod page_tokens;
pub mod shade;
#[cfg(test)]
mod stray_colours;

pub use shade::Shade;
