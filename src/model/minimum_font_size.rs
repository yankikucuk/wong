//! The smallest size web pages may show text in (project decision 57,
//! ADR 0036 "Minimum font size"): off, or 9 to 24 points, chosen in
//! Settings > Websites.
//!
//! Pure and tested; `settings` stores the choice and the window hands it
//! to WebKit (`WKPreferences.minimumFontSize`) for every tab.

/// The smallest minimum Settings offers, in points.
pub const SMALLEST: u8 = 9;
/// The largest minimum Settings offers, in points.
pub const LARGEST: u8 = 24;

/// The user's choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MinimumFontSize {
    /// Pages choose their sizes freely (the default).
    #[default]
    Off,
    /// No text smaller than this many points ([`SMALLEST`] to
    /// [`LARGEST`]).
    Points(u8),
}

impl MinimumFontSize {
    /// Every choice, in the order Settings lists them: off, then each
    /// size from the smallest to the largest.
    pub fn choices() -> Vec<MinimumFontSize> {
        std::iter::once(MinimumFontSize::Off)
            .chain((SMALLEST..=LARGEST).map(MinimumFontSize::Points))
            .collect()
    }

    /// Stored in the settings: `off`, or the number of points.
    pub fn code(self) -> String {
        match self {
            MinimumFontSize::Off => "off".to_string(),
            MinimumFontSize::Points(points) => points.to_string(),
        }
    }

    /// Reads a stored choice. Anything that is not a size in the range
    /// counts as off: a damaged setting must not make pages unreadable.
    /// The size is read from ASCII digits only, as [`Self::code`] writes
    /// it; Rust's integer parser would also take a leading `+`.
    pub fn from_code(code: &str) -> MinimumFontSize {
        let code = code.trim();
        if code.is_empty() || !code.bytes().all(|byte| byte.is_ascii_digit()) {
            return MinimumFontSize::Off;
        }
        code.parse::<u8>()
            .ok()
            .filter(|points| (SMALLEST..=LARGEST).contains(points))
            .map_or(MinimumFontSize::Off, MinimumFontSize::Points)
    }

    /// The value WebKit takes: the size in points, or zero for no
    /// minimum.
    pub fn points(self) -> f64 {
        match self {
            MinimumFontSize::Off => 0.0,
            MinimumFontSize::Points(points) => f64::from(points),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_are_off_and_every_size_from_9_to_24() {
        let choices = MinimumFontSize::choices();
        assert_eq!(choices.len(), 17);
        assert_eq!(choices[0], MinimumFontSize::Off);
        assert_eq!(choices[1], MinimumFontSize::Points(9));
        assert_eq!(choices[16], MinimumFontSize::Points(24));
        assert_eq!(MinimumFontSize::default(), MinimumFontSize::Off);
    }

    #[test]
    fn codes_round_trip() {
        for choice in MinimumFontSize::choices() {
            assert_eq!(MinimumFontSize::from_code(&choice.code()), choice);
        }
    }

    #[test]
    fn anything_outside_the_range_counts_as_off() {
        for odd in [
            "", "off", "8", "25", "200", "-12", "12.5", "twelve", "0", "+12", " +12", "1 2",
        ] {
            assert_eq!(
                MinimumFontSize::from_code(odd),
                MinimumFontSize::Off,
                "{odd:?}"
            );
        }
        assert_eq!(
            MinimumFontSize::from_code(" 12 "),
            MinimumFontSize::Points(12)
        );
    }

    #[test]
    fn off_gives_webkit_no_minimum() {
        assert_eq!(MinimumFontSize::Off.points(), 0.0);
        assert_eq!(MinimumFontSize::Points(14).points(), 14.0);
    }
}
