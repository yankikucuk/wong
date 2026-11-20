//! Address field suggestions from bookmarks and history.
//!
//! Candidates are pages whose title or address contains the typed text.
//! They are ranked so that what the user most likely means comes first:
//! an address that starts with the typed text (`git` -> github.com) beats
//! one that merely contains it, bookmarks beat history, and pages visited
//! often and recently beat the rest.
//!
//! Matching happens in memory, on folded text (`model::text_folding`),
//! not in SQLite (ADR 0035, F11). The database's `LIKE` folds ASCII
//! letters only, so typed text with `Ç` or `İ` never matched, and the
//! query grouped every visit again for each key press. The library keeps
//! one [`VisitedPage`] per address instead, read once and dropped
//! whenever a visit changes; typing a word reads the visits table at
//! most once.

use std::collections::HashMap;
use std::rc::Rc;

use super::{BookmarkNode, Library, LibraryResult, NodeKind};
use crate::model::text_folding::fold;

pub use crate::model::suggestion_list::Suggestion;

/// One visited address with what suggestions need to know about it.
pub struct VisitedPage {
    /// The address, as recorded.
    url: String,
    /// The title of the latest visit.
    title: String,
    /// Address and title as they are matched (`fold`).
    folded_url: String,
    folded_title: String,
    /// How many visits the address has.
    visit_count: i64,
    /// The latest visit's time, in seconds since 1970.
    last_visited_at: i64,
}

/// What ranking needs to know about a candidate.
struct Candidate {
    /// What the address field shows.
    suggestion: Suggestion,
    /// Visits of the address; 0 for a bookmark never visited.
    visit_count: i64,
    /// The latest visit's time; 0 for a bookmark never visited.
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
        let typed = fold(typed.trim());
        if typed.is_empty() {
            return Ok(Vec::new());
        }

        let mut candidates: HashMap<String, Candidate> = HashMap::new();
        self.collect_history(&typed, &mut candidates)?;
        self.collect_bookmarks(&typed, &mut candidates)?;

        // The score is worked out once per candidate, not once per
        // comparison of the sort.
        let mut ranked: Vec<(f64, Candidate)> = candidates
            .into_values()
            .map(|candidate| (score(&candidate, &typed, now), candidate))
            .collect();
        ranked.sort_by(|(left_score, left), (right_score, right)| {
            right_score
                .total_cmp(left_score)
                .then_with(|| left.suggestion.url.cmp(&right.suggestion.url))
        });
        Ok(ranked
            .into_iter()
            .take(limit)
            .map(|(_, candidate)| candidate.suggestion)
            .collect())
    }

    /// Every visited address once, with its latest title, from memory
    /// when no visit changed since the last read.
    fn visited_pages(&self) -> LibraryResult<Rc<Vec<VisitedPage>>> {
        if let Some(pages) = self.visited_pages.borrow().as_ref() {
            return Ok(pages.clone());
        }
        // SQLite takes a bare column next to a single MAX() from the row
        // that holds the maximum: `title` is the latest visit's title.
        // (`MAX(title)` used to pick the alphabetically greatest one.)
        let mut statement = self
            .connection
            .prepare_cached("SELECT url, title, COUNT(*), MAX(visited_at) FROM visits GROUP BY url")
            .map_err(|error| error.to_string())?;
        let pages = statement
            .query_map([], |row| {
                let url: String = row.get(0)?;
                let title: String = row.get(1)?;
                Ok(VisitedPage {
                    folded_url: fold(&url),
                    folded_title: fold(&title),
                    url,
                    title,
                    visit_count: row.get(2)?,
                    last_visited_at: row.get(3)?,
                })
            })
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        let pages = Rc::new(pages);
        self.visited_pages.replace(Some(pages.clone()));
        Ok(pages)
    }

    /// Adds the visited addresses whose address or title contains
    /// `typed` (folded).
    fn collect_history(
        &self,
        typed: &str,
        candidates: &mut HashMap<String, Candidate>,
    ) -> LibraryResult<()> {
        for page in self.visited_pages()?.iter() {
            if page.folded_url.contains(typed) || page.folded_title.contains(typed) {
                candidates.insert(
                    page.url.clone(),
                    Candidate {
                        suggestion: Suggestion {
                            url: page.url.clone(),
                            title: page.title.clone(),
                            ..Suggestion::default()
                        },
                        visit_count: page.visit_count,
                        last_visited_at: page.last_visited_at,
                    },
                );
            }
        }
        Ok(())
    }

    /// Adds the bookmarks whose address or name contains `typed`
    /// (folded); a bookmark also visited keeps its visits.
    fn collect_bookmarks(
        &self,
        typed: &str,
        candidates: &mut HashMap<String, Candidate>,
    ) -> LibraryResult<()> {
        let tree = self.cached_bookmark_tree()?;
        collect_matching_bookmarks(&tree, typed, candidates);
        Ok(())
    }
}

/// Adds the bookmarks under `nodes`, in every folder, whose name or
/// address contains `typed`.
fn collect_matching_bookmarks(
    nodes: &[BookmarkNode],
    typed: &str,
    candidates: &mut HashMap<String, Candidate>,
) {
    for node in nodes {
        collect_matching_bookmarks(&node.children, typed, candidates);
        let (NodeKind::Bookmark, Some(url)) = (node.kind, &node.url) else {
            continue;
        };
        if !fold(url).contains(typed) && !fold(&node.title).contains(typed) {
            continue;
        }
        let entry = candidates.entry(url.clone()).or_insert_with(|| Candidate {
            suggestion: Suggestion {
                url: url.clone(),
                ..Suggestion::default()
            },
            visit_count: 0,
            last_visited_at: 0,
        });
        // The bookmark's own name wins over a page title from history.
        entry.suggestion.is_bookmark = true;
        entry.suggestion.title = node.title.clone();
    }
}

/// Higher is better. `typed` is folded.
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

/// `https://www.github.com/x` -> `github.com/x`, folded.
fn address_without_scheme(url: &str) -> String {
    let folded = fold(url);
    let without_scheme = folded
        .split_once("://")
        .map_or(folded.as_str(), |(_, rest)| rest);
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

    #[test]
    fn the_title_suggested_is_the_latest_one() {
        let library = Library::open_in_memory();
        // "Sign in" sorts after "Dashboard": the greatest title is not
        // the latest one.
        library
            .record_visit("https://app.example/", "Sign in – Example", NOW - 5000)
            .unwrap();
        library
            .record_visit("https://app.example/", "Dashboard – Example", NOW - 100)
            .unwrap();
        let suggestions = library.suggestions("example", NOW, 5).unwrap();
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].title, "Dashboard – Example");
    }

    #[test]
    fn capitals_outside_ascii_match() {
        let library = Library::open_in_memory();
        library
            .record_visit("https://flowers.example/", "Çiçek Sepeti", NOW)
            .unwrap();
        library
            .record_visit("https://city.example/", "İstanbul Rehberi", NOW)
            .unwrap();
        library
            .add_bookmark(None, "ÜRÜNLER", "https://shop.example/")
            .unwrap();
        for (typed, found) in [
            ("Çiçek", "https://flowers.example/"),
            ("çiçek", "https://flowers.example/"),
            ("cicek", "https://flowers.example/"),
            ("İstanbul", "https://city.example/"),
            ("istanbul", "https://city.example/"),
            ("ISTANBUL", "https://city.example/"),
            ("ürün", "https://shop.example/"),
            ("Urunler", "https://shop.example/"),
        ] {
            assert_eq!(
                urls(&library.suggestions(typed, NOW, 5).unwrap()),
                [found],
                "typed {typed}"
            );
        }
    }

    #[test]
    fn suggestions_follow_new_visits_title_changes_and_deletions() {
        let library = Library::open_in_memory();
        library
            .record_visit("https://a.example/", "Alpha", NOW - 500)
            .unwrap();
        assert_eq!(library.suggestions("alpha", NOW, 5).unwrap().len(), 1);
        // Each change is seen by the next question, although the pages
        // are kept in memory between questions.
        library
            .record_visit("https://b.example/", "Alpha two", NOW - 400)
            .unwrap();
        assert_eq!(library.suggestions("alpha", NOW, 5).unwrap().len(), 2);
        library
            .update_latest_title("https://b.example/", "Beta")
            .unwrap();
        assert_eq!(library.suggestions("alpha", NOW, 5).unwrap().len(), 1);
        assert_eq!(library.suggestions("beta", NOW, 5).unwrap().len(), 1);
        library.delete_visits_since(NOW - 450).unwrap();
        assert!(library.suggestions("beta", NOW, 5).unwrap().is_empty());
        library.delete_visits_before(NOW).unwrap();
        assert!(library.suggestions("alpha", NOW, 5).unwrap().is_empty());
        let bookmark = library
            .add_bookmark(None, "Alpha docs", "https://docs.example/")
            .unwrap();
        assert_eq!(library.suggestions("alpha", NOW, 5).unwrap().len(), 1);
        library.rename_node(bookmark, "Gamma").unwrap();
        assert!(library.suggestions("alpha", NOW, 5).unwrap().is_empty());
        library.delete_node(bookmark).unwrap();
        assert!(library.suggestions("gamma", NOW, 5).unwrap().is_empty());
    }
}
