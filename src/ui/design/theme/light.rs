//! Every colour of wong in **light** appearance, in one table (ADR 0045).
//!
//! Change a dark colour here and nowhere else: the Settings window, the
//! transient surfaces, wong's dialogs, the browser window's chrome and
//! the `wong://` pages (whose CSS custom properties are generated from
//! these constants, `theme::page_tokens`) all read it from this file.
//! `dark.rs` holds the same names for dark appearance; a name missing
//! from one of the two files does not compile.
//!
//! Values are sRGB: `Shade::opaque(0xRRGGBB)`, `Shade::white(opacity)`
//! and `Shade::black(opacity)` for overlays that lighten or darken what
//! is underneath, `.with_opacity(…)` for a colour at less than full
//! strength. "Shows in" names where a value is seen; the token that
//! carries it is named in brackets.

use super::shade::Shade;

// ---------------------------------------------------------------------
// Surfaces (the Settings window, transient surfaces, dialogs, pages).
// Elevation comes from fill steps only: WINDOW < CARD < CONTROL.
// ---------------------------------------------------------------------

/// The ground of the Settings window's content area, of every transient
/// surface and of wong's dialogs; the page colour of `wong://` pages
/// (`palette::WINDOW`, CSS `--page`).
pub const WINDOW: Shade = Shade::opaque(0xFF_FF_FF);

/// Laid over the Settings window's translucent sidebar material, so the
/// desktop shows through faintly (`palette::SIDEBAR_TINT`).
pub const SIDEBAR_TINT: Shade = Shade::opaque(0xF9_F9_F9).with_opacity(0.72);

/// Grouped cards of rows one step above the window: Settings, inner
/// cards of panels, page cards (`palette::CARD`, CSS `--card`).
pub const CARD: Shade = Shade::opaque(0xF7_F7_F7);

/// Filled buttons, the pop-up's chevron disc, page buttons and switch
/// tracks, one step above a card (`palette::CONTROL`, CSS `--control`).
pub const CONTROL: Shade = Shade::opaque(0xE4_E4_E4);

/// The selected Settings sidebar row and the highlighted row of a
/// transient list: a neutral highlight, never the accent
/// (`palette::SELECTION`).
pub const SELECTION: Shade = Shade::opaque(0xE5_E6_E7);

/// The back and forward capsule at the top of the Settings window
/// (`palette::NAVIGATION_CAPSULE`).
pub const NAVIGATION_CAPSULE: Shade = Shade::opaque(0xF4_F4_F6);

/// Inside a shortcut recorder, the search well and keycaps: a step below
/// the card they sit on (`palette::RECORDER`).
pub const RECORDER: Shade = Shade::opaque(0xFF_FF_FF);

/// The neutral circle behind a settings row's glyph and a page row's
/// letter (`palette::ICON_CIRCLE`, CSS `--icon-circle`).
pub const ICON_CIRCLE: Shade = Shade::opaque(0x8E_8F_90);

// ---------------------------------------------------------------------
// Lines.
// ---------------------------------------------------------------------

/// The one-point rim round the Settings sidebar and every transient
/// surface (`palette::SIDEBAR_RIM`).
pub const SIDEBAR_RIM: Shade = Shade::opaque(0xE1_E2_E3);

/// The faint outline of the selected Settings sidebar row
/// (`palette::SELECTION_RIM`).
pub const SELECTION_RIM: Shade = Shade::black(0.05);

/// The one-point line between rows of a card, in Settings and on pages
/// (`palette::SEPARATOR`, CSS `--separator`).
pub const SEPARATOR: Shade = Shade::opaque(0xE6_E6_E8);

/// A shortcut recorder's and a keycap's one-point outline
/// (`palette::RECORDER_RIM`).
pub const RECORDER_RIM: Shade = Shade::black(0.12);

// ---------------------------------------------------------------------
// Text.
// ---------------------------------------------------------------------

/// Titles and everything read first, in Settings, transient surfaces,
/// dialogs and pages (`palette::TEXT_PRIMARY`, CSS `--text`).
pub const TEXT_PRIMARY: Shade = Shade::opaque(0x1D_1D_1F);

/// Subtitles, values, help text and sidebar group headers
/// (`palette::TEXT_SECONDARY`).
pub const TEXT_SECONDARY: Shade = Shade::opaque(0x86_87_88);

/// Glyphs on the ramp's navigation tiles, the dialog's icon tile and the
/// grey icon circles; the glyph of a page's icon tile
/// (`palette::ON_TILE`, CSS `--on-tile`).
pub const ON_TILE: Shade = Shade::opaque(0xFF_FF_FF);

// ---------------------------------------------------------------------
// Accent: selection, focus and primary actions only (decision 66).
// ---------------------------------------------------------------------

/// Switches that are on, the chosen tile's ring, links and primary
/// buttons; the accent of `wong://` pages (`palette::ACCENT`, CSS
/// `--accent`).
pub const ACCENT: Shade = Shade::opaque(0x02_73_F3);

/// Text and glyphs on the accent (`palette::ON_ACCENT`, CSS
/// `--on-accent`).
pub const ON_ACCENT: Shade = Shade::opaque(0xFF_FF_FF);

/// The ring of a choice tile that has the keyboard focus but is not the
/// chosen one: the accent at half strength (`choice_tiles`).
pub const CHOICE_TILE_FOCUS_RING: Shade = ACCENT.with_opacity(0.5);

// ---------------------------------------------------------------------
// Controls.
// ---------------------------------------------------------------------

/// A Settings switch's knob while it is on: plain white in light
/// appearance (`palette::SWITCH_ON_KNOB`).
pub const SWITCH_ON_KNOB: Shade = Shade::opaque(0xFF_FF_FF);

/// A Settings switch's track while it is off
/// (`palette::SWITCH_OFF_TRACK`).
pub const SWITCH_OFF_TRACK: Shade = Shade::opaque(0xDC_DC_DC);

/// A Settings switch's knob while it is off
/// (`palette::SWITCH_OFF_KNOB`).
pub const SWITCH_OFF_KNOB: Shade = Shade::opaque(0xFF_FF_FF);

/// A keycap's outline on an accent or danger button in a dialog
/// (`dialog_window`).
pub const KEYCAP_ON_FILL_RIM: Shade = Shade::white(0.55);

/// A keycap's glyphs on an accent or danger button in a dialog
/// (`dialog_window`).
pub const KEYCAP_ON_FILL_TEXT: Shade = Shade::white(0.9);

// ---------------------------------------------------------------------
// Semantic colours.
// ---------------------------------------------------------------------

/// Destructive words and the danger button fill ("Remove All Website
/// Data…"); a page's danger colour (`palette::DANGER`, CSS `--danger`).
pub const DANGER: Shade = Shade::opaque(0xFF_3B_30);

/// The top of a warning dialog's icon tile: a caution amber
/// (`dialog_window`).
pub const WARNING_TILE_TOP: Shade = Shade::opaque(0xFF_B3_40);

/// The bottom of a warning dialog's icon tile (`dialog_window`).
pub const WARNING_TILE_BOTTOM: Shade = Shade::opaque(0xF0_8C_1A);

/// The top of a danger dialog's icon tile (`dialog_window`).
pub const DANGER_TILE_TOP: Shade = Shade::opaque(0xFF_6B_5E);

/// The bottom of a danger dialog's icon tile (`dialog_window`).
pub const DANGER_TILE_BOTTOM: Shade = Shade::opaque(0xE5_3B_30);

// ---------------------------------------------------------------------
// The ramp and pictures.
// ---------------------------------------------------------------------

/// The twelve tile tops of the warm orchid-to-gold ramp that colours
/// navigation tiles in order: the Settings sidebar, sub-page rows, the
/// welcome tour's hero tiles, the dialog's icon tile; a page's icon tile
/// takes the first, fifth and eleventh (CSS `--ramp-orchid`,
/// `--ramp-coral`, `--ramp-gold`). Each tile's bottom is computed 8 %
/// darker (`palette::RAMP`).
pub const RAMP: [Shade; 12] = [
    Shade::opaque(0xD7_71_D1),
    Shade::opaque(0xE8_60_BA),
    Shade::opaque(0xE5_5D_A5),
    Shade::opaque(0xE5_63_91),
    Shade::opaque(0xE7_69_7F),
    Shade::opaque(0xE6_72_6F),
    Shade::opaque(0xE7_78_65),
    Shade::opaque(0xE8_7D_59),
    Shade::opaque(0xE7_88_4E),
    Shade::opaque(0xEA_9B_39),
    Shade::opaque(0xEA_AB_37),
    Shade::opaque(0xD6_B5_4B),
];

/// The foot of the wallpaper behind a choice tile's miniature (the tab
/// layout and density tiles in Settings), under the ramp's pink: a deep
/// indigo, pictures only (`palette::WALLPAPER_FOOT`).
pub const WALLPAPER_FOOT: Shade = Shade::opaque(0x18_31_7A);

// ---------------------------------------------------------------------
// wong:// pages only (CSS custom properties of `wong-pages.css`). The
// pages also take WINDOW, CARD, CONTROL, SEPARATOR, ICON_CIRCLE,
// TEXT_PRIMARY, ON_TILE, ACCENT, ON_ACCENT, DANGER and the RAMP above.
// ---------------------------------------------------------------------

/// A page button under the pointer (CSS `--control-hover`).
pub const PAGE_CONTROL_HOVER: Shade = Shade::opaque(0xDA_DA_DC);

/// A page row under the pointer (CSS `--row-hover`).
pub const PAGE_ROW_HOVER: Shade = Shade::opaque(0xEF_EF_F1);

/// The letter or glyph on a page row's icon circle (CSS
/// `--on-icon-circle`).
pub const PAGE_ON_ICON_CIRCLE: Shade = Shade::opaque(0xFF_FF_FF);

/// Secondary text on pages: darker than the windows' `TEXT_SECONDARY`,
/// because pages set long runs of 12-13 px secondary text, which needs
/// 4.5:1 on the light card (4.70:1 here; ADR 0041) (CSS
/// `--text-secondary`).
pub const PAGE_TEXT_SECONDARY: Shade = Shade::opaque(0x6E_6F_70);

/// A page's accent button under the pointer (CSS `--accent-hover`).
pub const PAGE_ACCENT_HOVER: Shade = Shade::opaque(0x00_67_DA);

/// The keyboard focus ring round a page control (CSS `--focus-ring`).
pub const PAGE_FOCUS_RING: Shade = ACCENT.with_opacity(0.45);

/// Separators with Increase Contrast on (CSS `--separator` under
/// `prefers-contrast: more`).
pub const PAGE_CONTRAST_SEPARATOR: Shade = Shade::opaque(0xC7_C8_C9);

/// Secondary text with Increase Contrast on (CSS `--text-secondary`
/// under `prefers-contrast: more`).
pub const PAGE_CONTRAST_TEXT_SECONDARY: Shade = Shade::opaque(0x53_54_55);

/// The accent of a private window's pages: a violet, so buttons, rings
/// and focus tell a private window apart (CSS `--accent` on
/// `:root.private`).
pub const PAGE_PRIVATE_ACCENT: Shade = Shade::opaque(0x5A_48_C9);

/// A private page's accent button under the pointer (CSS
/// `--accent-hover` on `:root.private`).
pub const PAGE_PRIVATE_ACCENT_HOVER: Shade = Shade::opaque(0x4E_3D_B8);

/// The focus ring on a private window's pages (CSS `--focus-ring` on
/// `:root.private`).
pub const PAGE_PRIVATE_FOCUS_RING: Shade = PAGE_PRIVATE_ACCENT.with_opacity(0.45);

/// The glow behind the new tab page's clock: none in light appearance,
/// fully clear (CSS `--start-glow` on `.start-page`).
pub const PAGE_START_GLOW: Shade = Shade::black(0.0);

/// The new tab page's glow in a private window (CSS `--start-glow` on
/// `:root.private .start-page`).
pub const PAGE_PRIVATE_START_GLOW: Shade = Shade::opaque(0x5A_48_C9).with_opacity(0.10);

/// The shadow under the new tab page's floating Customise card, the
/// pages' only shadow (CSS `--popover-shadow`).
pub const PAGE_POPOVER_SHADOW: Shade = Shade::black(0.18);

/// The knob of a page switch (CSS `--switch-knob`).
pub const PAGE_SWITCH_KNOB: Shade = Shade::opaque(0xFF_FF_FF);

/// The small shadow under a page switch's knob (CSS
/// `--switch-knob-shadow`).
pub const PAGE_SWITCH_KNOB_SHADOW: Shade = Shade::black(0.25);

// ---------------------------------------------------------------------
// Browser window chrome (decision 55, ADR 0034, "Quiet Graphite"): the
// sidebar, toolbar, page card, address palette and small panels.
// ---------------------------------------------------------------------

/// The browser window's ground: the sidebar and the frame round the page
/// card (`colors::WINDOW`).
pub const CHROME_WINDOW: Shade = Shade::opaque(0xEC_ED_EE);

/// The page card before a page paints (`colors::CARD`).
pub const CHROME_CARD: Shade = Shade::opaque(0xFF_FF_FF);

/// Surfaces that float over the browser window: the suggestion list,
/// popovers, the Glance card; handed to the link hints and zap scripts
/// (`colors::FLOATING`).
pub const CHROME_FLOATING: Shade = Shade::opaque(0xFF_FF_FF);

/// Tab titles and anything read first in the browser window
/// (`colors::TEXT_PRIMARY`).
pub const CHROME_TEXT_PRIMARY: Shade = Shade::opaque(0x1D_1E_20);

/// Labels, symbols, sleeping tabs in the browser window
/// (`colors::TEXT_SECONDARY`).
pub const CHROME_TEXT_SECONDARY: Shade = Shade::opaque(0x6D_70_76);

/// The one-point line that separates chrome surfaces instead of a shadow
/// (`colors::HAIRLINE`).
pub const CHROME_HAIRLINE: Shade = Shade::black(0.09);

/// The selected tab row's fill (`colors::SELECTED_ROW`).
pub const CHROME_SELECTED_ROW: Shade = Shade::opaque(0xFF_FF_FF);

/// Fields, tiles and rows under the pointer in the browser window: the
/// faintest step (`colors::FIELD`).
pub const CHROME_FIELD: Shade = Shade::black(0.045);

/// The accent of a workspace without a colour of its own: the text
/// caret, the keyboard focus and the active pinned tile
/// (`colors::ACCENT`).
pub const CHROME_ACCENT: Shade = Shade::opaque(0x3F_5B_D9);

/// The shadow under a floating chrome surface (`colors::FLOATING_SHADOW`).
pub const CHROME_FLOATING_SHADOW: Shade = Shade::black(0.22);

/// What dims the page behind something that floats over all of it, and
/// marks where a dragged tab would split the page (`colors::SCRIM`).
pub const CHROME_SCRIM: Shade = Shade::black(0.18);

/// The plate under a dark site icon: none in light appearance, where
/// such an icon reads as its site made it, so fully clear
/// (`colors::ICON_PLATE`, CSS `--icon-plate`).
pub const CHROME_ICON_PLATE: Shade = Shade::white(0.0);

/// The faint shade under the toolbar while a page is scrolled
/// (`colors::SCROLL_EDGE`); it fades to clear downwards.
pub const CHROME_SCROLL_EDGE: Shade = Shade::black(0.18);

/// A small panel's switch track while it is off: the chrome's secondary
/// text at 35 % (`colors::PANEL_SWITCH_OFF_TRACK`).
pub const PANEL_SWITCH_OFF_TRACK: Shade = CHROME_TEXT_SECONDARY.with_opacity(0.35);

/// A small panel's switch knob (`colors::PANEL_SWITCH_KNOB`).
pub const PANEL_SWITCH_KNOB: Shade = Shade::opaque(0xFF_FF_FF);

/// A private browser window's ground, in an ink tint so the window is
/// recognised at a glance (`colors::private::WINDOW`).
pub const PRIVATE_CHROME_WINDOW: Shade = Shade::opaque(0xE4_E2_F3);

/// A private browser window's page card (`colors::private::CARD`).
pub const PRIVATE_CHROME_CARD: Shade = Shade::opaque(0xF6_F5_FD);

/// A private browser window's floating surfaces
/// (`colors::private::FLOATING`).
pub const PRIVATE_CHROME_FLOATING: Shade = Shade::opaque(0xFF_FF_FF);

/// A private browser window's accent (`colors::private::ACCENT`).
pub const PRIVATE_CHROME_ACCENT: Shade = Shade::opaque(0x5A_48_C9);
