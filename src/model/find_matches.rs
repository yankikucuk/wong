//! What the find bar's counter says (ADR 0042, "Find bar").
//!
//! WebKit's public find API answers only whether a match was found; the
//! find bar counts the matches with a script in the page
//! (`ui/browser_window/assets/find_matches.js`) and shows "3 / 12". This
//! module turns those two answers into one [`MatchCount`] and the
//! counter's words, so the rules can be tested without a page.

use serde::Deserialize;

use crate::localization::{Language, Text, text_in};

/// What the counter knows about the matches of the current text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchCount {
    /// Nothing is typed: the counter is empty.
    Empty,
    /// WebKit found nothing.
    NoMatches,
    /// WebKit found and selected a match; the page has `total` of them,
    /// the selected one being the `current`-th (1-based), when known.
    Matches {
        current: Option<usize>,
        total: usize,
    },
    /// WebKit found a match the script could not count (in a frame from
    /// another site, a shadow tree or a form field).
    Uncounted,
}

/// The script's answer: `{"total": n, "current": i}`, `current` 0 when
/// the selection is not one of the counted matches.
#[derive(Debug, Deserialize)]
struct ScriptAnswer {
    total: usize,
    current: usize,
}

impl MatchCount {
    /// Combines WebKit's answer (`found`) with the script's JSON answer,
    /// if it gave one. WebKit decides whether there is a match at all;
    /// the script only adds how many and which.
    pub fn from_answers(found: bool, script_answer: Option<&str>) -> MatchCount {
        if !found {
            return MatchCount::NoMatches;
        }
        let answer = script_answer.and_then(|json| serde_json::from_str::<ScriptAnswer>(json).ok());
        match answer {
            Some(answer) if answer.total > 0 => MatchCount::Matches {
                current: (1..=answer.total)
                    .contains(&answer.current)
                    .then_some(answer.current),
                total: answer.total,
            },
            _ => MatchCount::Uncounted,
        }
    }

    /// Whether the previous and next buttons are enabled: there is text
    /// to look for (`has_query`) and it was not just found missing. Before
    /// the first answer (the bar reopened on old text) they stay enabled,
    /// so ↩ and the buttons search as they always did.
    pub fn arrows_enabled(self, has_query: bool) -> bool {
        has_query && !self.is_no_matches()
    }

    /// Whether the counter shows the "nothing found" state.
    pub fn is_no_matches(self) -> bool {
        self == MatchCount::NoMatches
    }

    /// The counter's text in `language`: "3 / 12", "12 matches",
    /// "No matches" or nothing.
    pub fn counter_text(self, language: Language) -> String {
        match self {
            MatchCount::Empty => String::new(),
            MatchCount::NoMatches => text_in(language, Text::FindNoMatches).to_string(),
            MatchCount::Matches {
                current: Some(current),
                total,
            } => format!("{current} / {total}"),
            MatchCount::Matches {
                current: None,
                total,
            } => count_words(language, total),
            MatchCount::Uncounted => text_in(language, Text::FindMatchFound).to_string(),
        }
    }

    /// What VoiceOver reads for the counter: "Match 3 of 12" rather than
    /// "3 slash 12".
    pub fn spoken_text(self, language: Language) -> String {
        match self {
            MatchCount::Matches {
                current: Some(current),
                total,
            } => text_in(language, Text::FindMatchOf)
                .replace("{current}", &current.to_string())
                .replace("{total}", &total.to_string()),
            other => other.counter_text(language),
        }
    }
}

/// "1 match", "12 matches" in `language`.
fn count_words(language: Language, total: usize) -> String {
    let key = if total == 1 {
        Text::FindOneMatch
    } else {
        Text::FindMatches
    };
    text_in(language, key).replace("{count}", &total.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webkit_decides_whether_anything_was_found() {
        assert_eq!(
            MatchCount::from_answers(false, Some(r#"{"total":4,"current":1}"#)),
            MatchCount::NoMatches
        );
    }

    #[test]
    fn the_script_adds_how_many_and_which() {
        assert_eq!(
            MatchCount::from_answers(true, Some(r#"{"total":12,"current":3}"#)),
            MatchCount::Matches {
                current: Some(3),
                total: 12
            }
        );
    }

    #[test]
    fn a_selection_outside_the_counted_matches_leaves_the_position_unknown() {
        for current in [0, 13] {
            let answer = format!(r#"{{"total":12,"current":{current}}}"#);
            assert_eq!(
                MatchCount::from_answers(true, Some(&answer)),
                MatchCount::Matches {
                    current: None,
                    total: 12
                }
            );
        }
    }

    #[test]
    fn a_match_the_script_cannot_see_is_found_but_uncounted() {
        for answer in [Some(r#"{"total":0,"current":0}"#), Some("not json"), None] {
            assert_eq!(
                MatchCount::from_answers(true, answer),
                MatchCount::Uncounted
            );
        }
    }

    #[test]
    fn the_counter_reads_position_slash_total() {
        let count = MatchCount::Matches {
            current: Some(3),
            total: 12,
        };
        assert_eq!(count.counter_text(Language::English), "3 / 12");
        assert_eq!(count.counter_text(Language::Turkish), "3 / 12");
        assert_eq!(count.spoken_text(Language::English), "Match 3 of 12");
        assert_eq!(count.spoken_text(Language::Turkish), "12 eşleşmeden 3.");
    }

    #[test]
    fn without_a_position_the_counter_says_how_many() {
        let many = MatchCount::Matches {
            current: None,
            total: 12,
        };
        let one = MatchCount::Matches {
            current: None,
            total: 1,
        };
        assert_eq!(many.counter_text(Language::English), "12 matches");
        assert_eq!(one.counter_text(Language::English), "1 match");
        assert_eq!(many.counter_text(Language::Turkish), "12 eşleşme");
        assert_eq!(one.counter_text(Language::Turkish), "1 eşleşme");
    }

    #[test]
    fn nothing_found_and_nothing_typed_read_clearly() {
        assert_eq!(
            MatchCount::NoMatches.counter_text(Language::English),
            "No matches"
        );
        assert_eq!(
            MatchCount::NoMatches.counter_text(Language::Turkish),
            "Eşleşme yok"
        );
        assert_eq!(MatchCount::Empty.counter_text(Language::English), "");
        assert_eq!(
            MatchCount::Uncounted.counter_text(Language::English),
            "Found"
        );
        assert_eq!(
            MatchCount::Uncounted.counter_text(Language::Turkish),
            "Bulundu"
        );
    }

    #[test]
    fn the_arrows_work_unless_nothing_is_typed_or_nothing_was_found() {
        assert!(!MatchCount::Empty.arrows_enabled(false));
        assert!(MatchCount::Empty.arrows_enabled(true));
        assert!(!MatchCount::NoMatches.arrows_enabled(true));
        assert!(MatchCount::Uncounted.arrows_enabled(true));
        assert!(
            MatchCount::Matches {
                current: Some(1),
                total: 1
            }
            .arrows_enabled(true)
        );
        assert!(MatchCount::NoMatches.is_no_matches());
        assert!(!MatchCount::Empty.is_no_matches());
    }
}
