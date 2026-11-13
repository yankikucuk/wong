//! Address field suggestions from bookmarks and history.
//!
//! Candidates are pages whose title or address contains the typed text.
//! They are ranked so that what the user most likely means comes first:
//! an address that starts with the typed text (`git` -> github.com) beats
//! one that merely contains it, bookmarks beat history, and pages visited
//! often and recently beat the rest.

use std::collections::HashMap;

use rusqlite::params;

use super::{Library, LibraryResult};

/// Rows read from each source before ranking.
const CANDIDATE_LIMIT: i64 = 200;

/// A page (or, from `command_palette`, a menu command) the address field
/// can offer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    pub is_bookmark: bool,
    /// A menu command to run instead of a page to open (decision 42).
    pub command: Option<String>,
    /// The line under the title for commands: menu and shortcut.
    pub detail: String,
}

/// What ranking needs to know about a candidate.
struct Candidate {
    suggestion: Suggestion,
    visit_count: i64,
    last_visited_at: i64,
}

impl Library {
    /// Up to `limit` suggestions for `typed`, best first. Empty input gives
    /// no suggestions.
    pub fn suggestions(
        &self,
        typed: &str,
        now: i64,
        limit: usize,
    ) -> LibraryResult<Vec<Suggestion>> {
        let typed = typed.trim().to_lowercase();
        if typed.is_empty() {
            return Ok(Vec::new());
        }
        let pattern = format!(
            "%{}%",
            typed
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );

        let mut candidates: HashMap<String, Candidate> = HashMap::new();
        self.collect_history(&pattern, &mut candidates)?;
        self.collect_bookmarks(&pattern, &mut candidates)?;

        let mut ranked: Vec<Candidate> = candidates.into_values().collect();
        ranked.sort_by(|left, right| {
            score(right, &typed, now)
                .total_cmp(&score(left, &typed, now))
                .then_with(|| left.suggestion.url.cmp(&right.suggestion.url))
        });
        Ok(ranked
            .into_iter()
            .take(limit)
            .map(|candidate| candidate.suggestion)
            .collect())
    }

    fn collect_history(
        &self,
        pattern: &str,
        candidates: &mut HashMap<String, Candidate>,
    ) -> LibraryResult<()> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT url, MAX(title), COUNT(*), MAX(visited_at) FROM visits
                 WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\'
                 GROUP BY url ORDER BY MAX(visited_at) DESC LIMIT ?2",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![pattern, CANDIDATE_LIMIT], |row| {
                Ok(Candidate {
                    suggestion: Suggestion {
                        url: row.get(0)?,
                        title: row.get(1)?,
                        ..Suggestion::default()
                    },
                    visit_count: row.get(2)?,
                    last_visited_at: row.get(3)?,
                })
            })
            .map_err(|error| error.to_string())?;
        for candidate in rows {
            let candidate = candidate.map_err(|error| error.to_string())?;
            candidates.insert(candidate.suggestion.url.clone(), candidate);
        }
        Ok(())
    }

    fn collect_bookmarks(
        &self,
        pattern: &str,
        candidates: &mut HashMap<String, Candidate>,
    ) -> LibraryResult<()> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT url, title FROM bookmarks
                 WHERE kind = 'bookmark' AND (url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\')
                 LIMIT ?2",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![pattern, CANDIDATE_LIMIT], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| error.to_string())?;
        for row in rows {
            let (url, title) = row.map_err(|error| error.to_string())?;
            let entry = candidates.entry(url.clone()).or_insert_with(|| Candidate {
                suggestion: Suggestion {
                    url,
                    title: title.clone(),
                    is_bookmark: true,
                    ..Suggestion::default()
                },
                visit_count: 0,
                last_visited_at: 0,
            });
            // The bookmark's own name wins over a page title from history.
            entry.suggestion.is_bookmark = true;
            entry.suggestion.title = title;
        }
        Ok(())
    }
}

/// Higher is better.
fn score(candidate: &Candidate, typed: &str, now: i64) -> f64 {
    let address = address_without_scheme(&candidate.suggestion.url);
    let mut score = 0.0;
    if address.starts_with(typed) {
        score += 100.0;
    } else if address.contains(typed) {
        score += 20.0;
    }
    if candidate.suggestion.is_bookmark {
        score += 40.0;
    }
    // Diminishing returns: the tenth visit matters less than the second.
    score += (candidate.visit_count as f64 + 1.0).ln() * 10.0;
    let days_ago = ((now - candidate.last_visited_at).max(0) as f64) / 86_400.0;
    if candidate.last_visited_at > 0 {
        score += 20.0 / (1.0 + days_ago);
    }
    // Shorter addresses (home pages) before deep links.
    score - address.len() as f64 * 0.05
}

/// `https://www.github.com/x` -> `github.com/x`, lowercased.
fn address_without_scheme(url: &str) -> String {
    let lower = url.to_lowercase();
    let without_scheme = lower
        .split_once("://")
        .map_or(lower.as_str(), |(_, rest)| rest);
    without_scheme
        .strip_prefix("www.")
        .unwrap_or(without_scheme)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 10_000_000;

    fn urls(suggestions: &[Suggestion]) -> Vec<&str> {
        suggestions
            .iter()
            .map(|suggestion| suggestion.url.as_str())
            .collect()
    }

    #[test]
    fn empty_input_suggests_nothing() {
        let library = Library::open_in_memory();
        library
            .record_visit("https://github.com/", "GitHub", NOW)
            .unwrap();
        assert!(library.suggestions("  ", NOW, 5).unwrap().is_empty());
    }

    #[test]
    fn address_prefix_beats_a_match_in_the_title() {
        let library = Library::open_in_memory();
        library
            .record_visit("https://news.site/", "Git tips", NOW)
            .unwrap();
        library
            .record_visit("https://www.github.com/", "GitHub", NOW - 1000)
            .unwrap();
        assert_eq!(
            urls(&library.suggestions("git", NOW, 5).unwrap()),
            ["https://www.github.com/", "https://news.site/"]
        );
    }

    #[test]
    fn bookmarks_are_suggested_with_their_own_name() {
        let library = Library::open_in_memory();
        library
            .record_visit("https://rust-lang.org/", "Rust Programming Language", NOW)
            .unwrap();
        library
            .add_bookmark(None, "Rust home", "https://rust-lang.org/")
            .unwrap();
        let suggestions = library.suggestions("rust", NOW, 5).unwrap();
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].title, "Rust home");
        assert!(suggestions[0].is_bookmark);
    }

    #[test]
    fn frequent_pages_rank_higher() {
        let library = Library::open_in_memory();
        for day in 0..5 {
            library
                .record_visit("https://docs.rs/", "Docs", NOW - day * 86_400)
                .unwrap();
        }
        library
            .record_visit("https://docs.example.org/", "Docs", NOW)
            .unwrap();
        assert_eq!(
            urls(&library.suggestions("docs", NOW, 5).unwrap())[0],
            "https://docs.rs/"
        );
    }

    #[test]
    fn limit_is_respected() {
        let library = Library::open_in_memory();
        for index in 0..10 {
            library
                .record_visit(&format!("https://site{index}.com/"), "Site", NOW - index)
                .unwrap();
        }
        assert_eq!(library.suggestions("site", NOW, 4).unwrap().len(), 4);
    }
}
