//! Browsing history: one row per visit.

use rusqlite::{OptionalExtension, params};

use super::{Library, LibraryResult};

/// A reload or a page that rewrites its own URL within this many seconds
/// updates the previous visit instead of adding another row.
const REPEAT_VISIT_WINDOW_SECONDS: i64 = 60;

/// One visit, as shown in the history page and the History menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at: i64,
}

/// Choices of "Clear History…".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearRange {
    LastHour,
    Today,
    TodayAndYesterday,
    /// The last seven days, counted back from now.
    LastWeek,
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
        result.map(|_| ()).map_err(|error| error.to_string())
    }

    /// Updates the title of the latest visit to `url` (pages often set their
    /// title after loading).
    pub fn update_latest_title(&self, url: &str, title: &str) -> LibraryResult<()> {
        self.connection
            .execute(
                "UPDATE visits SET title = ?2 WHERE id = (
                     SELECT id FROM visits WHERE url = ?1 ORDER BY visited_at DESC, id DESC LIMIT 1)",
                params![url, title],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// The most recent visits, newest first, at most one per URL.
    pub fn recent_visits(&self, limit: usize) -> LibraryResult<Vec<HistoryEntry>> {
        self.query_visits(
            "SELECT id, url, title, MAX(visited_at) FROM visits
             GROUP BY url ORDER BY MAX(visited_at) DESC LIMIT ?1",
            params![limit as i64],
        )
    }

    /// Visits whose title or URL contains `query` (case-insensitive for
    /// ASCII), newest first. An empty query lists everything.
    pub fn search_visits(&self, query: &str, limit: usize) -> LibraryResult<Vec<HistoryEntry>> {
        let pattern = format!("%{}%", escape_like(query.trim()));
        self.query_visits(
            "SELECT id, url, title, visited_at FROM visits
             WHERE title LIKE ?1 ESCAPE '\\' OR url LIKE ?1 ESCAPE '\\'
             ORDER BY visited_at DESC, id DESC LIMIT ?2",
            params![pattern, limit as i64],
        )
    }

    pub fn delete_visit(&self, id: i64) -> LibraryResult<()> {
        self.connection
            .execute("DELETE FROM visits WHERE id = ?1", params![id])
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// Removes visits at or after `cutoff` ("Clear History…"). The
    /// write-ahead log is then folded into the database and emptied, so the
    /// removed visits do not linger in it.
    pub fn delete_visits_since(&self, cutoff: i64) -> LibraryResult<()> {
        self.connection
            .execute("DELETE FROM visits WHERE visited_at >= ?1", params![cutoff])
            .map_err(|error| error.to_string())?;
        self.connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|error| error.to_string())
    }

    /// Removes visits before `cutoff` (retention limit).
    pub fn delete_visits_before(&self, cutoff: i64) -> LibraryResult<()> {
        self.connection
            .execute("DELETE FROM visits WHERE visited_at < ?1", params![cutoff])
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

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
