//! The test that keeps every colour in the two theme files (ADR 0045).
//!
//! It reads every text file under `src/` and fails on anything that
//! writes a colour value: a CSS hex colour (`#` and three to eight hex
//! digits), `rgb(…)`, `rgba(…)`, `hsl(…)`, an `NSColor` built from
//! components (`colorWithSRGBRed…`, `colorWithWhite…`, …), a literal
//! opacity given to `colorWithAlphaComponent`, `whiteColor()` and
//! `blackColor()`, a `Shade` built outside the theme, or a Rust hex
//! number of exactly six digits (`0xRRGGBB`).
//!
//! [`SKIPPED_FILES`] and [`ALLOWED`] are the whole allow-list; each entry
//! says why. Named system colours (`systemRedColor`, `clearColor`, …)
//! are not values and stay allowed: they follow the user's system
//! settings, or are fully clear.

use std::path::{Path, PathBuf};

/// Files the test does not read, and why.
const SKIPPED_FILES: [(&str, &str); 5] = [
    ("ui/design/theme/dark.rs", "the dark colour table itself"),
    ("ui/design/theme/light.rs", "the light colour table itself"),
    (
        "ui/design/theme/shade.rs",
        "the colour type: its constructors, its NSColor conversion and the helper for colours the user picked",
    ),
    (
        "ui/design/theme/stray_colours.rs",
        "this test, which spells out the patterns it looks for",
    ),
    (
        "model/workspace_themes.rs",
        "user data: the workspace theme presets the user picks from, and the tests of their hex parsing",
    ),
];

/// Single uses the test lets through: (file, the text on the line, why).
const ALLOWED: [(&str, &str, &str); 2] = [
    (
        "ui/settings_window/layout.rs",
        "NSColor::blackColor().setFill()",
        "an image mask for the sidebar material: only its alpha counts, it is never seen",
    ),
    (
        "ui/browser_window/page_scroll.rs",
        "colorWithAlphaComponent(0.0)",
        "the fully clear end of the scroll edge's fade, not a colour",
    ),
];

/// `NSColor` constructors that take colour components.
const COMPONENT_CONSTRUCTORS: [&str; 10] = [
    "colorWithSRGBRed",
    "colorWithRed",
    "colorWithWhite",
    "colorWithCalibrated",
    "colorWithDevice",
    "colorWithHue",
    "colorWithDisplayP3",
    "colorWithGenericGamma",
    "colorWithCGColor",
    "colorWithCIColor",
];

/// Text that always writes a colour value outside the theme files.
const VALUE_MARKERS: [&str; 7] = [
    "Shade::opaque(",
    "Shade::white(",
    "Shade::black(",
    "Shade {",
    ".with_opacity(",
    "whiteColor()",
    "blackColor()",
];

/// CSS colour functions; a bare quoted one (`"rgb("`) is a test looking
/// for colours, not a colour.
const CSS_FUNCTIONS: [&str; 4] = ["rgb(", "rgba(", "hsl(", "hsla("];

/// Every file under `directory`, depth first.
fn files_under(directory: &Path, found: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(directory).expect("src/ can be read");
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            files_under(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// Whether `line` has a CSS hex colour: `#` and 3, 4, 6 or 8 hex digits
/// that end the word. `&#305;` (an HTML character reference) is not one.
fn has_css_hex_colour(line: &str) -> bool {
    line.match_indices('#').any(|(index, _)| {
        if line[..index].ends_with('&') {
            return false;
        }
        let rest = &line[index + 1..];
        let digits = rest
            .chars()
            .take_while(|character| character.is_ascii_hexdigit())
            .count();
        let ends_word = rest[digits..]
            .chars()
            .next()
            .is_none_or(|character| !character.is_ascii_alphanumeric() && character != '_');
        matches!(digits, 3 | 4 | 6 | 8) && ends_word
    })
}

/// Whether `line` has a Rust hex number of exactly six digits, a colour
/// written as `0xRRGGBB` (`0x1F_20_22`). Longer ones are hashes and tags.
fn has_colour_hex_number(line: &str) -> bool {
    line.match_indices("0x").any(|(index, _)| {
        let starts_word = line[..index]
            .chars()
            .next_back()
            .is_none_or(|character| !character.is_ascii_alphanumeric() && character != '_');
        let digits = line[index + 2..]
            .chars()
            .take_while(|character| character.is_ascii_hexdigit() || *character == '_')
            .filter(char::is_ascii_hexdigit)
            .count();
        starts_word && digits == 6
    })
}

/// Whether `line` uses a CSS colour function other than as a bare quoted
/// pattern.
fn has_css_function(line: &str) -> bool {
    CSS_FUNCTIONS.iter().any(|function| {
        line.match_indices(function).any(|(index, _)| {
            let before = line[..index]
                .chars()
                .next_back()
                .is_some_and(|character| character.is_ascii_alphabetic());
            let quoted =
                line[..index].ends_with('"') && line[index + function.len()..].starts_with('"');
            !before && !quoted
        })
    })
}

/// What on `line` of a Rust file (`is_rust`) or another text file writes
/// a colour, if anything.
fn colour_on(line: &str, is_rust: bool) -> Option<&'static str> {
    if has_css_hex_colour(line) {
        return Some("a CSS hex colour");
    }
    if has_css_function(line) {
        return Some("a CSS colour function");
    }
    if is_rust && has_colour_hex_number(line) {
        return Some("a six-digit hex number");
    }
    if COMPONENT_CONSTRUCTORS
        .iter()
        .any(|constructor| line.contains(constructor))
    {
        return Some("an NSColor built from components");
    }
    if line
        .match_indices("colorWithAlphaComponent(")
        .any(|(index, _)| {
            line[index + "colorWithAlphaComponent(".len()..]
                .chars()
                .next()
                .is_some_and(|character| character.is_ascii_digit())
        })
    {
        return Some("a literal opacity");
    }
    VALUE_MARKERS
        .iter()
        .find(|marker| line.contains(*marker))
        .map(|_| "a colour value or a fixed white or black")
}

#[test]
fn no_colour_is_written_outside_the_theme_files() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    files_under(&source, &mut files);
    let mut stray = Vec::new();
    let mut read = 0;
    for path in files {
        let relative = path
            .strip_prefix(&source)
            .expect("under src/")
            .to_string_lossy()
            .replace('\\', "/");
        if SKIPPED_FILES
            .iter()
            .any(|(skipped, _)| relative == *skipped)
        {
            continue;
        }
        // Text files only: sources, style sheets, scripts, pages.
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        read += 1;
        for (number, line) in text.lines().enumerate() {
            let Some(kind) = colour_on(line, relative.ends_with(".rs")) else {
                continue;
            };
            let allowed = ALLOWED
                .iter()
                .any(|(file, needle, _)| relative == *file && line.contains(needle));
            if !allowed {
                stray.push(format!(
                    "src/{relative}:{}: {kind}: {}",
                    number + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(read > 100, "only {read} files were read");
    assert!(
        stray.is_empty(),
        "colours belong in src/ui/design/theme/dark.rs and light.rs (ADR 0045):\n{}",
        stray.join("\n")
    );
}

/// The allow-list stays short and every entry still matches something,
/// so a stale entry cannot hide a future colour.
#[test]
fn every_allowed_entry_is_still_needed() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for (file, needle, _) in ALLOWED {
        let text = std::fs::read_to_string(source.join(file)).expect("the allowed file exists");
        assert!(text.contains(needle), "{file} no longer has {needle}");
    }
    for (file, _) in SKIPPED_FILES {
        assert!(source.join(file).is_file(), "{file} is gone");
    }
}

#[test]
fn the_patterns_find_colours_and_leave_other_text_alone() {
    for line in [
        "color: #fff;",
        "background: #1f2022;",
        "box-shadow: 0 0 1px rgba(0, 0, 0, 0.2);",
        "let c = NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 0.0, 0.0, 1.0);",
        "const X: u32 = 0x1F_20_22;",
        "light: Shade::white(0.5),",
        "color.colorWithAlphaComponent(0.4)",
        "NSColor::whiteColor().setFill();",
    ] {
        assert!(colour_on(line, true).is_some(), "{line}");
    }
    for line in [
        "#[cfg(test)]",
        "decode_entities(\"&#305;\")",
        "for marker in [\"rgb(\", \"rgba(\", \"hsl(\"] {",
        "let key = 0x31;",
        "color: var(--text);",
        "color.colorWithAlphaComponent(opacity)",
        "NSColor::clearColor()",
        "see #12 for why",
        "const TAG: isize = 0x0057_4F4E;",
    ] {
        assert!(colour_on(line, true).is_none(), "{line}");
    }
}
