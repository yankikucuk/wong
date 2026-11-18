//! [`Shade`]: one colour value, the unit the two theme files are written
//! in, and the only place that turns colour values into `NSColor`s
//! (ADR 0045).
//!
//! The theme files (`dark.rs`, `light.rs`) write their values with the
//! constructors here; `colors::Token` pairs a dark and a light shade into
//! a dynamic colour. Nothing else in wong builds a colour from numbers,
//! except [`user_color`] for colours the user picked (workspace themes).

use objc2::rc::Retained;
use objc2_app_kit::NSColor;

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
        Shade::opaque(0xFF_FF_FF).with_opacity(opacity)
    }

    /// Black at `opacity`: darkens whatever light surface is underneath.
    pub const fn black(opacity: f64) -> Shade {
        Shade::opaque(0x00_00_00).with_opacity(opacity)
    }

    /// The same colour at `opacity` instead of its own (a focus ring made
    /// from the accent, a glow made from a violet).
    pub const fn with_opacity(self, opacity: f64) -> Shade {
        Shade { opacity, ..self }
    }

    /// The same colour with every channel at `percent` % of its value,
    /// rounded down (a ramp tile's darker bottom). Integer arithmetic, so
    /// it can run in a `const`.
    pub const fn scaled(self, percent: u16) -> Shade {
        const fn channel(value: u8, percent: u16) -> u8 {
            ((value as u16 * percent) / 100) as u8
        }
        Shade {
            red: channel(self.red, percent),
            green: channel(self.green, percent),
            blue: channel(self.blue, percent),
            ..self
        }
    }

    /// The shade as CSS: `#rrggbb` when opaque, `transparent` when fully
    /// clear, else `rgba(r, g, b, a)`.
    pub fn css(&self) -> String {
        if self.opacity >= 1.0 {
            format!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)
        } else if self.opacity <= 0.0 {
            // Every fully clear colour draws the same; CSS's own word for
            // it reads better in the generated sheet.
            "transparent".to_owned()
        } else {
            format!(
                "rgba({}, {}, {}, {})",
                self.red, self.green, self.blue, self.opacity
            )
        }
    }

    /// The shade as a fixed `NSColor` in the sRGB colour space, the same
    /// in every appearance (gradients, and each side of a `Token`).
    pub fn fixed_color(&self) -> Retained<NSColor> {
        NSColor::colorWithSRGBRed_green_blue_alpha(
            f64::from(self.red) / 255.0,
            f64::from(self.green) / 255.0,
            f64::from(self.blue) / 255.0,
            self.opacity,
        )
    }
}

/// An opaque colour the user picked (a workspace theme's colours, kept as
/// sRGB components from 0 to 1). These are the user's data, not wong's
/// design, so they never go into a theme file.
pub fn user_color(red: f64, green: f64, blue: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shades_are_written_as_css() {
        assert_eq!(Shade::opaque(0x1B_1C_1E).css(), "#1b1c1e");
        assert_eq!(Shade::white(0.09).css(), "rgba(255, 255, 255, 0.09)");
        assert_eq!(Shade::black(0.045).css(), "rgba(0, 0, 0, 0.045)");
        assert_eq!(Shade::white(0.0).css(), "transparent");
    }

    #[test]
    fn a_shade_at_another_opacity_keeps_its_colour() {
        let violet = Shade::opaque(0x6D_5F_E6).with_opacity(0.1);
        assert_eq!(violet.css(), "rgba(109, 95, 230, 0.1)");
        assert_eq!(
            Shade::white(0.5),
            Shade::opaque(0xFF_FF_FF).with_opacity(0.5)
        );
    }
}
