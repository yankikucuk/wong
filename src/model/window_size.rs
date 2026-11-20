//! The browser window's remembered size (Yankı, 2026-11-18): a new window
//! opens at the size the last one was given, centred on the screen. Only
//! the size is kept, not the position.
//!
//! Pure Rust and tested; `settings` stores the text form and the window
//! controller applies it.

/// A window size in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSize {
    /// In points.
    pub width: f64,
    /// In points.
    pub height: f64,
}

impl WindowSize {
    /// A size of `width` by `height` points.
    pub const fn new(width: f64, height: f64) -> WindowSize {
        WindowSize { width, height }
    }

    /// Reads the stored form, "1280x820". Anything else, or a size that is
    /// not a positive finite number, gives `None`, so a damaged setting
    /// falls back to the default size.
    pub fn parse(text: &str) -> Option<WindowSize> {
        let (width, height) = text.trim().split_once('x')?;
        let width = parse_points(width)?;
        let height = parse_points(height)?;
        let usable = |value: f64| value.is_finite() && value > 0.0;
        (usable(width) && usable(height)).then_some(WindowSize { width, height })
    }

    /// The stored form, in whole points.
    pub fn to_text(self) -> String {
        format!("{:.0}x{:.0}", self.width, self.height)
    }
}

/// One side of the stored form: digits with at most one decimal point.
/// Rust's float parser also takes a sign, exponents and words such as
/// "inf", none of which wong ever writes.
fn parse_points(text: &str) -> Option<f64> {
    let text = text.trim();
    let digits_and_one_point = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.')
        && text.bytes().filter(|byte| *byte == b'.').count() <= 1;
    if text.is_empty() || !digits_and_one_point {
        return None;
    }
    text.parse().ok()
}

/// The size a new window opens at: the remembered one (or `default` when
/// none is stored), never smaller than `minimum`, and never larger than the
/// `screen` area it opens on, so a size saved on a large display still fits
/// a smaller one.
pub fn opening_size(
    remembered: Option<WindowSize>,
    default: WindowSize,
    minimum: WindowSize,
    screen: WindowSize,
) -> WindowSize {
    let wanted = remembered.unwrap_or(default);
    let fit = |value: f64, low: f64, high: f64| value.min(high).max(low.min(high));
    WindowSize {
        width: fit(wanted.width, minimum.width, screen.width),
        height: fit(wanted.height, minimum.height, screen.height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: WindowSize = WindowSize::new(1280.0, 820.0);
    const MINIMUM: WindowSize = WindowSize::new(640.0, 420.0);
    const SCREEN: WindowSize = WindowSize::new(1728.0, 1080.0);

    #[test]
    fn the_stored_form_round_trips() {
        let size = WindowSize::new(1440.0, 900.0);
        assert_eq!(size.to_text(), "1440x900");
        assert_eq!(WindowSize::parse(&size.to_text()), Some(size));
        assert_eq!(
            WindowSize::parse(" 1000 x 700 "),
            Some(WindowSize::new(1000.0, 700.0))
        );
    }

    #[test]
    fn damaged_or_odd_values_are_ignored() {
        for text in [
            "",
            "1440",
            "x",
            "axb",
            "-5x700",
            "0x700",
            "1440x",
            "infx700",
            "NaNx700",
            "+1440x900",
            "1e3x700",
            "1.2.3x700",
        ] {
            assert_eq!(WindowSize::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_remembered_size_is_used_as_it_is() {
        let remembered = WindowSize::new(1100.0, 760.0);
        assert_eq!(
            opening_size(Some(remembered), DEFAULT, MINIMUM, SCREEN),
            remembered
        );
    }

    #[test]
    fn without_a_remembered_size_the_default_is_used() {
        assert_eq!(opening_size(None, DEFAULT, MINIMUM, SCREEN), DEFAULT);
    }

    #[test]
    fn a_size_from_a_larger_screen_is_fitted_to_this_one() {
        let remembered = WindowSize::new(2500.0, 1400.0);
        assert_eq!(
            opening_size(Some(remembered), DEFAULT, MINIMUM, SCREEN),
            SCREEN
        );
    }

    #[test]
    fn a_size_below_the_minimum_grows_to_it() {
        let remembered = WindowSize::new(300.0, 200.0);
        assert_eq!(
            opening_size(Some(remembered), DEFAULT, MINIMUM, SCREEN),
            MINIMUM
        );
    }

    #[test]
    fn a_screen_smaller_than_the_minimum_wins() {
        let tiny_screen = WindowSize::new(600.0, 400.0);
        assert_eq!(
            opening_size(None, DEFAULT, MINIMUM, tiny_screen),
            tiny_screen
        );
    }
}
