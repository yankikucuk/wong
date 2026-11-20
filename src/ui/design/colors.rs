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
//! The values live in `theme/dark.rs` and `theme/light.rs` (ADR 0045):
//! each token here only pairs the two constants of the same name
//! (`CHROME_…`, `PRIVATE_CHROME_…`, `PANEL_…`). Change a colour there.
//!
//! wong's pages in a tab no longer read these shades: they draw with the
//! redesign's tokens in `wong-pages.css` (ADR 0041), pinned by the tests
//! in `services::internal_pages`.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSColor, NSView,
};
use objc2_foundation::NSArray;

pub use super::theme::Shade;
use super::theme::{dark, light};

/// A colour token: what it is in dark and in light appearance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Token {
    /// The shade in dark appearance.
    pub dark: Shade,
    /// The shade in light appearance.
    pub light: Shade,
}

impl Token {
    /// The token as a colour that follows the appearance it is drawn in.
    pub fn color(&self) -> Retained<NSColor> {
        let dark = self.dark.fixed_color();
        let light = self.light.fixed_color();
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

    /// The token's fixed colour in `appearance`, for layers, which do not
    /// follow the appearance themselves.
    pub fn resolved(&self, appearance: &NSAppearance) -> Retained<NSColor> {
        if is_dark(appearance) {
            self.dark.fixed_color()
        } else {
            self.light.fixed_color()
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
    dark: dark::CHROME_WINDOW,
    light: light::CHROME_WINDOW,
};

/// The page card before a page paints, and wong's own pages.
pub const CARD: Token = Token {
    dark: dark::CHROME_CARD,
    light: light::CHROME_CARD,
};

/// Surfaces that float over the window: the address palette, the
/// suggestion list, popovers (`design::surface`).
pub const FLOATING: Token = Token {
    dark: dark::CHROME_FLOATING,
    light: light::CHROME_FLOATING,
};

/// Titles and anything meant to be read first.
pub const TEXT_PRIMARY: Token = Token {
    dark: dark::CHROME_TEXT_PRIMARY,
    light: light::CHROME_TEXT_PRIMARY,
};

/// Labels, symbols, sleeping tabs: present but quiet.
pub const TEXT_SECONDARY: Token = Token {
    dark: dark::CHROME_TEXT_SECONDARY,
    light: light::CHROME_TEXT_SECONDARY,
};

/// The one-point line that separates surfaces instead of a shadow.
pub const HAIRLINE: Token = Token {
    dark: dark::CHROME_HAIRLINE,
    light: light::CHROME_HAIRLINE,
};

/// The selected row's fill. In light appearance it is the card's white,
/// which only reads with a hairline round it; rows draw one in both
/// appearances.
pub const SELECTED_ROW: Token = Token {
    dark: dark::CHROME_SELECTED_ROW,
    light: light::CHROME_SELECTED_ROW,
};

/// Fields, tiles and rows under the pointer: the faintest step.
pub const FIELD: Token = Token {
    dark: dark::CHROME_FIELD,
    light: light::CHROME_FIELD,
};

/// The accent of a workspace without a colour of its own. An accent marks
/// the text caret, the keyboard focus and the active pinned tile only.
pub const ACCENT: Token = Token {
    dark: dark::CHROME_ACCENT,
    light: light::CHROME_ACCENT,
};

/// The shadow under a floating surface: black, stronger in dark
/// appearance, where a faint one would not show at all.
pub const FLOATING_SHADOW: Token = Token {
    dark: dark::CHROME_FLOATING_SHADOW,
    light: light::CHROME_FLOATING_SHADOW,
};

/// What dims the page behind something that floats over all of it (the
/// address palette, a link preview) and marks where a dragged tab would
/// split the page.
pub const SCRIM: Token = Token {
    dark: dark::CHROME_SCRIM,
    light: light::CHROME_SCRIM,
};

/// The plate under a site icon that is too dark to be seen on a dark
/// surface (`model::icon_contrast`): light in dark appearance, nothing
/// in light appearance, where such an icon reads as its site made it.
pub const ICON_PLATE: Token = Token {
    dark: dark::CHROME_ICON_PLATE,
    light: light::CHROME_ICON_PLATE,
};

/// The faint shade under the toolbar while a page is scrolled
/// (`page_scroll`); it fades to clear downwards.
pub const SCROLL_EDGE: Token = Token {
    dark: dark::CHROME_SCROLL_EDGE,
    light: light::CHROME_SCROLL_EDGE,
};

/// A small panel's switch track while it is off (`panel::switch`).
pub const PANEL_SWITCH_OFF_TRACK: Token = Token {
    dark: dark::PANEL_SWITCH_OFF_TRACK,
    light: light::PANEL_SWITCH_OFF_TRACK,
};

/// A small panel's switch knob (`panel::switch`).
pub const PANEL_SWITCH_KNOB: Token = Token {
    dark: dark::PANEL_SWITCH_KNOB,
    light: light::PANEL_SWITCH_KNOB,
};

/// Private windows: the same steps in an ink tint, so a private window is
/// recognised at a glance ([`Surfaces::PRIVATE`]).
pub mod private {
    use super::{Token, dark, light};

    /// The window's ground in a private window.
    pub const WINDOW: Token = Token {
        dark: dark::PRIVATE_CHROME_WINDOW,
        light: light::PRIVATE_CHROME_WINDOW,
    };

    /// The page card in a private window.
    pub const CARD: Token = Token {
        dark: dark::PRIVATE_CHROME_CARD,
        light: light::PRIVATE_CHROME_CARD,
    };

    /// Floating surfaces in a private window.
    pub const FLOATING: Token = Token {
        dark: dark::PRIVATE_CHROME_FLOATING,
        light: light::PRIVATE_CHROME_FLOATING,
    };

    /// The accent in a private window.
    pub const ACCENT: Token = Token {
        dark: dark::PRIVATE_CHROME_ACCENT,
        light: light::PRIVATE_CHROME_ACCENT,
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
}
