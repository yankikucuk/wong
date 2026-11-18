//! The icons a workspace or a container can have (project decisions 37,
//! 38 and 60 b, ADR 0038): SF Symbol names, one list for both, so the
//! icon grid of either dialog offers the same choices.
//!
//! The list is grouped by what people name their workspaces and
//! containers after, in this order: people and home, work, study,
//! creative, media, travel, shopping and money, nature, technology and
//! the rest. The groups hold five to seven icons and the icon grid shows
//! ten to a row, so a group does not start a row of its own; the order is
//! what keeps related icons together.
//!
//! The twelve icons of the first list (2026-11-13) are all still here,
//! so saved workspaces keep their icon. A name that is not in the list
//! (an older or a hand-edited settings file, an imported workspace) is
//! replaced when it is read, never shown: a workspace falls back to
//! [`DEFAULT`], a container to its coloured dot.
//!
//! Every name is checked to exist in the system's SF Symbols by a test in
//! `ui::design::icon_grid`, which can ask AppKit; this layer cannot.
//! Pure Rust and tested.

/// The icons in the order the grid lists them.
pub const SYMBOLS: [&str; 60] = [
    // People and home.
    "house",
    "person",
    "person.2",
    "figure.and.child.holdinghands",
    "heart",
    "pawprint",
    // Work.
    "briefcase",
    "building.2",
    "doc.text",
    "folder",
    "calendar",
    "chart.bar",
    "envelope",
    // Study.
    "book",
    "graduationcap",
    "books.vertical",
    "pencil",
    "backpack",
    "lightbulb",
    // Creative.
    "paintpalette",
    "paintbrush",
    "camera",
    "photo",
    "scissors",
    "wand.and.stars",
    // Media.
    "music.note",
    "headphones",
    "film",
    "tv",
    "gamecontroller",
    "mic",
    // Travel.
    "airplane",
    "car",
    "tram",
    "bicycle",
    "map",
    "suitcase",
    // Shopping and money.
    "cart",
    "bag",
    "creditcard",
    "building.columns",
    "banknote",
    "gift",
    // Nature.
    "leaf",
    "tree",
    "sun.max",
    "moon",
    "mountain.2",
    "flame",
    // Technology.
    "desktopcomputer",
    "laptopcomputer",
    "terminal",
    "server.rack",
    "gearshape",
    "hammer",
    // The rest.
    "star",
    "flag",
    "globe",
    "lock.shield",
    "fork.knife",
];

/// The icon a workspace gets when it has none or an unknown one: the
/// first of the list, as before the list grew.
pub const DEFAULT: &str = SYMBOLS[0];

/// Whether `symbol` is one of [`SYMBOLS`].
pub fn is_known(symbol: &str) -> bool {
    SYMBOLS.contains(&symbol)
}

/// `symbol` when it is one of [`SYMBOLS`], else [`DEFAULT`]: what a
/// workspace shows, which always has an icon.
pub fn known_or_default(symbol: &str) -> &'static str {
    SYMBOLS
        .iter()
        .find(|known| **known == symbol)
        .copied()
        .unwrap_or(DEFAULT)
}

/// `symbol` when it is one of [`SYMBOLS`], else empty: what a container
/// shows, which falls back to its coloured dot.
pub fn known_or_none(symbol: &str) -> String {
    if is_known(symbol) {
        symbol.to_string()
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        for symbol in SYMBOLS {
            assert!(seen.insert(symbol), "{symbol} is listed twice");
        }
    }

    #[test]
    fn the_first_list_is_still_there_in_full() {
        // Saved workspaces use these; dropping one would change their icon.
        for symbol in [
            "house",
            "briefcase",
            "book",
            "graduationcap",
            "hammer",
            "paintpalette",
            "music.note",
            "gamecontroller",
            "cart",
            "airplane",
            "heart",
            "star",
        ] {
            assert!(is_known(symbol), "{symbol} must stay valid");
        }
        assert_eq!(DEFAULT, "house");
    }

    #[test]
    fn unknown_names_fall_back() {
        assert_eq!(known_or_default("leaf"), "leaf");
        assert_eq!(known_or_default("no.such.symbol"), DEFAULT);
        assert_eq!(known_or_default(""), DEFAULT);
        assert_eq!(known_or_none("leaf"), "leaf");
        assert_eq!(known_or_none("rm -rf"), "");
    }
}
