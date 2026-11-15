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
}

/// Corner radii, from the window's corner inwards.
pub mod radius {
    use super::space;

    /// The window's own corner on macOS 27. AppKit has no API for it; it
    /// was measured from screenshots (ADR 0029).
    pub const WINDOW: f64 = 16.0;
    /// Floating surfaces (`design::surface`: the address palette and its
    /// suggestions) and large glass inside the window (the tab switcher,
    /// link previews): as round as the window.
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
        ] {
            assert_eq!(value % 4.0, 0.0, "{value} is off the grid");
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
