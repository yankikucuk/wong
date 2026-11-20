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
//! (`colors::WINDOW`, `colors::CARD`, decision 67c), and so are the light
//! ones (ADR 0040, "neutral light greys"): LookAway's measured steps that
//! leaned blue-violet or pink became the grey of the same luminance in
//! the chrome's faint cool lean, so every step and contrast stayed.
//!
//! The values live in `theme/dark.rs` and `theme/light.rs` (ADR 0045):
//! each token here pairs the two constants of the same name. Change a
//! colour there, never here.

use super::colors::Token;
use super::theme::{dark, light};

/// The window's ground: the content area beside the sidebar.
pub const WINDOW: Token = Token {
    dark: dark::WINDOW,
    light: light::WINDOW,
};

/// The floating sidebar's tint, laid over the translucent material so
/// the desktop shows through faintly. Not opaque: the material does the
/// rest.
pub const SIDEBAR_TINT: Token = Token {
    dark: dark::SIDEBAR_TINT,
    light: light::SIDEBAR_TINT,
};

/// The one-point rim round the floating sidebar and transient surfaces:
/// a light grey line in dark mode, where a shadow would not read.
pub const SIDEBAR_RIM: Token = Token {
    dark: dark::SIDEBAR_RIM,
    light: light::SIDEBAR_RIM,
};

/// A grouped card of rows, one step above the window.
pub const CARD: Token = Token {
    dark: dark::CARD,
    light: light::CARD,
};

/// Filled buttons and the pop-up's chevron disc, one step above a card.
pub const CONTROL: Token = Token {
    dark: dark::CONTROL,
    light: light::CONTROL,
};

/// The selected sidebar row: a neutral highlight, never the accent.
pub const SELECTION: Token = Token {
    dark: dark::SELECTION,
    light: light::SELECTION,
};

/// The faint outline of the selected sidebar row.
pub const SELECTION_RIM: Token = Token {
    dark: dark::SELECTION_RIM,
    light: light::SELECTION_RIM,
};

/// The one-point line between rows of a card.
pub const SEPARATOR: Token = Token {
    dark: dark::SEPARATOR,
    light: light::SEPARATOR,
};

/// The back/forward capsule at the top of the Settings window.
pub const NAVIGATION_CAPSULE: Token = Token {
    dark: dark::NAVIGATION_CAPSULE,
    light: light::NAVIGATION_CAPSULE,
};

/// Inside a shortcut recorder: a step below the card it sits on, so the
/// recorder reads as a well.
pub const RECORDER: Token = Token {
    dark: dark::RECORDER,
    light: light::RECORDER,
};

/// A shortcut recorder's one-point outline.
pub const RECORDER_RIM: Token = Token {
    dark: dark::RECORDER_RIM,
    light: light::RECORDER_RIM,
};

/// The neutral circle behind a settings row's glyph: colour is kept off
/// settings and saved for navigation.
pub const ICON_CIRCLE: Token = Token {
    dark: dark::ICON_CIRCLE,
    light: light::ICON_CIRCLE,
};

/// Titles and everything meant to be read first.
pub const TEXT_PRIMARY: Token = Token {
    dark: dark::TEXT_PRIMARY,
    light: light::TEXT_PRIMARY,
};

/// Subtitles, values, help text and sidebar group headers.
pub const TEXT_SECONDARY: Token = Token {
    dark: dark::TEXT_SECONDARY,
    light: light::TEXT_SECONDARY,
};

/// The accent: switches that are on, the chosen tile's ring, links and
/// primary buttons. LookAway's blue, close to the system blue (decision
/// 65/2A); workspace colours stay in the browser window only.
pub const ACCENT: Token = Token {
    dark: dark::ACCENT,
    light: light::ACCENT,
};

/// Text and glyphs on the accent.
pub const ON_ACCENT: Token = Token {
    dark: dark::ON_ACCENT,
    light: light::ON_ACCENT,
};

/// A switch's knob while it is on: tinted towards the accent in dark
/// mode, as LookAway's is.
pub const SWITCH_ON_KNOB: Token = Token {
    dark: dark::SWITCH_ON_KNOB,
    light: light::SWITCH_ON_KNOB,
};

/// A switch's track while it is off.
pub const SWITCH_OFF_TRACK: Token = Token {
    dark: dark::SWITCH_OFF_TRACK,
    light: light::SWITCH_OFF_TRACK,
};

/// A switch's knob while it is off.
pub const SWITCH_OFF_KNOB: Token = Token {
    dark: dark::SWITCH_OFF_KNOB,
    light: light::SWITCH_OFF_KNOB,
};

/// Destructive words ("Remove All Website Data…") on a filled button.
pub const DANGER: Token = Token {
    dark: dark::DANGER,
    light: light::DANGER,
};

/// One step of the navigation ramp: the colour at the top of a tile and
/// the slightly darker one at its bottom. The theme files give the same
/// ramp to both appearances; each can change its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RampStep {
    /// The tile's colour at its top.
    pub top: Token,
    /// About 8 % darker, at its bottom.
    pub bottom: Token,
}

/// How bright a tile's bottom is, in percent of its top: about 8 %
/// darker, the way LookAway's tiles shade.
const RAMP_BOTTOM_PERCENT: u16 = 92;

/// Ramp step `index` of the theme files, its bottom computed.
const fn ramp_from_theme(index: usize) -> RampStep {
    RampStep {
        top: Token {
            dark: dark::RAMP[index],
            light: light::RAMP[index],
        },
        bottom: Token {
            dark: dark::RAMP[index].scaled(RAMP_BOTTOM_PERCENT),
            light: light::RAMP[index].scaled(RAMP_BOTTOM_PERCENT),
        },
    }
}

/// The twelve-step warm ramp, orchid to gold, that colours navigation
/// tiles in order (the Settings sidebar). It echoes LookAway's icon and
/// reads as one brand colour rather than a rainbow.
pub const RAMP: [RampStep; 12] = [
    ramp_from_theme(0),
    ramp_from_theme(1),
    ramp_from_theme(2),
    ramp_from_theme(3),
    ramp_from_theme(4),
    ramp_from_theme(5),
    ramp_from_theme(6),
    ramp_from_theme(7),
    ramp_from_theme(8),
    ramp_from_theme(9),
    ramp_from_theme(10),
    ramp_from_theme(11),
];

/// The ramp step for item `position` of `count` items, spread over the
/// whole ramp so the first item is orchid and the last gold, whatever
/// the count.
pub fn ramp_step(position: usize, count: usize) -> RampStep {
    let last = RAMP.len() - 1;
    if count <= 1 {
        return RAMP[0];
    }
    // Rounded to the nearest step; the last item lands exactly on `last`.
    let index = (position.min(count - 1) * last + (count - 1) / 2) / (count - 1);
    RAMP[index]
}

/// The foot of the wallpaper behind a choice tile's miniature (the
/// Settings window's tab layout and density tiles): a deep indigo under
/// the ramp's orchid, LookAway's wallpaper. Pictures only; transient
/// surfaces never take a blue fill (decision 66, ADR 0042).
pub const WALLPAPER_FOOT: Token = Token {
    dark: dark::WALLPAPER_FOOT,
    light: light::WALLPAPER_FOOT,
};

/// Glyphs on the ramp's tiles, the dialog's icon tile and the grey icon
/// circles.
pub const ON_TILE: Token = Token {
    dark: dark::ON_TILE,
    light: light::ON_TILE,
};

#[cfg(test)]
mod tests {
    use super::super::colors::Shade;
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
    /// does (`colors::WINDOW`), or not at all: red never above green, green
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
        for shades in [dark::RAMP, light::RAMP] {
            // Orchid: more blue than green. Gold: more green than blue.
            assert!(shades[0].blue > shades[0].green);
            assert!(shades[11].green > shades[11].blue);
        }
        for (index, step) in RAMP.into_iter().enumerate() {
            assert_eq!(step.top.dark, dark::RAMP[index]);
            assert_eq!(step.top.light, light::RAMP[index]);
            for (top, bottom) in [
                (step.top.dark, step.bottom.dark),
                (step.top.light, step.bottom.light),
            ] {
                assert!(bottom.red <= top.red);
                assert!(bottom.green <= top.green);
                assert!(bottom.blue <= top.blue);
            }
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
