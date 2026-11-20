//! Workspace themes (project decision 42), like Zen's gradient generator:
//! a gradient of up to three colours over the window background while the
//! workspace is shown, at the strength the user picks.
//!
//! A theme replaces the single tint colour of decision 39 when set. Pure
//! and tested; `browser_window::theme_panel` edits it and `window_layout`
//! draws it.

use serde::{Deserialize, Serialize};

/// Most colours in one gradient.
pub const MAXIMUM_COLORS: usize = 3;
/// The faintest a theme's tint can be, in percent.
pub const MINIMUM_INTENSITY: u8 = 10;
/// The strongest a theme's tint can be, in percent.
pub const MAXIMUM_INTENSITY: u8 = 100;
/// The strength a theme made from a preset starts at.
const DEFAULT_INTENSITY: u8 = 60;

/// A workspace's gradient.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Theme {
    /// "#RRGGBB" colours, one to three, from the strong end.
    pub colors: Vec<String>,
    /// 10–100: how strongly the gradient shows.
    pub intensity: u8,
}

/// A ready-made theme for the panel.
pub struct Preset {
    /// A colour word, the same in every language.
    pub name: &'static str,
    /// "#RRGGBB" colours, from the strong end.
    pub colors: &'static [&'static str],
}

/// Ready-made gradients; names are colour words, not translated.
pub const PRESETS: [Preset; 8] = [
    Preset {
        name: "Sunset",
        colors: &["#FF6B6B", "#FFB347", "#FFD56B"],
    },
    Preset {
        name: "Ocean",
        colors: &["#2E86DE", "#48C9B0"],
    },
    Preset {
        name: "Forest",
        colors: &["#2ECC71", "#16A085", "#0B5345"],
    },
    Preset {
        name: "Lavender",
        colors: &["#A29BFE", "#E0AAFF"],
    },
    Preset {
        name: "Rose",
        colors: &["#FF7EB3", "#FF758C"],
    },
    Preset {
        name: "Aurora",
        colors: &["#00C9A7", "#845EC2", "#2C73D2"],
    },
    Preset {
        name: "Ember",
        colors: &["#E74C3C", "#8E44AD"],
    },
    Preset {
        name: "Graphite",
        colors: &["#95A5A6", "#2C3E50"],
    },
];

impl Theme {
    /// The theme of `preset`, at the default strength.
    pub fn from_preset(preset: &Preset) -> Theme {
        Theme {
            colors: preset
                .colors
                .iter()
                .map(|color| (*color).to_string())
                .collect(),
            intensity: DEFAULT_INTENSITY,
        }
    }

    /// Keeps only valid colours (at most three) and a strength in range;
    /// `None` when no colour is left.
    pub fn sanitized(self) -> Option<Theme> {
        let colors: Vec<String> = self
            .colors
            .into_iter()
            .filter(|color| parse_hex(color).is_some())
            .map(|color| color.to_ascii_uppercase())
            .take(MAXIMUM_COLORS)
            .collect();
        (!colors.is_empty()).then(|| Theme {
            colors,
            intensity: self.intensity.clamp(MINIMUM_INTENSITY, MAXIMUM_INTENSITY),
        })
    }

    /// The colours as 0–1 components.
    pub fn components(&self) -> Vec<(f64, f64, f64)> {
        self.colors
            .iter()
            .filter_map(|color| parse_hex(color))
            .collect()
    }

    /// Opacity at the strong and the faint end of the gradient.
    pub fn opacities(&self) -> (f64, f64) {
        let strength = f64::from(self.intensity) / 100.0;
        (0.55 * strength, 0.12 * strength)
    }
}

/// "#RRGGBB" (or "RRGGBB") as 0–1 components.
pub fn parse_hex(color: &str) -> Option<(f64, f64, f64)> {
    let digits = color.strip_prefix('#').unwrap_or(color);
    if digits.len() != 6 || !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&digits[range], 16)
            .ok()
            .map(|value| f64::from(value) / 255.0)
    };
    Some((channel(0..2)?, channel(2..4)?, channel(4..6)?))
}

/// 0–1 components as "#RRGGBB".
pub fn to_hex(red: f64, green: f64, blue: f64) -> String {
    let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", byte(red), byte(green), byte(blue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_round_trip_through_hex() {
        assert_eq!(parse_hex("#FF8000"), Some((1.0, 128.0 / 255.0, 0.0)));
        assert_eq!(parse_hex("ff8000"), parse_hex("#FF8000"));
        assert_eq!(parse_hex("#FF80"), None);
        assert_eq!(parse_hex("#GG0000"), None);
        assert_eq!(to_hex(1.0, 128.0 / 255.0, 0.0), "#FF8000");
        assert_eq!(to_hex(2.0, -1.0, 0.5), "#FF0080");
    }

    #[test]
    fn themes_are_cleaned() {
        let theme = Theme {
            colors: vec![
                "#ff0000".into(),
                "bad".into(),
                "#00FF00".into(),
                "#0000FF".into(),
                "#FFFFFF".into(),
            ],
            intensity: 250,
        };
        let clean = theme.sanitized().unwrap();
        assert_eq!(clean.colors, vec!["#FF0000", "#00FF00", "#0000FF"]);
        assert_eq!(clean.intensity, MAXIMUM_INTENSITY);
        let empty = Theme {
            colors: vec!["nope".into()],
            intensity: 50,
        };
        assert!(empty.sanitized().is_none());
    }

    #[test]
    fn presets_are_valid_and_strength_scales_opacity() {
        for preset in &PRESETS {
            let theme = Theme::from_preset(preset);
            assert_eq!(theme.clone().sanitized(), Some(theme));
        }
        let mut theme = Theme::from_preset(&PRESETS[0]);
        theme.intensity = 100;
        assert_eq!(theme.opacities(), (0.55, 0.12));
    }
}
