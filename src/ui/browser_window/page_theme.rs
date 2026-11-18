//! The colour tokens as a page script can use them (decision 55, ADR
//! 0034, the sweep).
//!
//! Two of wong's scripts draw over web pages: the link hints and the zap
//! picker. They held colours of their own (a yellow label, a red
//! outline). Now wong hands each call the tokens of the window it runs
//! in, for both appearances, and the script picks the set that matches
//! `prefers-color-scheme`, which a web view answers from its window's
//! appearance. The scripts write no colour themselves; a test in this
//! module keeps it that way.

use serde_json::{Value, json};

use crate::ui::design::colors::{self, Shade, Surfaces, Token};

/// The name of the argument a script receives the theme in.
pub const ARGUMENT: &str = "theme";

/// The colours a script may ask for, by the name it uses.
fn tokens(surfaces: Surfaces) -> [(&'static str, Token); 8] {
    [
        ("floating", surfaces.floating),
        ("card", surfaces.card),
        ("text", colors::TEXT_PRIMARY),
        ("secondary", colors::TEXT_SECONDARY),
        ("hairline", colors::HAIRLINE),
        ("accent", surfaces.accent),
        ("scrim", colors::SCRIM),
        ("shadow", colors::FLOATING_SHADOW),
    ]
}

/// The theme of a window drawn with `surfaces`, as JSON text:
/// `{"light": {"floating": "<css colour>", …}, "dark": {…}}`.
pub fn json_text(surfaces: Surfaces) -> String {
    let set = |shade_of: fn(&Token) -> Shade| -> Value {
        Value::Object(
            tokens(surfaces)
                .iter()
                .map(|(name, token)| ((*name).to_string(), Value::String(shade_of(token).css())))
                .collect(),
        )
    };
    json!({ "light": set(|token| token.light), "dark": set(|token| token.dark) }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPTS: [(&str, &str); 2] = [
        ("link_hints.js", include_str!("assets/link_hints.js")),
        ("zap.js", include_str!("assets/zap.js")),
    ];

    #[test]
    fn the_theme_carries_both_appearances_of_the_windows_tokens() {
        let theme: Value = serde_json::from_str(&json_text(Surfaces::STANDARD)).unwrap();
        assert_eq!(theme["light"]["floating"], colors::FLOATING.light.css());
        assert_eq!(theme["dark"]["floating"], colors::FLOATING.dark.css());
        assert_eq!(theme["dark"]["accent"], colors::ACCENT.dark.css());
        let private: Value = serde_json::from_str(&json_text(Surfaces::PRIVATE)).unwrap();
        assert_eq!(
            private["dark"]["accent"],
            colors::private::ACCENT.dark.css()
        );
        assert_eq!(private["light"]["card"], colors::private::CARD.light.css());
    }

    /// A script reads a colour as `colours.<name>`; every name must be
    /// one wong sends.
    #[test]
    fn the_scripts_ask_only_for_colours_wong_sends() {
        let names: Vec<&str> = tokens(Surfaces::STANDARD)
            .iter()
            .map(|(name, _)| *name)
            .collect();
        for (file, script) in SCRIPTS {
            let mut used = 0;
            for part in script.split("colours.").skip(1) {
                let name: String = part
                    .chars()
                    .take_while(|character| character.is_ascii_alphabetic())
                    .collect();
                assert!(
                    names.contains(&name.as_str()),
                    "{file} asks for the colour {name}, which wong does not send"
                );
                used += 1;
            }
            assert!(used >= 3, "{file} should draw with the theme");
        }
    }

    #[test]
    fn the_scripts_write_no_colour_themselves() {
        for (file, script) in SCRIPTS {
            for line in script.lines() {
                let code = line.split("//").next().unwrap_or_default();
                for marker in ["rgb(", "rgba(", "hsl("] {
                    assert!(!code.contains(marker), "{file} writes a colour: {line}");
                }
                // `#` followed by three or more hexadecimal digits.
                for part in code.split('#').skip(1) {
                    let digits = part
                        .chars()
                        .take_while(|character| character.is_ascii_hexdigit())
                        .count();
                    assert!(digits < 3, "{file} writes a colour: {line}");
                }
            }
        }
    }
}
