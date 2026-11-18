//! Design tokens: the numbers the interface is built from.
//!
//! Values are in points. They follow Apple's Human Interface Guidelines
//! for macOS: an 8 point grid with 4 point half steps, the macOS text
//! styles, and corners that are concentric with the window's (an inner
//! corner's radius is the outer radius minus the space between them).

/// Spacing: gaps between controls, padding inside surfaces, insets.
pub mod space {
    /// Between lines that belong together (a title and its subtitle,
    /// rows of one list).
    pub const HAIRLINE: f64 = 2.0;
    /// Inside compact controls; between a symbol and its text.
    pub const EXTRA_SMALL: f64 = 4.0;
    /// Inner padding between the 4 and 8 steps (tab strip, compact
    /// buttons; decision 50). The only step on the 2-point half grid.
    pub const TIGHT: f64 = 6.0;
    /// Between controls in a row; padding of small surfaces.
    pub const SMALL: f64 = 8.0;
    /// Between rows of a form or blocks of a panel.
    pub const MEDIUM: f64 = 12.0;
    /// Padding of panels and windows' content.
    pub const LARGE: f64 = 16.0;
    /// Between sections of a window.
    pub const EXTRA_LARGE: f64 = 24.0;
    /// Around a window's main content when it stands alone (welcome,
    /// empty states).
    pub const HUGE: f64 = 32.0;

    /// Inside a grouped card: from the card's edge to a row's text, and
    /// the gap between cards that follow each other without a header
    /// (ADR 0040). On the 2-point half grid, as LookAway measures.
    pub const CARD_INSET: f64 = 10.0;
    /// The side margins of a settings pane and the space between groups
    /// of the sidebar (ADR 0040).
    pub const PANE_MARGIN: f64 = 20.0;
    /// Above a section header outside a card (ADR 0040): generous, so a
    /// pane breathes between its sections.
    pub const SECTION_GAP: f64 = 28.0;
}

/// Corner radii, from the window's corner inwards.
pub mod radius {
    use super::space;

    /// The window's own corner on macOS 27. AppKit has no API for it; it
    /// was measured from screenshots (ADR 0029).
    pub const WINDOW: f64 = 16.0;
    /// Floating surfaces (`design::surface`: the address palette and its
    /// suggestions, the tab switcher, link previews, the find bar): as
    /// round as the window.
    pub const OVERLAY: f64 = WINDOW;
    /// Panels and popovers (library, find bar).
    pub const PANEL: f64 = 12.0;
    /// The page card, inset `space::SMALL` from the window edge, so its
    /// corner is concentric with the window's.
    pub const CARD: f64 = WINDOW - space::SMALL;
    /// Small surfaces: hints, buttons, tab pills.
    pub const CONTROL: f64 = 8.0;
    /// Rows in lists (sidebar tabs, folders): a little softer than
    /// controls (decision 50).
    pub const ROW: f64 = 10.0;
    /// The address field's surface (decision 50).
    pub const FIELD: f64 = PANEL;
    /// Key labels ("esc", "↩"): the smallest outlined shape.
    pub const KEY: f64 = 5.0;

    /// A 24-point navigation icon tile (ADR 0040).
    pub const ICON_TILE: f64 = 6.0;
    /// Filled buttons (ADR 0040).
    pub const BUTTON: f64 = 7.0;
    /// Thumbnail choice tiles (ADR 0040).
    pub const THUMBNAIL: f64 = 8.0;
    /// The selected row of the floating sidebar (ADR 0040).
    pub const SELECTION: f64 = 10.0;
    /// A grouped card of settings rows (ADR 0040).
    pub const GROUPED_CARD: f64 = 12.0;
    /// The floating, inset sidebar of the Settings window (ADR 0040).
    pub const FLOATING_SIDEBAR: f64 = 18.0;
    /// Menu-bar-style popovers and heads-up cards on glass (ADR 0040).
    /// Defined for the glass round (R2), which is the first to use it.
    #[allow(dead_code)]
    pub const POPOVER: f64 = 24.0;

    /// A capsule: half the height of the shape it rounds.
    pub fn capsule(height: f64) -> f64 {
        height / 2.0
    }
}

/// Type sizes, the macOS text styles.
pub mod type_size {
    /// Welcome and empty-state headings.
    pub const LARGE_TITLE: f64 = 26.0;
    /// Section headings in a window.
    pub const TITLE_2: f64 = 17.0;
    /// Body text, tab titles, rows. Also the headline size (in semibold).
    pub const BODY: f64 = 13.0;
    /// Secondary rows and entries.
    pub const CALLOUT: f64 = 12.0;
    /// Section labels, captions, notes.
    pub const CAPTION: f64 = 11.0;

    /// Full-screen moments: the new tab page's clock, empty states
    /// (ADR 0040; bold, numerals in SF Pro Rounded). The clock's style
    /// sheet declares it (a test keeps them equal); native views use it
    /// from the third round (R3).
    #[allow(dead_code)]
    pub const DISPLAY: f64 = 44.0;
    /// Big counters on glass (ADR 0040; bold, SF Pro Rounded). Defined
    /// for the glass round (R2).
    #[allow(dead_code)]
    pub const NUMERAL: f64 = 34.0;
    /// A pane's or panel's title (ADR 0040; bold).
    pub const TITLE: f64 = 15.0;
    /// Help paragraphs under a setting (ADR 0040; secondary colour).
    pub const FOOTNOTE: f64 = 12.0;
}

/// SF Symbol point sizes.
pub mod symbol_size {
    /// Inside pills and tiles (pin, close).
    pub const EXTRA_SMALL: f64 = 9.0;
    /// In rows next to caption or callout text (speaker, add, workspace).
    pub const SMALL: f64 = 11.0;
    /// In buttons next to body text.
    pub const MEDIUM: f64 = 13.0;
    /// Toolbar and sidebar control buttons.
    pub const LARGE: f64 = 14.0;
    /// Icons that lead a paragraph (welcome tips).
    pub const EXTRA_LARGE: f64 = 18.0;
    /// The large symbol that illustrates a welcome page.
    pub const ILLUSTRATION: f64 = 44.0;
}

/// Sizes of controls that must line up wherever they appear.
pub mod control_size {
    use super::super::density::pick;

    /// Width and height of an icon button (toolbar, sidebar, cards): 32
    /// since decision 50 (28 read as cramped), 28 in Compact density.
    pub fn icon_button() -> f64 {
        pick(32.0, 28.0)
    }

    /// Height of the address field's surface (decision 50); 28 in Compact.
    pub fn field() -> f64 {
        pick(34.0, 28.0)
    }
}

// Corners shrink from the window inwards, so nested shapes stay concentric.
const _: () = assert!(radius::OVERLAY <= radius::WINDOW);
const _: () = assert!(radius::PANEL < radius::OVERLAY);
const _: () = assert!(radius::CARD <= radius::PANEL);
const _: () = assert!(radius::CONTROL <= radius::CARD);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_is_on_the_four_point_grid() {
        // `TIGHT` (6) is the one deliberate half step.
        assert_eq!(space::TIGHT % 2.0, 0.0);
        for value in [
            space::EXTRA_SMALL,
            space::SMALL,
            space::MEDIUM,
            space::LARGE,
            space::EXTRA_LARGE,
            space::HUGE,
            space::PANE_MARGIN,
            space::SECTION_GAP,
        ] {
            assert_eq!(value % 4.0, 0.0, "{value} is off the grid");
        }
        // The card inset is LookAway's measured 10, on the half grid.
        assert_eq!(space::CARD_INSET % 2.0, 0.0);
    }

    #[test]
    fn the_new_tab_clock_uses_the_display_size() {
        let style_sheet = include_str!("../../services/internal_pages/assets/start-options.css");
        assert!(style_sheet.contains(&format!("font-size: {}px;", type_size::DISPLAY)));
    }

    #[test]
    fn the_redesign_radii_grow_from_tile_to_popover() {
        let radii = [
            radius::KEY,
            radius::ICON_TILE,
            radius::BUTTON,
            radius::THUMBNAIL,
            radius::SELECTION,
            radius::GROUPED_CARD,
            radius::FLOATING_SIDEBAR,
            radius::POPOVER,
        ];
        for pair in radii.windows(2) {
            assert!(pair[0] < pair[1], "{pair:?}");
        }
    }

    #[test]
    fn a_capsule_is_half_as_round_as_it_is_high() {
        assert_eq!(radius::capsule(32.0), 16.0);
    }

    /// The internal pages' style sheet declares the tokens again as CSS
    /// custom properties; this keeps both in step.
    #[test]
    fn the_internal_pages_use_the_same_tokens() {
        let style_sheet = include_str!("../../services/internal_pages/assets/style.css");
        let expected = [
            ("--space-hairline", space::HAIRLINE),
            ("--space-extra-small", space::EXTRA_SMALL),
            ("--space-small", space::SMALL),
            ("--space-medium", space::MEDIUM),
            ("--space-large", space::LARGE),
            ("--space-extra-large", space::EXTRA_LARGE),
            ("--space-huge", space::HUGE),
            ("--radius-overlay", radius::OVERLAY),
            ("--radius-panel", radius::PANEL),
            ("--radius-card", radius::CARD),
            ("--radius-control", radius::CONTROL),
            ("--type-large-title", type_size::LARGE_TITLE),
            ("--type-title-2", type_size::TITLE_2),
            ("--type-body", type_size::BODY),
            ("--type-callout", type_size::CALLOUT),
            ("--type-caption", type_size::CAPTION),
        ];
        for (property, value) in expected {
            let declaration = format!("{property}: {value}px;");
            assert!(
                style_sheet.contains(&declaration),
                "style.css should declare `{declaration}`"
            );
        }
    }
}
