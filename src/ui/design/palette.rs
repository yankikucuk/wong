//! The redesign's colour tokens (decisions 64 and 65, ADR 0040), derived
//! from the macOS app LookAway: neutral grey dark surfaces, a calm
//! near-white light mode, one blue accent, a warm orchid-to-gold ramp for
//! navigation tiles. Transient surfaces (R2) use the same tokens in
//! LookAway's shapes (`design::transient`, ADR 0042).
//!
//! These replace the Quiet Graphite tokens of `colors` (ADR 0034) on the
//! surfaces the redesign has reached: the Settings window and its
//! controls first (R1), then panels and popovers (R2) and wong's own
//! dialogs and pages (R3). The browser window itself keeps `colors`; it
//! is not part of the redesign.
//!
//! Elevation comes from fill steps only, never from shadows:
//! [`WINDOW`] < [`CARD`] < [`CONTROL`]. Colour is kept off settings rows
//! (they use neutral grey circles) and saved for navigation (the
//! [`RAMP`]) and previews.
//!
//! Every token is a [`Token`] with a dark and a light [`Shade`], so
//! `Token::color` gives a dynamic `NSColor` that follows the appearance
//! of the view it is drawn in. The values were sampled from LookAway's
//! press-kit screenshots (`lookaway-design.md`, section 4).
//!
//! The dark greys are neutral, like the browser window's own chrome
//! (`colors::WINDOW`, `colors::CARD`, decision 67c): LookAway's measured
//! steps leaned blue-violet; each was replaced by the grey of the same
//! luminance in the chrome's faint cool lean (green one above red, blue
//! three above), so every step and every contrast stayed where it was.
//!
//! The light greys follow the light chrome the same way (`colors::WINDOW`
//! is `#ECEDEE`: green one above red, blue two above). Most of LookAway's
//! light shades already were that neutral; the four that were not (the
//! bluish rim, the pinkish selection, Apple's bluish `#8E8E93` and
//! `#86868B` greys for the icon circle and secondary text) became the
//! grey of the same relative luminance in the chrome's lean. Their
//! contrasts are unchanged, to the hundredth.

use super::colors::{Shade, Token};

/// The window's ground: the content area beside the sidebar.
pub const WINDOW: Token = Token {
    dark: Shade::opaque(0x1F_20_22),
    light: Shade::opaque(0xFF_FF_FF),
};

/// The floating sidebar's tint, laid over the translucent material so
/// the desktop shows through faintly. Not opaque: the material does the
/// rest.
pub const SIDEBAR_TINT: Token = Token {
    dark: Shade {
        opacity: 0.72,
        ..Shade::opaque(0x1C_1D_1F)
    },
    light: Shade {
        opacity: 0.72,
        ..Shade::opaque(0xF9_F9_F9)
    },
};

/// The one-point rim round the floating sidebar and transient surfaces:
/// a light grey line in dark mode, where a shadow would not read.
pub const SIDEBAR_RIM: Token = Token {
    dark: Shade::opaque(0x48_49_4B),
    light: Shade::opaque(0xE1_E2_E3),
};

/// A grouped card of rows, one step above the window.
pub const CARD: Token = Token {
    dark: Shade::opaque(0x26_27_29),
    light: Shade::opaque(0xF7_F7_F7),
};

/// Filled buttons and the pop-up's chevron disc, one step above a card.
pub const CONTROL: Token = Token {
    dark: Shade::opaque(0x36_37_39),
    light: Shade::opaque(0xE4_E4_E4),
};

/// The selected sidebar row: a neutral highlight, never the accent.
pub const SELECTION: Token = Token {
    dark: Shade::opaque(0x2D_2E_30),
    light: Shade::opaque(0xE5_E6_E7),
};

/// The faint outline of the selected sidebar row.
pub const SELECTION_RIM: Token = Token {
    dark: Shade::white(0.07),
    light: Shade::black(0.05),
};

/// The one-point line between rows of a card.
pub const SEPARATOR: Token = Token {
    dark: Shade::opaque(0x30_31_33),
    light: Shade::opaque(0xE6_E6_E8),
};

/// The back/forward capsule at the top of the Settings window.
pub const NAVIGATION_CAPSULE: Token = Token {
    dark: Shade::opaque(0x27_28_2A),
    light: Shade::opaque(0xF4_F4_F6),
};

/// Inside a shortcut recorder: a step below the card it sits on, so the
/// recorder reads as a well.
pub const RECORDER: Token = Token {
    dark: Shade::opaque(0x1F_20_22),
    light: Shade::opaque(0xFF_FF_FF),
};

/// A shortcut recorder's one-point outline.
pub const RECORDER_RIM: Token = Token {
    dark: Shade::white(0.12),
    light: Shade::black(0.12),
};

/// The neutral circle behind a settings row's glyph: colour is kept off
/// settings and saved for navigation.
pub const ICON_CIRCLE: Token = Token {
    dark: Shade::opaque(0x3A_3B_3D),
    light: Shade::opaque(0x8E_8F_90),
};

/// Titles and everything meant to be read first.
pub const TEXT_PRIMARY: Token = Token {
    dark: Shade::white(0.92),
    light: Shade::opaque(0x1D_1D_1F),
};

/// Subtitles, values, help text and sidebar group headers.
pub const TEXT_SECONDARY: Token = Token {
    dark: Shade::opaque(0x9A_9B_9D),
    light: Shade::opaque(0x86_87_88),
};

/// The accent: switches that are on, the chosen tile's ring, links and
/// primary buttons. LookAway's blue, close to the system blue (decision
/// 65/2A); workspace colours stay in the browser window only.
pub const ACCENT: Token = Token {
    dark: Shade::opaque(0x38_7B_F5),
    light: Shade::opaque(0x02_73_F3),
};

/// Text and glyphs on the accent.
pub const ON_ACCENT: Token = Token {
    dark: Shade::opaque(0xFF_FF_FF),
    light: Shade::opaque(0xFF_FF_FF),
};

/// A switch's knob while it is on: tinted towards the accent in dark
/// mode, as LookAway's is.
pub const SWITCH_ON_KNOB: Token = Token {
    dark: Shade::opaque(0xE1_EB_FE),
    light: Shade::opaque(0xFF_FF_FF),
};

/// A switch's track while it is off.
pub const SWITCH_OFF_TRACK: Token = Token {
    dark: Shade::opaque(0x3B_3C_3E),
    light: Shade::opaque(0xDC_DC_DC),
};

/// A switch's knob while it is off.
pub const SWITCH_OFF_KNOB: Token = Token {
    dark: Shade::opaque(0xE2_E2_E3),
    light: Shade::opaque(0xFF_FF_FF),
};

/// Destructive words ("Remove All Website Data…") on a filled button.
pub const DANGER: Token = Token {
    dark: Shade::opaque(0xFF_45_3A),
    light: Shade::opaque(0xFF_3B_30),
};

/// One step of the navigation ramp: the colour at the top of a tile and
/// the slightly darker one at its bottom, the same in both appearances.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RampStep {
    pub top: Shade,
    pub bottom: Shade,
}

impl RampStep {
    /// A step whose bottom is about 8 % darker than its top, the way
    /// LookAway's tiles shade.
    const fn from_top(hex: u32) -> RampStep {
        let top = Shade::opaque(hex);
        RampStep {
            top,
            bottom: Shade {
                red: darker(top.red),
                green: darker(top.green),
                blue: darker(top.blue),
                opacity: 1.0,
            },
        }
    }
}

/// A channel 8 % darker (integer arithmetic so it can run in a `const`).
const fn darker(channel: u8) -> u8 {
    ((channel as u16 * 92) / 100) as u8
}

/// The twelve-step warm ramp, orchid to gold, that colours navigation
/// tiles in order (the Settings sidebar). It echoes LookAway's icon and
/// reads as one brand colour rather than a rainbow.
pub const RAMP: [RampStep; 12] = [
    RampStep::from_top(0xD7_71_D1),
    RampStep::from_top(0xE8_60_BA),
    RampStep::from_top(0xE5_5D_A5),
    RampStep::from_top(0xE5_63_91),
    RampStep::from_top(0xE7_69_7F),
    RampStep::from_top(0xE6_72_6F),
    RampStep::from_top(0xE7_78_65),
    RampStep::from_top(0xE8_7D_59),
    RampStep::from_top(0xE7_88_4E),
    RampStep::from_top(0xEA_9B_39),
    RampStep::from_top(0xEA_AB_37),
    RampStep::from_top(0xD6_B5_4B),
];

/// The ramp step for item `position` of `count` items, spread over the
/// whole ramp so the first item is orchid and the last gold, whatever
/// the count.
pub fn ramp_step(position: usize, count: usize) -> RampStep {
    let last = RAMP.len() - 1;
    if count <= 1 {
        return RAMP[0];
    }
    let index = (position.min(count - 1) * last + (count - 1) / 2) / (count - 1);
    RAMP[index.min(last)]
}

/// The foot of the wallpaper behind a choice tile's miniature (the
/// Settings window's tab layout and density tiles): a deep indigo under
/// the ramp's orchid, LookAway's wallpaper. Pictures only; transient
/// surfaces never take a blue fill (decision 66, ADR 0042).
pub const WALLPAPER_FOOT: Shade = Shade::opaque(0x18_31_7A);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_rises_from_window_to_card_to_control_in_dark_mode() {
        let lightness =
            |shade: Shade| u32::from(shade.red) + u32::from(shade.green) + u32::from(shade.blue);
        assert!(lightness(WINDOW.dark) < lightness(CARD.dark));
        assert!(lightness(CARD.dark) < lightness(CONTROL.dark));
    }

    /// How far apart a shade's channels are: 0 for a pure grey.
    fn channel_spread(shade: Shade) -> u8 {
        let highest = shade.red.max(shade.green).max(shade.blue);
        let lowest = shade.red.min(shade.green).min(shade.blue);
        highest - lowest
    }

    /// Decision 67c: dark mode is as neutral as the browser window's own
    /// chrome. No dark grey of the palette leans further from pure grey
    /// than the chrome's surfaces do.
    #[test]
    fn dark_surfaces_are_as_neutral_as_the_browser_window() {
        use super::super::colors;
        let chrome_spread = [colors::WINDOW, colors::CARD, colors::FLOATING]
            .into_iter()
            .map(|token| channel_spread(token.dark))
            .max()
            .expect("the chrome has surfaces");
        for token in [
            WINDOW,
            SIDEBAR_TINT,
            SIDEBAR_RIM,
            CARD,
            CONTROL,
            SELECTION,
            SEPARATOR,
            NAVIGATION_CAPSULE,
            RECORDER,
            ICON_CIRCLE,
            TEXT_SECONDARY,
            SWITCH_OFF_TRACK,
        ] {
            assert!(
                channel_spread(token.dark) <= chrome_spread,
                "{token:?} should be a neutral grey like the browser window"
            );
        }
    }

    /// Whether a shade leans the way the browser window's light chrome
    /// does (`#ECEDEE`), or not at all: red never above green, green
    /// never above blue. A warm or magenta grey fails.
    fn leans_like_the_light_chrome(shade: Shade) -> bool {
        shade.red <= shade.green && shade.green <= shade.blue
    }

    /// Light mode is as neutral as the browser window's own light chrome:
    /// no light grey of the palette leans further from pure grey than the
    /// chrome's surfaces, nor towards another hue than they do.
    #[test]
    fn light_surfaces_are_as_neutral_as_the_browser_window() {
        use super::super::colors;
        let chrome_spread = [colors::WINDOW, colors::CARD, colors::FLOATING]
            .into_iter()
            .map(|token| channel_spread(token.light))
            .max()
            .expect("the chrome has surfaces");
        for token in [
            WINDOW,
            SIDEBAR_TINT,
            SIDEBAR_RIM,
            CARD,
            CONTROL,
            SELECTION,
            SEPARATOR,
            NAVIGATION_CAPSULE,
            RECORDER,
            ICON_CIRCLE,
            TEXT_PRIMARY,
            TEXT_SECONDARY,
            SWITCH_OFF_TRACK,
            SWITCH_OFF_KNOB,
        ] {
            assert!(
                channel_spread(token.light) <= chrome_spread
                    && leans_like_the_light_chrome(token.light),
                "{token:?} should be a neutral grey like the light browser window"
            );
        }
    }

    /// Making the light greys neutral kept LookAway's elevation: the
    /// window is white, a card one step darker, a control another.
    #[test]
    fn elevation_falls_from_window_to_card_to_control_in_light_mode() {
        let lightness =
            |shade: Shade| u32::from(shade.red) + u32::from(shade.green) + u32::from(shade.blue);
        assert!(lightness(WINDOW.light) > lightness(CARD.light));
        assert!(lightness(CARD.light) > lightness(CONTROL.light));
    }

    #[test]
    fn the_ramp_runs_from_orchid_to_gold_and_darkens_downwards() {
        assert_eq!(RAMP[0].top, Shade::opaque(0xD7_71_D1));
        assert_eq!(RAMP[11].top, Shade::opaque(0xD6_B5_4B));
        for step in RAMP {
            assert!(step.bottom.red <= step.top.red);
            assert!(step.bottom.green <= step.top.green);
            assert!(step.bottom.blue <= step.top.blue);
        }
    }

    #[test]
    fn ramp_steps_spread_over_the_whole_ramp() {
        assert_eq!(ramp_step(0, 8), RAMP[0]);
        assert_eq!(ramp_step(7, 8), RAMP[11]);
        assert_eq!(ramp_step(0, 1), RAMP[0]);
        assert_eq!(ramp_step(11, 12), RAMP[11]);
        // Items beyond the count stay on the last step.
        assert_eq!(ramp_step(20, 8), RAMP[11]);
        // Neighbouring items never share a step while there are fewer
        // items than steps.
        let steps: Vec<_> = (0..8).map(|position| ramp_step(position, 8)).collect();
        for pair in steps.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
    }
}
