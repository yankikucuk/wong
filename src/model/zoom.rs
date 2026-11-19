//! Page zoom levels (⌘+, ⌘−, ⌘0), remembered per site.
//!
//! The steps match Safari's so zooming feels familiar. Pure Rust and
//! tested; the window controller applies the level to `WKWebView.pageZoom`
//! and `settings` stores levels for standard windows only (a private
//! window's zoom would otherwise reveal which sites it visited).

/// Zoom levels from smallest to largest; 1.0 is actual size.
pub const LEVELS: [f64; 13] = [
    0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];

/// The page's own size (⌘0).
pub const ACTUAL_SIZE: f64 = 1.0;

/// The next larger level, or the largest when already there.
pub fn zoom_in(current: f64) -> f64 {
    LEVELS
        .iter()
        .copied()
        .find(|level| *level > current + f64::EPSILON)
        .unwrap_or(LEVELS[LEVELS.len() - 1])
}

/// The next smaller level, or the smallest when already there.
pub fn zoom_out(current: f64) -> f64 {
    LEVELS
        .iter()
        .rev()
        .copied()
        .find(|level| *level < current - f64::EPSILON)
        .unwrap_or(LEVELS[0])
}

/// Clamps a stored value into the supported range; unreadable values give
/// actual size.
pub fn sanitize(level: f64) -> f64 {
    if level.is_finite() {
        level.clamp(LEVELS[0], LEVELS[LEVELS.len() - 1])
    } else {
        ACTUAL_SIZE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_follow_the_level_list() {
        assert_eq!(zoom_in(1.0), 1.1);
        assert_eq!(zoom_out(1.0), 0.9);
        assert_eq!(zoom_in(1.17), 1.25);
        assert_eq!(zoom_out(1.17), 1.1);
    }

    #[test]
    fn ends_of_the_range_hold() {
        assert_eq!(zoom_in(3.0), 3.0);
        assert_eq!(zoom_out(0.5), 0.5);
    }

    #[test]
    fn stored_values_are_sanitized() {
        assert_eq!(sanitize(10.0), 3.0);
        assert_eq!(sanitize(f64::NAN), 1.0);
        assert_eq!(sanitize(1.25), 1.25);
    }
}
