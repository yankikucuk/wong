//! Running menu commands from the address field (project decision 42),
//! like Zen's address bar actions: typing part of a command's name ("split",
//! "compact", "yeni klasör") lists matching commands above the page
//! suggestions, and choosing one runs it as if picked from the menu.
//!
//! This module decides which commands match what was typed, and how well.
//! It is pure and tested; `menu_shortcuts` supplies the commands and
//! performs the chosen one.

/// Most commands listed at once.
pub const MAXIMUM_COMMANDS: usize = 3;
/// Shorter input lists no commands (too many would match).
const MINIMUM_QUERY_CHARACTERS: usize = 2;

/// How well `title` matches `query`: lower is better, `None` when it does
/// not match. Every typed word must start a word of the title (case and
/// Turkish letters do not matter). Input that looks like an address never
/// matches.
pub fn score(query: &str, title: &str) -> Option<usize> {
    let query = fold(query.trim());
    if query.chars().count() < MINIMUM_QUERY_CHARACTERS || looks_like_address(&query) {
        return None;
    }
    let title = fold(title);
    let title_words: Vec<&str> = words(&title);
    let query_words: Vec<&str> = words(&query);
    if query_words.is_empty() {
        return None;
    }
    let mut positions = Vec::new();
    for query_word in &query_words {
        let position = title_words
            .iter()
            .position(|title_word| title_word.starts_with(query_word))?;
        positions.push(position);
    }
    // The title starting with the query ranks first, then earlier words.
    let first = positions.iter().copied().min().unwrap_or(0);
    Some(if title.starts_with(&query) {
        0
    } else {
        1 + first
    })
}

/// Indices of the best matches among `titles`, best first, at most
/// `MAXIMUM_COMMANDS`.
pub fn best_matches(query: &str, titles: &[String]) -> Vec<usize> {
    let mut scored: Vec<(usize, usize)> = titles
        .iter()
        .enumerate()
        .filter_map(|(index, title)| score(query, title).map(|score| (score, index)))
        .collect();
    scored.sort();
    scored
        .into_iter()
        .map(|(_, index)| index)
        .take(MAXIMUM_COMMANDS)
        .collect()
}

fn looks_like_address(query: &str) -> bool {
    query.contains(['.', '/', ':']) && !query.contains(' ')
}

/// Lower case, with Turkish letters folded to their plain Latin ones, so
/// "klasor" finds "Klasör" and "ISIK" finds "ışık".
fn fold(text: &str) -> String {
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

fn words(text: &str) -> Vec<&str> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_words_must_start_title_words() {
        assert!(score("split", "Close Split View").is_some());
        assert!(score("cl spl", "Close Split View").is_some());
        assert!(score("plit", "Close Split View").is_none());
        assert!(score("x", "Close Split View").is_none());
    }

    #[test]
    fn turkish_letters_fold() {
        assert!(score("yeni klasor", "Yeni Klasör…").is_some());
        assert!(score("yeni klas", "Yeni Klasör…").is_some());
        assert!(score("isim", "İsim Ver").is_some());
        assert!(score("ISIK", "ışık").is_some());
    }

    #[test]
    fn addresses_are_not_commands() {
        assert!(score("github.com", "GitHub").is_none());
        assert!(score("https://a", "Https").is_none());
    }

    #[test]
    fn titles_starting_with_the_query_come_first() {
        let titles = vec![
            "Close Split View".to_string(),
            "Split 2 Tabs".to_string(),
            "Reload Page".to_string(),
        ];
        assert_eq!(best_matches("split", &titles), vec![1, 0]);
        assert!(best_matches("zzz", &titles).is_empty());
    }
}
