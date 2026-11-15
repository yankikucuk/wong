//! Folding text for matching what a person typed against titles and
//! addresses: case and Turkish letters must not stand in the way.
//!
//! Used by the command list (`command_palette`) and by the address
//! field's suggestions (`services::library`). SQLite's `LIKE` folds ASCII
//! letters only, so history and bookmarks are matched on text folded here
//! instead (ADR 0035, F11).

/// Lower case, with Turkish letters folded to their plain Latin ones, so
/// "klasor" finds "Klasör", "ISIK" finds "ışık" and "İstanbul" finds
/// itself: `İ` lowercases to `i` plus a combining dot, which is dropped.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        // İ lowercases to i plus a combining dot.
        .filter(|character| *character != '\u{307}')
        .map(|character| match character {
            'ı' => 'i',
            'ç' => 'c',
            'ğ' => 'g',
            'ö' => 'o',
            'ş' => 's',
            'ü' => 'u',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn case_and_turkish_letters_are_folded() {
        assert_eq!(fold("Klasör"), "klasor");
        assert_eq!(fold("IŞIK"), "isik");
        assert_eq!(fold("İstanbul"), "istanbul");
        assert_eq!(fold("Çiçek Sepeti"), "cicek sepeti");
        assert_eq!(fold("GitHub"), "github");
        // Other scripts are only lowercased.
        assert_eq!(fold("ПРИВЕТ 日本"), "привет 日本");
    }
}
