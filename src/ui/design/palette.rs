//! The redesign's colour tokens (decisions 64 and 65, ADR 0040), derived
//! from the macOS app LookAway: blue-violet tinted dark surfaces, a calm
//! near-white light mode, one blue accent, a warm orchid-to-gold ramp for
//! navigation tiles and an indigo glass for transient surfaces.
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

use super::colors::{Shade, Token};

/// The window's ground: the content area beside the sidebar.
pub const WINDOW: Token = Token {
    dark: Shade::opaque(0x1F_1F_28),
    light: Shade::opaque(0xFF_FF_FF),
};

/// The floating sidebar's tint, laid over the translucent material so
/// the desktop shows through faintly. Not opaque: the material does the
/// rest.
pub const SIDEBAR_TINT: Token = Token {
    dark: Shade {
        opacity: 0.72,
        ..Shade::opaque(0x1C_1D_25)
    },
    light: Shade {
        opacity: 0.72,
        ..Shade::opaque(0xF9_F9_F9)
    },
};

/// The one-point rim round the floating sidebar and other glass shapes:
/// a bluish line in dark mode, where a shadow would not read.
pub const SIDEBAR_RIM: Token = Token {
    dark: Shade::opaque(0x43_48_60),
    light: Shade::opaque(0xE2_E2_E6),
};

/// A grouped card of rows, one step above the window.
pub const CARD: Token = Token {
    dark: Shade::opaque(0x26_26_2E),
    light: Shade::opaque(0xF7_F7_F7),
};

/// Filled buttons and the pop-up's chevron disc, one step above a card.
pub const CONTROL: Token = Token {
    dark: Shade::opaque(0x36_36_3E),
    light: Shade::opaque(0xE4_E4_E4),
};

/// The selected sidebar row: a neutral highlight, never the accent.
pub const SELECTION: Token = Token {
    dark: Shade::opaque(0x2D_2D_34),
    light: Shade::opaque(0xE7_E5_E6),
};

/// The faint outline of the selected sidebar row.
pub const SELECTION_RIM: Token = Token {
    dark: Shade::white(0.07),
    light: Shade::black(0.05),
};

/// The one-point line between rows of a card.
pub const SEPARATOR: Token = Token {
    dark: Shade::opaque(0x30_30_38),
    light: Shade::opaque(0xE6_E6_E8),
};

/// The back/forward capsule at the top of the Settings window.
pub const NAVIGATION_CAPSULE: Token = Token {
    dark: Shade::opaque(0x26_27_32_u32),
    light: Shade::opaque(0xF4_F4_F6),
};

/// Inside a shortcut recorder: a step below the card it sits on, so the
/// recorder reads as a well.
pub const RECORDER: Token = Token {
    dark: Shade::opaque(0x1F_1F_28),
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
    dark: Shade::opaque(0x3A_3A_42),
    light: Shade::opaque(0x8E_8E_93),
};

/// Titles and everything meant to be read first.
pub const TEXT_PRIMARY: Token = Token {
    dark: Shade::white(0.92),
    light: Shade::opaque(0x1D_1D_1F),
};

/// Subtitles, values, help text and sidebar group headers.
pub const TEXT_SECONDARY: Token = Token {
    dark: Shade::opaque(0x9A_9A_A2),
    light: Shade::opaque(0x86_86_8B),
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
    dark: Shade::opaque(0x3B_3B_41),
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

/// The indigo glass of transient surfaces (decision 65/3A, ADR 0042):
/// the address palette, panels, popovers and the floating address bar,
/// drawn by `design::glass`.
///
/// Glass is the same deep indigo in light and dark appearance, as
/// LookAway's menu bar panel is, so the content on it is always light:
/// a glass surface shows its content in the dark appearance, and the
/// tokens below give the same shade for both appearances where a view
/// might still be drawn in the light one.
pub mod glass {
    use super::{Shade, Token};

    /// The deepest indigo of LookAway's brand surfaces (its break
    /// screen); kept with the research values for R3's full-window
    /// moments.
    #[allow(dead_code)]
    pub const INDIGO_900: Shade = Shade::opaque(0x02_0A_44);
    /// The violet indigo of LookAway's brand surfaces; see `INDIGO_900`.
    #[allow(dead_code)]
    pub const INDIGO_800: Shade = Shade::opaque(0x0E_08_5F);
    /// The lighter indigo of LookAway's brand surfaces (choice tiles'
    /// thumbnails use it).
    pub const INDIGO_600: Shade = Shade::opaque(0x18_31_7A);
    /// Small text and glyphs on glass that carry the brand (a group's
    /// name, a header's symbol, a countdown's label).
    pub const PERIWINKLE: Shade = Shade::opaque(0x8E_98_ED);
    /// The warm accent of brand surfaces; see `INDIGO_900`.
    #[allow(dead_code)]
    pub const PINK: Shade = Shade::opaque(0xEE_5D_AC);

    /// The top of a glass surface: violet indigo, a little translucent
    /// so the blurred page behind tints it faintly.
    pub const GRADIENT_TOP: Shade = Shade {
        opacity: 0.93,
        ..Shade::opaque(0x1C_1B_6B)
    };
    /// The bottom of a glass surface: a bluer, lighter indigo, the way
    /// LookAway's panel brightens towards its foot.
    pub const GRADIENT_BOTTOM: Shade = Shade {
        opacity: 0.91,
        ..Shade::opaque(0x23_34_86)
    };

    /// A token that is `shade` in both appearances.
    const fn both(shade: Shade) -> Token {
        Token {
            dark: shade,
            light: shade,
        }
    }

    /// Text meant to be read first: white.
    pub const TEXT_PRIMARY: Token = both(Shade::white(1.0));
    /// Subtitles, details and hints: white at 66 %.
    pub const TEXT_SECONDARY: Token = both(Shade::white(0.66));
    /// Periwinkle as a token, for labels and symbols that name things.
    pub const ACCENT: Token = both(PERIWINKLE);

    /// An inner card on glass: translucent white over the indigo.
    pub const ROW: Token = both(Shade::white(0.07));
    /// The highlighted row of a list (the selected suggestion).
    pub const SELECTION: Token = both(Shade::white(0.14));
    /// The faint outline of the highlighted row.
    pub const SELECTION_RIM: Token = both(Shade::white(0.12));
    /// The one-point line between rows of a card.
    pub const SEPARATOR: Token = both(Shade::white(0.09));
    /// A text field's well on glass.
    pub const FIELD: Token = both(Shade::white(0.09));

    /// The bright one-point rim of a glass surface.
    pub const RIM: Token = both(Shade::white(0.18));

    /// The outline of a capsule button and of a keycap.
    pub const PILL_RIM: Token = both(Shade::white(0.26));

    /// A segmented control's track on glass.
    pub const SEGMENT_TRACK: Token = both(Shade {
        opacity: 0.85,
        ..Shade::opaque(0x0E_15_65)
    });
    /// A segmented control's chosen segment on glass.
    pub const SEGMENT_CHOSEN: Token = both(Shade::opaque(0x3C_48_94));

    /// How dark the shadow under a glass surface is.
    pub const SHADOW_OPACITY: f32 = 0.38;
}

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

    #[test]
    fn dark_surfaces_lean_blue_violet() {
        for token in [WINDOW, CARD, CONTROL, SELECTION] {
            assert!(
                token.dark.blue > token.dark.red && token.dark.blue >= token.dark.green,
                "{token:?} should be tinted blue-violet"
            );
        }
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
