//! Interface density (decision 50): Airy, the default, or Compact, which
//! people who want more rows on screen can pick in Settings > Tabs.
//!
//! Sizes that change with density are functions (`sidebar_metrics`,
//! `tab_views`, `control_size`) that read the current density through
//! [`pick`]. The app sets it from the saved setting at launch and when the
//! setting changes.

use std::sync::atomic::{AtomicBool, Ordering};

/// How much room the interface gives each row and control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Density {
    /// Generous rows and padding (the default).
    Airy,
    /// Tighter rows for more on screen.
    Compact,
}

impl Density {
    /// `airy` or `compact`, whichever this density calls for.
    ///
    /// Kept apart from the process-wide setting so the choice can be
    /// tested without switching it: tests run in parallel, and other
    /// tests read sizes through [`pick`].
    pub fn pick(self, airy: f64, compact: f64) -> f64 {
        match self {
            Density::Airy => airy,
            Density::Compact => compact,
        }
    }
}

static COMPACT: AtomicBool = AtomicBool::new(false);

/// The density in use.
pub fn current() -> Density {
    if COMPACT.load(Ordering::Relaxed) {
        Density::Compact
    } else {
        Density::Airy
    }
}

/// Switches the density for views built from now on.
pub fn set(density: Density) {
    COMPACT.store(density == Density::Compact, Ordering::Relaxed);
}

/// `airy` or `compact`, whichever the current density calls for.
pub fn pick(airy: f64, compact: f64) -> f64 {
    current().pick(airy, compact)
}

#[cfg(test)]
mod tests {
    use super::*;

    // No test here calls `set`: the density is process-wide, and tests
    // that read sizes through `pick` run in parallel with these.

    #[test]
    fn the_density_picks_the_matching_size() {
        assert_eq!(Density::Compact.pick(34.0, 28.0), 28.0);
        assert_eq!(Density::Airy.pick(34.0, 28.0), 34.0);
    }

    #[test]
    fn the_interface_starts_airy() {
        assert_eq!(current(), Density::Airy);
    }
}
