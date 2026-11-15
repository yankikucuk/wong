//! Colour tokens: the surfaces, text and accent the interface is drawn
//! with (decision 55, ADR 0034, "Quiet Graphite").
//!
//! One neutral surface in four steps (window, card, selected row, field),
//! opaque rather than translucent, separated by hairlines. Every token has
//! a dark and a light [`Shade`]; [`Token::color`] turns it into a dynamic
//! `NSColor`, so views that draw with it (an `NSBox` fill, a text colour)
//! follow the window's appearance on their own. Layers do not: a view that
//! hands a colour to its layer resolves it again in `updateLayer`.
//!
//! The internal pages' style sheet declares the same shades as CSS custom
//! properties (`--color-…`), and a test keeps the two in step.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSColor, NSView,
};
use objc2_foundation::NSArray;

/// One colour: sRGB components and how opaque it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    /// From 0 (clear) to 1 (opaque).
    pub opacity: f64,
}

impl Shade {
    /// An opaque colour from its hexadecimal form, `0xRRGGBB`.
    pub const fn opaque(hex: u32) -> Shade {
        Shade {
            red: (hex >> 16) as u8,
            green: (hex >> 8) as u8,
            blue: hex as u8,
            opacity: 1.0,
        }
    }

    /// White at `opacity`: lightens whatever dark surface is underneath.
    pub const fn white(opacity: f64) -> Shade {
        Shade {
            opacity,
            ..Shade::opaque(0xFF_FF_FF)
        }
    }

    /// Black at `opacity`: darkens whatever light surface is underneath.
    pub const fn black(opacity: f64) -> Shade {
        Shade {
            opacity,
            ..Shade::opaque(0x00_00_00)
        }
    }

    /// The shade as CSS: `#rrggbb` when opaque, else `rgba(r, g, b, a)`.
    pub fn css(&self) -> String {
        if self.opacity >= 1.0 {
            format!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)
        } else {
            format!(
                "rgba({}, {}, {}, {})",
                self.red, self.green, self.blue, self.opacity
            )
        }
    }

    fn color(&self) -> Retained<NSColor> {
        NSColor::colorWithSRGBRed_green_blue_alpha(
            f64::from(self.red) / 255.0,
            f64::from(self.green) / 255.0,
            f64::from(self.blue) / 255.0,
            self.opacity,
        )
    }
}

/// A colour token: what it is in dark and in light appearance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Token {
    pub dark: Shade,
    pub light: Shade,
}

impl Token {
    /// The token as a colour that follows the appearance it is drawn in.
    pub fn color(&self) -> Retained<NSColor> {
        let dark = self.dark.color();
        let light = self.light.color();
        // The block owns both colours, so the pointer it returns stays
        // valid for as long as the dynamic colour (which keeps the block).
        let provider = RcBlock::new(move |appearance: NonNull<NSAppearance>| {
            // SAFETY: AppKit passes the appearance being drawn in.
            let shade = if is_dark(unsafe { appearance.as_ref() }) {
                &dark
            } else {
                &light
            };
            NonNull::from(&**shade)
        });
        // SAFETY: the block returns a colour it keeps alive (see above).
        unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) }
    }
}

impl Token {
    /// The token's fixed colour in `appearance`, for layers, which do not
    /// follow the appearance themselves.
    pub fn resolved(&self, appearance: &NSAppearance) -> Retained<NSColor> {
        if is_dark(appearance) {
            self.dark.color()
        } else {
            self.light.color()
        }
    }
}

/// `color` as the fixed colour it is in the appearance `view` is shown
/// in, for a layer of that view. A dynamic colour (a token, a window's
/// accent) asked outside of drawing answers for the app's appearance,
/// which a window may differ from.
pub fn resolved_for_view(color: &NSColor, view: &NSView) -> Retained<NSColor> {
    let resolved: std::cell::RefCell<Option<Retained<NSColor>>> = std::cell::RefCell::new(None);
    let resolve = block2::StackBlock::new(|| {
        // Converting to a colour space fixes a dynamic colour's shade.
        *resolved.borrow_mut() = color
            .colorUsingColorSpace(&objc2_app_kit::NSColorSpace::sRGBColorSpace())
            .or_else(|| Some(color.into()));
    });
    view.effectiveAppearance()
        .performAsCurrentDrawingAppearance(&resolve);
    resolved.into_inner().unwrap_or_else(|| color.into())
}

/// Whether `appearance` is one of the dark ones.
pub fn is_dark(appearance: &NSAppearance) -> bool {
    // SAFETY: the appearance names are constants AppKit exports.
    let (aqua, dark_aqua) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    appearance
        .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[aqua, dark_aqua]))
        .is_some_and(|best| best.isEqualToString(dark_aqua))
}

/// The window's ground: the sidebar and the frame around the page card.
pub const WINDOW: Token = Token {
    dark: Shade::opaque(0x1B_1C_1E),
    light: Shade::opaque(0xEC_ED_EE),
};

/// The page card before a page paints, and wong's own pages.
pub const CARD: Token = Token {
    dark: Shade::opaque(0x23_24_27),
    light: Shade::opaque(0xFF_FF_FF),
};

/// Surfaces that float over the window: the address palette, the
/// suggestion list, popovers (`design::surface`).
pub const FLOATING: Token = Token {
    dark: Shade::opaque(0x26_27_2B),
    light: Shade::opaque(0xFF_FF_FF),
};

/// Titles and anything meant to be read first.
pub const TEXT_PRIMARY: Token = Token {
    dark: Shade::opaque(0xED_ED_EF),
    light: Shade::opaque(0x1D_1E_20),
};

/// Labels, symbols, sleeping tabs: present but quiet.
pub const TEXT_SECONDARY: Token = Token {
    dark: Shade::opaque(0x8D_8F_94),
    light: Shade::opaque(0x6D_70_76),
};

/// The one-point line that separates surfaces instead of a shadow.
pub const HAIRLINE: Token = Token {
    dark: Shade::white(0.09),
    light: Shade::black(0.09),
};

/// The selected row's fill. In light appearance it is the card's white,
/// which only reads with a hairline round it; rows draw one in both
/// appearances.
pub const SELECTED_ROW: Token = Token {
    dark: Shade::white(0.085),
    light: Shade::opaque(0xFF_FF_FF),
};

/// Fields, tiles and rows under the pointer: the faintest step.
pub const FIELD: Token = Token {
    dark: Shade::white(0.055),
    light: Shade::black(0.045),
};

/// The accent of a workspace without a colour of its own. An accent marks
/// the text caret, the keyboard focus and the active pinned tile only.
pub const ACCENT: Token = Token {
    dark: Shade::opaque(0x8F_A6_FF),
    light: Shade::opaque(0x3F_5B_D9),
};

/// The shadow under a floating surface: black, stronger in dark
/// appearance, where a faint one would not show at all.
pub const FLOATING_SHADOW: Token = Token {
    dark: Shade::black(0.4),
    light: Shade::black(0.22),
};

/// What dims the page behind something that floats over all of it (the
/// address palette, a link preview) and marks where a dragged tab would
/// split the page.
pub const SCRIM: Token = Token {
    dark: Shade::black(0.18),
    light: Shade::black(0.18),
};

/// The plate under a site icon that is too dark to be seen on a dark
/// surface (`model::icon_contrast`): light in dark appearance, nothing
/// in light appearance, where such an icon reads as its site made it.
pub const ICON_PLATE: Token = Token {
    dark: Shade::opaque(0xED_ED_EF),
    light: Shade::white(0.0),
};

/// Private windows: the same steps in an ink tint, so a private window is
/// recognised at a glance ([`Surfaces::PRIVATE`]).
pub mod private {
    use super::{Shade, Token};

    /// The window's ground in a private window.
    pub const WINDOW: Token = Token {
        dark: Shade::opaque(0x17_17_2A),
        light: Shade::opaque(0xE4_E2_F3),
    };

    /// The page card in a private window.
    pub const CARD: Token = Token {
        dark: Shade::opaque(0x1D_1D_33),
        light: Shade::opaque(0xF6_F5_FD),
    };

    /// Floating surfaces in a private window.
    pub const FLOATING: Token = Token {
        dark: Shade::opaque(0x22_22_40),
        light: Shade::opaque(0xFF_FF_FF),
    };

    /// The accent in a private window.
    pub const ACCENT: Token = Token {
        dark: Shade::opaque(0xB3_A5_FF),
        light: Shade::opaque(0x5A_48_C9),
    };
}

/// The surfaces and the accent one window is drawn with. A window picks
/// its set once, when it is built: the standard one, or the private one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surfaces {
    /// The window's ground: the sidebar and the frame round the card.
    pub window: Token,
    /// The page card.
    pub card: Token,
    /// The address palette and other floating surfaces.
    pub floating: Token,
    /// The accent when no workspace colour replaces it.
    pub accent: Token,
}

impl Surfaces {
    /// What a standard window is drawn with.
    pub const STANDARD: Surfaces = Surfaces {
        window: WINDOW,
        card: CARD,
        floating: FLOATING,
        accent: ACCENT,
    };

    /// What a private window is drawn with.
    pub const PRIVATE: Surfaces = Surfaces {
        window: private::WINDOW,
        card: private::CARD,
        floating: private::FLOATING,
        accent: private::ACCENT,
    };

    /// The set for a window that is private or not.
    pub const fn for_window(is_private: bool) -> Surfaces {
        if is_private {
            Surfaces::PRIVATE
        } else {
            Surfaces::STANDARD
        }
    }
}

/// How wide a hairline is drawn, in points.
pub const HAIRLINE_WIDTH: f64 = 1.0;

/// How wide the accent outline of whatever has the keyboard focus is (a
/// field being edited, the active pinned tile, a focused option card).
pub const FOCUS_OUTLINE_WIDTH: f64 = 1.5;

/// How strongly a control that cannot act right now is shown (back and
/// forward without history): visible, so the row never changes shape, but
/// clearly at rest.
pub const UNAVAILABLE_OPACITY: f64 = 0.3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shades_are_written_as_css() {
        assert_eq!(Shade::opaque(0x1B_1C_1E).css(), "#1b1c1e");
        assert_eq!(Shade::white(0.09).css(), "rgba(255, 255, 255, 0.09)");
        assert_eq!(Shade::black(0.045).css(), "rgba(0, 0, 0, 0.045)");
    }

    #[test]
    fn a_private_window_takes_the_private_tokens_for_every_surface() {
        assert_eq!(Surfaces::for_window(false), Surfaces::STANDARD);
        let surfaces = Surfaces::for_window(true);
        assert_eq!(surfaces.window, private::WINDOW);
        assert_eq!(surfaces.card, private::CARD);
        assert_eq!(surfaces.floating, private::FLOATING);
        assert_eq!(surfaces.accent, private::ACCENT);
        // None of them is left at the standard shade in dark appearance.
        assert_ne!(surfaces.window.dark, WINDOW.dark);
        assert_ne!(surfaces.card.dark, CARD.dark);
        assert_ne!(surfaces.floating.dark, FLOATING.dark);
        assert_ne!(surfaces.accent.dark, ACCENT.dark);
    }

    /// The reader page keeps its own names for the colours it reads
    /// with; each is one of the tokens, in both appearances.
    #[test]
    fn the_reader_uses_the_same_colours() {
        let style_sheet = include_str!("../../services/reader/reader.css");
        let (light_part, dark_part) = style_sheet
            .split_once("@media (prefers-color-scheme: dark)")
            .expect("reader.css has a dark block");
        let dark_part = dark_part
            .split_once("\n}\n")
            .map_or(dark_part, |(block, _)| block);
        let expected = [
            ("--paper", CARD),
            ("--ink", TEXT_PRIMARY),
            ("--ink-soft", TEXT_SECONDARY),
            ("--rule", HAIRLINE),
            ("--block", FIELD),
            ("--link", ACCENT),
        ];
        for (property, token) in expected {
            for (part, shade, mode) in [
                (light_part, token.light, "light"),
                (dark_part, token.dark, "dark"),
            ] {
                let declaration = format!("{property}: {};", shade.css());
                assert!(
                    part.contains(&declaration),
                    "reader.css should declare `{declaration}` for {mode} appearance"
                );
            }
        }
    }

    /// The internal pages' style sheet declares every colour token for both
    /// appearances: the light shades in `:root`, the dark ones in the first
    /// `prefers-color-scheme: dark` block.
    #[test]
    fn the_internal_pages_use_the_same_colours() {
        let style_sheet = include_str!("../../services/internal_pages/assets/style.css");
        let (light_part, dark_part) = style_sheet
            .split_once("@media (prefers-color-scheme: dark)")
            .expect("style.css has a dark block");
        let dark_part = dark_part
            .split_once("\n}\n")
            .map_or(dark_part, |(block, _)| block);
        let expected = [
            ("--color-window", WINDOW),
            ("--color-card", CARD),
            ("--color-floating", FLOATING),
            ("--color-text-primary", TEXT_PRIMARY),
            ("--color-text-secondary", TEXT_SECONDARY),
            ("--color-hairline", HAIRLINE),
            ("--color-selected-row", SELECTED_ROW),
            ("--color-field", FIELD),
            ("--color-accent", ACCENT),
            ("--color-scrim", SCRIM),
            ("--color-icon-plate", ICON_PLATE),
            ("--color-floating-shadow", FLOATING_SHADOW),
            ("--color-private-window", private::WINDOW),
            ("--color-private-card", private::CARD),
            ("--color-private-floating", private::FLOATING),
            ("--color-private-accent", private::ACCENT),
        ];
        for (property, token) in expected {
            for (part, shade, mode) in [
                (light_part, token.light, "light"),
                (dark_part, token.dark, "dark"),
            ] {
                let declaration = format!("{property}: {};", shade.css());
                assert!(
                    part.contains(&declaration),
                    "style.css should declare `{declaration}` for {mode} appearance"
                );
            }
        }
    }
}
