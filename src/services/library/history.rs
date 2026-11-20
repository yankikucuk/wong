//! Browsing history: one row per visit.

use rusqlite::{OptionalExtension, params};

use super::{Library, LibraryResult};

/// A reload or a page that rewrites its own URL within this many seconds
/// updates the previous visit instead of adding another row.
const REPEAT_VISIT_WINDOW_SECONDS: i64 = 60;

/// One visit, as shown in the history page and the History menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    /// The visit's row, for deleting it and for paging (`search_visits_before`).
    pub id: i64,
    /// The address visited, as WebKit reported it.
    pub url: String,
    /// The page title of this visit; empty when the page had none.
    pub title: String,
    /// Seconds since 1970.
    pub visited_at: i64,
}

/// Choices of "Clear History…".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearRange {
    /// The last sixty minutes, counted back from now.
    LastHour,
    /// Since local midnight.
    Today,
    /// Since yesterday's local midnight, taken as 24 hours before today's.
    TodayAndYesterday,
    /// The last seven days, counted back from now.
    LastWeek,
    /// Everything ever recorded.
    All,
}

impl ClearRange {
    /// The earliest visit time removed, given the current time and the
    /// start of today (local midnight), both in seconds.
    pub fn cutoff(self, now: i64, start_of_today: i64) -> i64 {
        match self {
            ClearRange::LastHour => now - 60 * 60,
            ClearRange::Today => start_of_today,
            ClearRange::TodayAndYesterday => start_of_today - 24 * 60 * 60,
            ClearRange::LastWeek => now - 7 * 24 * 60 * 60,
            ClearRange::All => i64::MIN,
        }
    }
}

impl Library {
    /// Records a finished page load.
    pub fn record_visit(&self, url: &str, title: &str, at: i64) -> LibraryResult<()> {
        let latest: Option<(i64, String, i64)> = self
            .connection
            .query_row(
                "SELECT id, url, visited_at FROM visits ORDER BY visited_at DESC, id DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(|error| error.to_string())?;

        let result = match latest {
            Some((id, latest_url, latest_at))
                if latest_url == url
                    && (0..REPEAT_VISIT_WINDOW_SECONDS).contains(&(at - latest_at)) =>
            {
                self.connection.execute(
                    "UPDATE visits SET title = ?1, visited_at = ?2 WHERE id = ?3",
                    params![title, at, id],
                )
            }
            _ => self.connection.execute(
                "INSERT INTO visits (url, title, visited_at) VALUES (?1, ?2, ?3)",
                params![url, title, at],
            ),
        };
        result.map_err(|error| error.to_string())?;
        self.visits_changed();
        Ok(())
    }

    /// Updates the title of the latest visit to `url` (pages often set their
    /// title after loading). A title that is already the stored one
    /// writes nothing and leaves what is kept in memory alone.
    pub fn update_latest_title(&self, url: &str, title: &str) -> LibraryResult<()> {
        let changed = self
            .connection
            .prepare_cached(
                "UPDATE visits SET title = ?2 WHERE title <> ?2 AND id = (
                     SELECT id FROM visits WHERE url = ?1 ORDER BY visited_at DESC, id DESC LIMIT 1)",
            )
            .and_then(|mut statement| statement.execute(params![url, title]))
            .map_err(|error| error.to_string())?;
        if changed > 0 {
            self.visits_changed();
        }
        Ok(())
    }

    /// The most recent visits, newest first, at most one per URL.
    ///
    /// The visits are walked from the newest back (`visits_by_time`) and
    /// one is taken when no later visit to its address exists
    /// (`visits_by_url_and_time`), so the walk ends after `limit` pages.
    /// Grouping by address, as before, read and sorted the whole table
    /// for a menu of fifteen entries (ADR 0035, F10).
    pub fn recent_visits(&self, limit: usize) -> LibraryResult<Vec<HistoryEntry>> {
        self.query_visits(
            "SELECT id, url, title, visited_at FROM visits AS visit
             WHERE NOT EXISTS (
                 SELECT 1 FROM visits AS later
                 WHERE later.url = visit.url
                   AND (later.visited_at, later.id) > (visit.visited_at, visit.id))
             ORDER BY visited_at DESC, id DESC LIMIT ?1",
            params![limit as i64],
        )
    }

    /// Visits whose title or URL contains `query` (case-insensitive for
    /// ASCII), newest first. An empty query lists everything.
    pub fn search_visits(&self, query: &str, limit: usize) -> LibraryResult<Vec<HistoryEntry>> {
        self.search_visits_before(query, None, limit)
    }

    /// Like [`Self::search_visits`], continuing after the visit `before`
    /// (its time and id): the next page of a list that is read in parts.
    /// The history page could show only its newest 1,000 visits before
    /// (ADR 0035, F22).
    pub fn search_visits_before(
        &self,
        query: &str,
        before: Option<(i64, i64)>,
        limit: usize,
    ) -> LibraryResult<Vec<HistoryEntry>> {
        let pattern = format!("%{}%", escape_like(query.trim()));
        let (before_time, before_id) = before.unzip();
        self.query_visits(
            "SELECT id, url, title, visited_at FROM visits
             WHERE (title LIKE ?1 ESCAPE '\\' OR url LIKE ?1 ESCAPE '\\')
               AND (?3 IS NULL OR (visited_at, id) < (?3, ?4))
             ORDER BY visited_at DESC, id DESC LIMIT ?2",
            params![pattern, limit as i64, before_time, before_id],
        )
    }

    /// Removes one visit (the history page's delete button).
    pub fn delete_visit(&self, id: i64) -> LibraryResult<()> {
        self.connection
            .execute("DELETE FROM visits WHERE id = ?1", params![id])
            .map_err(|error| error.to_string())?;
        self.visits_changed();
        Ok(())
    }

    /// Removes visits at or after `cutoff` ("Clear History…"). The
    /// write-ahead log is then folded into the database and emptied, so the
    /// removed visits do not linger in it.
    pub fn delete_visits_since(&self, cutoff: i64) -> LibraryResult<()> {
        self.connection
            .execute("DELETE FROM visits WHERE visited_at >= ?1", params![cutoff])
            .map_err(|error| error.to_string())?;
        self.visits_changed();
        self.connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|error| error.to_string())
    }

    /// Removes visits before `cutoff` (retention limit).
    pub fn delete_visits_before(&self, cutoff: i64) -> LibraryResult<()> {
        self.connection
            .execute("DELETE FROM visits WHERE visited_at < ?1", params![cutoff])
            .map_err(|error| error.to_string())?;
        self.visits_changed();
        Ok(())
    }

    /// Runs a `SELECT id, url, title, visited_at` query.
    fn query_visits(
        &self,
        sql: &str,
        parameters: impl rusqlite::Params,
    ) -> LibraryResult<Vec<HistoryEntry>> {
        let mut statement = self
            .connection
            .prepare(sql)
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(parameters, |row| {
                Ok(HistoryEntry {
                    id: row.get(0)?,
                    url: row.get(1)?,
                    title: row.get(2)?,
                    visited_at: row.get(3)?,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<_, _>>()
            .map_err(|error| error.to_string())
    }
}

/// Escapes `%`, `_` and `\` so user text matches literally in `LIKE`.
fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visits_are_recorded_and_listed_newest_first() {
        let library = Library::open_in_memory();
        library.record_visit("https://a.com/", "A", 100).unwrap();
        library.record_visit("https://b.com/", "B", 200).unwrap();
        let recent = library.recent_visits(10).unwrap();
        assert_eq!(
            recent
                .iter()
                .map(|entry| entry.title.as_str())
                .collect::<Vec<_>>(),
            ["B", "A"]
        );
    }

    #[test]
    fn quick_repeat_of_the_same_url_updates_the_last_visit() {
        let library = Library::open_in_memory();
        library.record_visit("https://a.com/", "A", 100).unwrap();
        library
            .record_visit("https://a.com/", "A again", 130)
            .unwrap();
        let all = library.search_visits("", 10).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].title, "A again");

        library
            .record_visit("https://a.com/", "A later", 1000)
            .unwrap();
        assert_eq!(library.search_visits("", 10).unwrap().len(), 2);
    }

    #[test]
    fn recent_visits_show_each_url_once() {
        let library = Library::open_in_memory();
        library.record_visit("https://a.com/", "A", 100).unwrap();
        library.record_visit("https://b.com/", "B", 200).unwrap();
        library.record_visit("https://a.com/", "A", 300).unwrap();
        let recent = library.recent_visits(10).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].url, "https://a.com/");
    }

    #[test]
    fn recent_visits_take_the_latest_title_and_stop_at_the_limit() {
        let library = Library::open_in_memory();
        library
            .record_visit("https://a.com/", "Sign in", 100)
            .unwrap();
        library.record_visit("https://b.com/", "B", 200).unwrap();
        library.record_visit("https://c.com/", "C", 250).unwrap();
        library
            .record_visit("https://a.com/", "Dashboard", 300)
            .unwrap();
        // Two visits to one address in the same second count once.
        library.record_visit("https://b.com/", "B", 400).unwrap();
        library.record_visit("https://c.com/", "C", 400).unwrap();
        library
            .record_visit("https://b.com/", "B again", 400)
            .unwrap();
        let recent = library.recent_visits(10).unwrap();
        let listed: Vec<(&str, &str)> = recent
            .iter()
            .map(|entry| (entry.url.as_str(), entry.title.as_str()))
            .collect();
        assert_eq!(
            listed,
            [
                ("https://b.com/", "B again"),
                ("https://c.com/", "C"),
                ("https://a.com/", "Dashboard"),
            ]
        );
        assert_eq!(library.recent_visits(2).unwrap().len(), 2);
    }

    #[test]
    fn an_unchanged_title_is_not_a_change() {
        let library = Library::open_in_memory();
        library
            .record_visit("https://a.com/", "Inbox", 100)
            .unwrap();
        let before = library.change_count();
        library
            .update_latest_title("https://a.com/", "Inbox")
            .unwrap();
        assert_eq!(library.change_count(), before);
        library
            .update_latest_title("https://a.com/", "(1) Inbox")
            .unwrap();
        assert_eq!(library.change_count(), before + 1);
    }

    #[test]
    fn a_long_history_is_read_page_by_page_without_gaps_or_repeats() {
        let library = Library::open_in_memory();
        // 25 visits, several of them in the same second.
        for number in 0..25i64 {
            library
                .record_visit(
                    &format!("https://site{number}.example/"),
                    "Page",
                    1_000 + number / 3,
                )
                .unwrap();
        }
        let whole = library.search_visits("", 100).unwrap();
        assert_eq!(whole.len(), 25);
        let mut paged = Vec::new();
        let mut before = None;
        loop {
            let page = library.search_visits_before("", before, 10).unwrap();
            let Some(last) = page.last() else { break };
            before = Some((last.visited_at, last.id));
            paged.extend(page);
        }
        assert_eq!(paged, whole);
        // The search text applies to later pages too.
        let first = library.search_visits_before("site1", None, 5).unwrap();
        let last = first.last().unwrap();
        let rest = library
            .search_visits_before("site1", Some((last.visited_at, last.id)), 50)
            .unwrap();
        assert_eq!(first.len() + rest.len(), 11);
        assert!(rest.iter().all(|entry| entry.url.contains("site1")));
    }

    #[test]
    fn search_matches_title_or_url_literally() {
        let library = Library::open_in_memory();
        library
            .record_visit("https://rust-lang.org/", "Rust", 100)
            .unwrap();
        library
            .record_visit("https://example.com/100%_off", "Sale", 200)
            .unwrap();
        assert_eq!(library.search_visits("rust", 10).unwrap().len(), 1);
        assert_eq!(library.search_visits("100%_", 10).unwrap().len(), 1);
        assert_eq!(library.search_visits("1000", 10).unwrap().len(), 0);
    }

    #[test]
    fn titles_update_on_the_latest_visit() {
        let library = Library::open_in_memory();
        library.record_visit("https://a.com/", "", 100).unwrap();
        library
            .update_latest_title("https://a.com/", "Loaded")
            .unwrap();
        assert_eq!(library.recent_visits(1).unwrap()[0].title, "Loaded");
    }

    #[test]
    fn clearing_and_retention_remove_the_right_visits() {
        let library = Library::open_in_memory();
        for (index, at) in [100, 200, 300].into_iter().enumerate() {
            library
                .record_visit(&format!("https://{index}.com/"), "", at)
                .unwrap();
        }
        library.delete_visits_since(250).unwrap();
        library.delete_visits_before(150).unwrap();
        let left = library.search_visits("", 10).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].visited_at, 200);
    }

    #[test]
    fn clear_ranges_compute_cutoffs() {
        let now = 1_000_000;
        let midnight = 990_000;
        assert_eq!(ClearRange::LastHour.cutoff(now, midnight), now - 3600);
        assert_eq!(ClearRange::Today.cutoff(now, midnight), midnight);
        assert_eq!(
            ClearRange::TodayAndYesterday.cutoff(now, midnight),
            midnight - 86_400
        );
        assert_eq!(ClearRange::LastWeek.cutoff(now, midnight), now - 604_800);
        assert_eq!(ClearRange::All.cutoff(now, midnight), i64::MIN);
    }
}
