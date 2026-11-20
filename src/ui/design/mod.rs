//! wong's design system: the one set of sizes, corner radii, type sizes
//! and shared controls every window uses (project decision 46, ADR 0030).
//!
//! - `tokens`: spacing on a 4/8 point grid, corner radii concentric with
//!   the window, the type scale and symbol sizes. The internal pages'
//!   style sheet declares the same values as CSS custom properties, and a
//!   test keeps the two in step.
//! - `theme`: every colour value, one file per appearance
//!   (`theme/dark.rs`, `theme/light.rs`, ADR 0045). Change colours there
//!   and nowhere else; the pages' CSS colour tokens are generated from it.
//! - `colors`: the browser window's colour tokens (window, card, selected
//!   row, field, text, hairline, accent) as dynamic light and dark colours
//!   (decision 55, ADR 0034), each pairing two `theme` constants.
//! - `palette`: the redesign's colour tokens (ADR 0040) for the Settings
//!   window, transient surfaces and dialogs, built the same way.
//! - `density`: Airy (default) or Compact sizes, chosen in Settings.
//! - `corners`: views whose corners follow the window's (macOS 27).
//! - `surface`: the opaque, hairlined, shadowed surface of the Glance
//!   card, which holds a page; transient surfaces use `transient`.
//! - `panel`: the one component small floating panels are built from: a
//!   transient surface with a header, groups of rows, an optional hint, and
//!   the switch, chip button and slider their rows carry.
//! - `option_cards`: the drawn miniature of wong a choice tile shows
//!   (tab layout, density).
//! - `dialog`: what wong puts into its dialogs: fields and switches in
//!   the redesign's look.
//! - `dialog_window`: wong's own dialog window, the card that replaces
//!   `NSAlert` (ADR 0043): a builder that runs app-modal or as a sheet.
//! - `transient`: the surface of everything transient (decisions 65/3A
//!   and 66, ADR 0042): LookAway's shapes in the palette's colours, with
//!   inner cards, list rows, capsule buttons, capsule segments, keycaps
//!   and key hints.
//! - `fields`: text, password and search fields on a surface in the field
//!   colour, outlined in the accent while they are edited.
//! - `flipped_view`: a view whose origin is at the top left, so a list in
//!   a scroll view starts at the top.
//! - `icon_grid`: a grid of icons to pick one from (a workspace's or a
//!   container's icon); the chosen one on a neutral fill with a hairline.
//! - `icon_plate`: site icons as they are shown: a dark mark gets a
//!   light plate under it in dark appearance.
//! - `controls`: builders for the controls that repeat across windows:
//!   symbol buttons with a tooltip and a spoken label, labels in the type
//!   scale, keycaps, tags, hairlines, quiet push buttons.
//! - `shape`: the view that draws one rounded fill, gradient or rim, which
//!   most of the components below are made of.
//! - `constraints`: pinning a view to its container's edges and turning
//!   a list of layout constraints on, which every component repeats.
//! - `grouped`: Settings' layout (ADR 0040): section headers, cards of
//!   rows, navigation rows and help paragraphs.
//! - `buttons`: filled buttons (secondary, primary, destructive) and the
//!   shortcut recorder capsule.
//! - `switch`: the redesign's switch, a toggle button in the palette's
//!   accent rather than the system's.
//! - `popup`: the borderless pop-up with its chevron disc, for Settings
//!   rows and dialog forms.
//! - `choice_tiles`: a visual choice as thumbnail tiles over captions.
//! - `icon_tiles`: the gradient tile (navigation) and grey circle
//!   (settings) that lead a row.
//! - `key_codes`: the virtual key codes of Esc, Return, Tab, Delete and
//!   the arrows, which views compare key events with.
//!
//! New interface code takes its numbers from here. A component may keep a
//! named constant of its own (a panel's width, say) when the value only
//! makes sense for that component, but spacing, radii, type sizes and
//! colours come from the tokens.

pub mod buttons;
pub mod choice_tiles;
pub mod colors;
pub mod constraints;
pub mod controls;
pub mod corners;
pub mod density;
pub mod dialog;
pub mod dialog_window;
pub mod fields;
pub mod flipped_view;
pub mod grouped;
pub mod icon_grid;
pub mod icon_plate;
pub mod icon_tiles;
pub mod key_codes;
pub mod option_cards;
pub mod palette;
pub mod panel;
pub mod popup;
pub mod shape;
pub mod surface;
pub mod switch;
pub mod theme;
pub mod tokens;
pub mod transient;

pub use tokens::{control_size, radius, space, symbol_size, type_size};
