//! The colour custom properties of wong's pages, written from the two
//! theme files (ADR 0045).
//!
//! `wong-pages.css` holds no colour of its own: where its token section
//! begins it has the line [`MARKER`], and [`assemble`] puts the blocks
//! [`css`] writes there when `internal_pages::page_style_sheet` builds
//! the sheet (once, on first use). Every page that carries the sheet
//! (the linked `wong://` pages, the inlined error and reader pages, the
//! JSON viewer) therefore draws with `theme::dark` and `theme::light`.
//!
//! The blocks mirror the hand-written ones they replaced, rule for rule:
//! light values on `:root`, dark ones under `prefers-color-scheme: dark`,
//! a private window's accent on `:root.private`, Increase Contrast under
//! `prefers-contrast: more`, and the new tab page's glow on
//! `.start-page`. Only the values come from Rust.

use super::shade::Shade;
use super::{dark, light};

/// The line of `wong-pages.css` the generated colour blocks replace.
pub const MARKER: &str = "/* @colour-tokens: written here by ui::design::theme::page_tokens */";

/// One custom property and the shade it takes in each appearance.
struct PageColour {
    property: &'static str,
    dark: Shade,
    light: Shade,
}

/// Shorthand for one table row.
const fn colour(property: &'static str, dark: Shade, light: Shade) -> PageColour {
    PageColour {
        property,
        dark,
        light,
    }
}

/// Every page's colours, declared on `:root`.
const ROOT: [PageColour; 23] = [
    // Surfaces, from back to front: page < card < control.
    colour("--page", dark::WINDOW, light::WINDOW),
    colour("--card", dark::CARD, light::CARD),
    colour("--control", dark::CONTROL, light::CONTROL),
    colour(
        "--control-hover",
        dark::PAGE_CONTROL_HOVER,
        light::PAGE_CONTROL_HOVER,
    ),
    colour("--row-hover", dark::PAGE_ROW_HOVER, light::PAGE_ROW_HOVER),
    colour("--separator", dark::SEPARATOR, light::SEPARATOR),
    colour("--icon-circle", dark::ICON_CIRCLE, light::ICON_CIRCLE),
    colour(
        "--on-icon-circle",
        dark::PAGE_ON_ICON_CIRCLE,
        light::PAGE_ON_ICON_CIRCLE,
    ),
    colour(
        "--icon-plate",
        dark::CHROME_ICON_PLATE,
        light::CHROME_ICON_PLATE,
    ),
    // Text.
    colour("--text", dark::TEXT_PRIMARY, light::TEXT_PRIMARY),
    colour(
        "--text-secondary",
        dark::PAGE_TEXT_SECONDARY,
        light::PAGE_TEXT_SECONDARY,
    ),
    colour("--on-tile", dark::ON_TILE, light::ON_TILE),
    // Accent and semantic colours.
    colour("--accent", dark::ACCENT, light::ACCENT),
    colour(
        "--accent-hover",
        dark::PAGE_ACCENT_HOVER,
        light::PAGE_ACCENT_HOVER,
    ),
    colour("--on-accent", dark::ON_ACCENT, light::ON_ACCENT),
    colour(
        "--focus-ring",
        dark::PAGE_FOCUS_RING,
        light::PAGE_FOCUS_RING,
    ),
    colour("--danger", dark::DANGER, light::DANGER),
    // Controls and the one floating card.
    colour(
        "--popover-shadow",
        dark::PAGE_POPOVER_SHADOW,
        light::PAGE_POPOVER_SHADOW,
    ),
    colour(
        "--switch-knob",
        dark::PAGE_SWITCH_KNOB,
        light::PAGE_SWITCH_KNOB,
    ),
    colour(
        "--switch-knob-shadow",
        dark::PAGE_SWITCH_KNOB_SHADOW,
        light::PAGE_SWITCH_KNOB_SHADOW,
    ),
    // The orchid-to-gold ramp: its first, middle and last tile colour.
    colour("--ramp-orchid", dark::RAMP[0], light::RAMP[0]),
    colour("--ramp-coral", dark::RAMP[4], light::RAMP[4]),
    colour("--ramp-gold", dark::RAMP[10], light::RAMP[10]),
];

/// A private window's pages (`<html class="private">`): only the accent
/// changes (decision 66: no blue or indigo backgrounds).
const PRIVATE: [PageColour; 3] = [
    colour(
        "--accent",
        dark::PAGE_PRIVATE_ACCENT,
        light::PAGE_PRIVATE_ACCENT,
    ),
    colour(
        "--accent-hover",
        dark::PAGE_PRIVATE_ACCENT_HOVER,
        light::PAGE_PRIVATE_ACCENT_HOVER,
    ),
    colour(
        "--focus-ring",
        dark::PAGE_PRIVATE_FOCUS_RING,
        light::PAGE_PRIVATE_FOCUS_RING,
    ),
];

/// Increase Contrast: separators and secondary text one step stronger.
const CONTRAST: [PageColour; 2] = [
    colour(
        "--separator",
        dark::PAGE_CONTRAST_SEPARATOR,
        light::PAGE_CONTRAST_SEPARATOR,
    ),
    colour(
        "--text-secondary",
        dark::PAGE_CONTRAST_TEXT_SECONDARY,
        light::PAGE_CONTRAST_TEXT_SECONDARY,
    ),
];

/// The new tab page's glow behind the clock.
const START: [PageColour; 1] = [colour(
    "--start-glow",
    dark::PAGE_START_GLOW,
    light::PAGE_START_GLOW,
)];

/// The new tab page's glow in a private window.
const PRIVATE_START: [PageColour; 1] = [colour(
    "--start-glow",
    dark::PAGE_PRIVATE_START_GLOW,
    light::PAGE_PRIVATE_START_GLOW,
)];

/// The media query of dark appearance.
const DARK: &str = "(prefers-color-scheme: dark)";

/// Which side of a [`PageColour`] a block declares.
#[derive(Clone, Copy)]
enum Appearance {
    Dark,
    Light,
}

/// One rule declaring `colours` in `appearance` on `selector`, inside the
/// media query `media` when there is one.
fn rule(
    selector: &str,
    media: Option<&str>,
    colours: &[PageColour],
    appearance: Appearance,
) -> String {
    let indent = if media.is_some() { "  " } else { "" };
    let mut text = String::new();
    if let Some(media) = media {
        text.push_str(&format!("@media {media} {{\n"));
    }
    text.push_str(&format!("{indent}{selector} {{\n"));
    for colour in colours {
        let shade = match appearance {
            Appearance::Dark => colour.dark,
            Appearance::Light => colour.light,
        };
        text.push_str(&format!(
            "{indent}  {}: {};\n",
            colour.property,
            shade.css()
        ));
    }
    text.push_str(&format!("{indent}}}\n"));
    if media.is_some() {
        text.push_str("}\n");
    }
    text
}

/// Every colour block of the page style sheet, in cascade order.
pub fn css() -> String {
    let rules = [
        rule(":root", None, &ROOT, Appearance::Light),
        rule(":root", Some(DARK), &ROOT, Appearance::Dark),
        rule(":root.private", None, &PRIVATE, Appearance::Light),
        rule(":root.private", Some(DARK), &PRIVATE, Appearance::Dark),
        rule(
            ":root",
            Some("(prefers-contrast: more)"),
            &CONTRAST,
            Appearance::Light,
        ),
        rule(
            ":root",
            Some("(prefers-contrast: more) and (prefers-color-scheme: dark)"),
            &CONTRAST,
            Appearance::Dark,
        ),
        rule(".start-page", None, &START, Appearance::Light),
        rule(".start-page", Some(DARK), &START, Appearance::Dark),
        rule(
            ":root.private .start-page",
            None,
            &PRIVATE_START,
            Appearance::Light,
        ),
        rule(
            ":root.private .start-page",
            Some(DARK),
            &PRIVATE_START,
            Appearance::Dark,
        ),
    ];
    let header = "/* Colour tokens, written from ui/design/theme/light.rs and dark.rs \
                  (ADR 0045). Change them there. */\n";
    format!("{header}{}", rules.join("\n"))
}

/// `sheet` with the colour blocks in place of its [`MARKER`] line, or in
/// front of it when it has none.
pub fn assemble(sheet: &str) -> String {
    match sheet.split_once(MARKER) {
        Some((before, after)) => format!("{before}{}{after}", css().trim_end()),
        None => format!("{}\n{sheet}", css()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_appearance_declares_every_page_colour() {
        let sheet = css();
        let (light, dark) = sheet
            .split_once("@media (prefers-color-scheme: dark)")
            .expect("a dark block");
        for colour in ROOT {
            assert!(
                light.contains(&format!("{}: {};", colour.property, colour.light.css())),
                "light {}",
                colour.property
            );
            assert!(
                dark.contains(&format!("{}: {};", colour.property, colour.dark.css())),
                "dark {}",
                colour.property
            );
        }
    }

    #[test]
    fn the_blocks_go_where_the_marker_is() {
        let sheet = assemble(&format!("/* head */\n{MARKER}\n.card {{}}\n"));
        assert!(sheet.starts_with("/* head */\n/* Colour tokens"));
        assert!(sheet.ends_with("}\n.card {}\n"));
        assert!(!sheet.contains(MARKER));
    }

    #[test]
    fn a_private_window_and_increase_contrast_have_their_own_blocks() {
        let sheet = css();
        assert!(sheet.contains(&format!(
            ":root.private {{\n  --accent: {};",
            light::PAGE_PRIVATE_ACCENT.css()
        )));
        assert!(sheet.contains(&format!(
            "@media (prefers-contrast: more) and (prefers-color-scheme: dark) {{\n  :root {{\n    --separator: {};",
            dark::PAGE_CONTRAST_SEPARATOR.css()
        )));
        assert!(sheet.contains(".start-page {\n  --start-glow: transparent;\n}"));
    }
}
