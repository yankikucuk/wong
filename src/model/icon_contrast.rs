//! Whether a site's icon needs a light plate under it to be seen on a
//! dark surface (decision 55, ADR 0034, the sweep).
//!
//! Sites draw their icons for a light ground. A dark mark on a clear
//! ground (GitHub's: black on nothing) all but vanishes on the sidebar's
//! dark graphite. wong shows icons as the sites made them, with one
//! exception decided here: an icon whose visible part is dark, and which
//! does not bring a ground of its own, gets a light plate in dark
//! appearance.
//!
//! The rule works on the icon's pixels and nothing else, so it is the
//! same for every site and can be tested without a window.

/// What is visible of an icon counts as dark below this average
/// luminance (0 is black, 1 is white). The dark window surface is about
/// 0.11; GitHub's mark is 0.09; a mid grey is 0.2.
pub const DARK_LUMINANCE: f64 = 0.2;

/// An icon that covers less of its square than this shows nothing worth
/// a plate (an empty or nearly empty picture).
pub const MINIMUM_COVERAGE: f64 = 0.03;

/// An icon that covers more of its square than this brings its own
/// ground (a dark tile with a light letter): it is seen as a shape on
/// any surface and is left alone.
pub const OWN_GROUND_COVERAGE: f64 = 0.9;

/// Whether an icon with these pixels needs a light plate on a dark
/// surface.
///
/// `premultiplied_rgba` holds the pixels row by row, four bytes each:
/// red, green, blue and alpha, the colours already multiplied by alpha,
/// the way AppKit bitmaps hold them. Bytes that do not make a whole
/// pixel at the end are ignored.
///
/// The luminance of a pixel is the usual weighting of its red, green and
/// blue (0.2126, 0.7152, 0.0722) taken on the stored values, without
/// undoing the sRGB curve: the question is "dark or not", and the
/// threshold was chosen on the same scale. Because the colours are
/// premultiplied, the sum of the pixels' luminance over the sum of their
/// alpha is the average luminance of the visible part.
pub fn needs_light_plate(premultiplied_rgba: &[u8]) -> bool {
    let mut pixels = 0usize;
    let mut alpha_sum = 0.0;
    let mut luminance_sum = 0.0;
    for pixel in premultiplied_rgba.as_chunks::<4>().0 {
        let [red, green, blue, alpha] = pixel.map(f64::from);
        luminance_sum += 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        alpha_sum += alpha;
        pixels += 1;
    }
    if pixels == 0 || alpha_sum == 0.0 {
        return false;
    }
    let coverage = alpha_sum / (255.0 * pixels as f64);
    if !(MINIMUM_COVERAGE..=OWN_GROUND_COVERAGE).contains(&coverage) {
        return false;
    }
    luminance_sum / alpha_sum < DARK_LUMINANCE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of `side` by `side` pixels in which the first `covered`
    /// pixels have the colour `rgb` at `alpha` and the rest are clear.
    fn picture(side: usize, covered: usize, rgb: [u8; 3], alpha: u8) -> Vec<u8> {
        let premultiply = |value: u8| (u16::from(value) * u16::from(alpha) / 255) as u8;
        let mut pixels = Vec::with_capacity(side * side * 4);
        for index in 0..side * side {
            if index < covered {
                pixels.extend([
                    premultiply(rgb[0]),
                    premultiply(rgb[1]),
                    premultiply(rgb[2]),
                    alpha,
                ]);
            } else {
                pixels.extend([0, 0, 0, 0]);
            }
        }
        pixels
    }

    #[test]
    fn a_dark_mark_on_a_clear_ground_gets_a_plate() {
        // GitHub's mark: nearly black, a little under half the square.
        assert!(needs_light_plate(&picture(
            32,
            440,
            [0x24, 0x29, 0x2F],
            255
        )));
        assert!(needs_light_plate(&picture(16, 100, [0, 0, 0], 255)));
        // Soft edges do not change the answer: half-clear black is
        // still black where it shows.
        assert!(needs_light_plate(&picture(16, 200, [0, 0, 0], 128)));
    }

    #[test]
    fn light_and_coloured_marks_are_left_alone() {
        assert!(!needs_light_plate(&picture(32, 440, [255, 255, 255], 255)));
        assert!(!needs_light_plate(&picture(
            32,
            440,
            [0xE3, 0x4F, 0x26],
            255
        )));
        assert!(!needs_light_plate(&picture(
            32,
            440,
            [0x80, 0x80, 0x80],
            255
        )));
    }

    #[test]
    fn an_icon_with_its_own_ground_is_left_alone() {
        // A black tile that fills the square is a shape on any surface.
        assert!(!needs_light_plate(&picture(32, 32 * 32, [0, 0, 0], 255)));
        assert!(!needs_light_plate(&picture(32, 1000, [10, 10, 10], 255)));
    }

    #[test]
    fn an_empty_picture_is_left_alone() {
        assert!(!needs_light_plate(&[]));
        assert!(!needs_light_plate(&picture(32, 0, [0, 0, 0], 255)));
        assert!(!needs_light_plate(&picture(32, 10, [0, 0, 0], 255)));
        // Bytes that are not a whole pixel are not read.
        assert!(!needs_light_plate(&[0, 0, 0]));
    }

    #[test]
    fn the_threshold_sits_between_the_dark_surface_and_a_mid_grey() {
        let grey = |value: u8| picture(16, 120, [value, value, value], 255);
        // The browser window's ground in dark appearance
        // (`theme::dark::CHROME_WINDOW`) is about this dark.
        assert!(needs_light_plate(&grey(0x1C)));
        assert!(needs_light_plate(&grey(0x30)));
        assert!(!needs_light_plate(&grey(0x40)));
    }
}
