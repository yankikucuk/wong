//! The user's library: browsing history and bookmarks, kept in one SQLite
//! database on this Mac (`~/Library/Application Support/wong/library.sqlite3`).
//!
//! Nothing here touches the network or iCloud. Private windows never write
//! to the library (the window controller checks the browsing mode before
//! recording a visit).
//!
//! Pure Rust over `rusqlite`; every query is unit tested against an
//! in-memory database. The app opens one `Library` at launch and reaches it
//! through [`with_library`] on the main thread.

mod bookmarks;
pub mod bookmarks_html;
mod history;
mod suggestions;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

pub use bookmarks::{BookmarkNode, NodeId, NodeKind};
pub use history::{ClearRange, HistoryEntry};
pub use suggestions::Suggestion;

/// Schema migrations, applied in order. `PRAGMA user_version` records how
/// many have run. Never edit a shipped migration; append a new one.
const MIGRATIONS: [&str; 2] = [
    r#"
    CREATE TABLE visits (
        id          INTEGER PRIMARY KEY,
        url         TEXT    NOT NULL,
        title       TEXT    NOT NULL DEFAULT '',
        visited_at  INTEGER NOT NULL
    );
    CREATE INDEX visits_by_time ON visits (visited_at);
    CREATE INDEX visits_by_url  ON visits (url);

    CREATE TABLE bookmarks (
        id          INTEGER PRIMARY KEY,
        parent_id   INTEGER REFERENCES bookmarks (id) ON DELETE CASCADE,
        kind        TEXT    NOT NULL CHECK (kind IN ('folder', 'bookmark')),
        title       TEXT    NOT NULL,
        url         TEXT,
        position    INTEGER NOT NULL,
        created_at  INTEGER NOT NULL
    );
    CREATE INDEX bookmarks_by_parent ON bookmarks (parent_id, position);
    CREATE INDEX bookmarks_by_url    ON bookmarks (url);
"#,
    // 2 (decision 46): finding a page's latest visit (recording a title,
    // suggestions) reads one index instead of every visit to the URL.
    r#"
    DROP INDEX visits_by_url;
    CREATE INDEX visits_by_url_and_time ON visits (url, visited_at);
"#,
];

/// Errors are reported as text: the UI only ever logs them.
pub type LibraryResult<T> = Result<T, String>;

/// An open library database.
///
/// Two things are kept in memory between reads, because they were read
/// from the database far more often than they change (ADR 0035, F10 and
/// F11): the bookmark tree, and one summary per visited page for the
/// address field's suggestions. Every write to bookmarks or visits goes
/// through this type and drops the copy it made stale, so a read never
/// sees old data.
pub struct Library {
    connection: Connection,
    /// The bookmark tree as last read; `None` after a bookmark changed.
    bookmark_tree: RefCell<Option<Rc<Vec<BookmarkNode>>>>,
    /// The visited pages as last read; `None` after a visit changed.
    visited_pages: RefCell<Option<Rc<Vec<suggestions::VisitedPage>>>>,
    /// Counts the changes to bookmarks and visits, so that what was
    /// built from the library (the History and Bookmarks menus) can tell
    /// whether it is still current.
    change_count: Cell<u64>,
}

impl Library {
    /// Opens (creating if needed) the database at `path` and migrates it.
    pub fn open(path: &Path) -> LibraryResult<Library> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        let connection = Connection::open(path).map_err(|error| error.to_string())?;
        Library::prepare(connection)
    }

    /// A throwaway database, for tests.
    #[cfg(test)]
    pub fn open_in_memory() -> Library {
        Library::prepare(Connection::open_in_memory().expect("in-memory database"))
            .expect("migrations")
    }

    fn prepare(connection: Connection) -> LibraryResult<Library> {
        // WAL with `synchronous = NORMAL` is crash-safe and does not wait
        // for the disk on every visit. `secure_delete` overwrites deleted
        // history instead of leaving it readable in free pages.
        connection
            .execute_batch(
                "PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL; PRAGMA secure_delete = ON;",
            )
            .map_err(|error| error.to_string())?;
        let applied: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(applied as usize) {
            connection
                .execute_batch(&format!(
                    "BEGIN; {migration} PRAGMA user_version = {}; COMMIT;",
                    index + 1
                ))
                .map_err(|error| error.to_string())?;
        }
        Ok(Library {
            connection,
            bookmark_tree: RefCell::new(None),
            visited_pages: RefCell::new(None),
            change_count: Cell::new(0),
        })
    }

    /// How many times bookmarks or visits changed since the library was
    /// opened.
    pub fn change_count(&self) -> u64 {
        self.change_count.get()
    }

    /// A bookmark was added, changed, moved or removed.
    fn bookmarks_changed(&self) {
        self.bookmark_tree.replace(None);
        self.change_count.set(self.change_count.get() + 1);
    }

    /// A visit was added, changed or removed.
    fn visits_changed(&self) {
        self.visited_pages.replace(None);
        self.change_count.set(self.change_count.get() + 1);
    }

    /// Runs `work` in one transaction: all of its statements take effect
    /// or none does. Inside a transaction that is already open, `work`
    /// simply joins it.
    fn in_transaction<T>(&self, work: impl FnOnce() -> LibraryResult<T>) -> LibraryResult<T> {
        if !self.connection.is_autocommit() {
            return work();
        }
        self.connection
            .execute_batch("BEGIN")
            .map_err(|error| error.to_string())?;
        let result = work();
        let finish = if result.is_ok() { "COMMIT" } else { "ROLLBACK" };
        let finished = self.connection.execute_batch(finish);
        if finished.is_err() {
            // A failed COMMIT leaves the transaction open, and every later
            // write would join it and never be saved: end it here.
            let _ = self.connection.execute_batch("ROLLBACK");
        }
        if result.is_err() || finished.is_err() {
            // What was read inside the transaction was rolled back with it.
            self.bookmark_tree.replace(None);
            self.visited_pages.replace(None);
        }
        finished.map_err(|error| error.to_string())?;
        result
    }
}

/// Where the library lives for the current user.
pub fn default_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join("Library/Application Support/wong/library.sqlite3")
}

/// Seconds since 1970, the time unit stored in the database.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

thread_local! {
    /// The app's library, opened by [`open_shared`]. UI code runs on the
    /// main thread only.
    static SHARED: RefCell<Option<Library>> = const { RefCell::new(None) };
}

/// Opens the shared library at launch and drops expired history.
pub fn open_shared() {
    match Library::open(&default_path()) {
        Ok(library) => {
            SHARED.set(Some(library));
            prune_history();
        }
        Err(error) => eprintln!("wong: history and bookmarks unavailable: {error}"),
    }
}

/// Removes visits older than the retention the user chose (settings).
pub fn prune_history() {
    if let crate::services::settings::HistoryRetention::Days(days) =
        crate::services::settings::history_retention()
    {
        let cutoff = retention_cutoff(now(), days);
        with_library(|library| library.delete_visits_before(cutoff));
    }
}

/// The earliest visit time kept when visits stay `days` days, counted
/// back from `now`. Saturating: the number of days comes from the
/// defaults database, where any positive number is accepted, and a huge
/// one must keep everything rather than overflow (a panic in a debug
/// build, and in a release build a wrapped cutoff that could lie in the
/// future and remove every visit).
fn retention_cutoff(now: i64, days: i64) -> i64 {
    const SECONDS_PER_DAY: i64 = 24 * 60 * 60;
    now.saturating_sub(days.saturating_mul(SECONDS_PER_DAY))
}

/// Runs `action` with the shared library. Returns `None` when it could not
/// be opened; failures are logged, never shown as crashes.
pub fn with_library<T>(action: impl FnOnce(&Library) -> LibraryResult<T>) -> Option<T> {
    SHARED.with_borrow(|library| {
        let library = library.as_ref()?;
        match action(library) {
            Ok(value) => Some(value),
            Err(error) => {
                eprintln!("wong: library error: {error}");
                None
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_run_once() {
        let library = Library::open_in_memory();
        let version: i64 = library
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version as usize, MIGRATIONS.len());
        // Preparing again must not re-run anything.
        let again = Library::prepare(library.connection).unwrap();
        let version: i64 = again
            .connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version as usize, MIGRATIONS.len());
    }

    #[test]
    fn a_failed_commit_does_not_leave_the_transaction_open() {
        let library = Library::open_in_memory();
        // A deferred foreign key check fails at COMMIT, not at the insert.
        let result = library.in_transaction(|| {
            library
                .connection
                .execute_batch(
                    "PRAGMA defer_foreign_keys = ON;
                     INSERT INTO bookmarks (parent_id, kind, title, position, created_at)
                     VALUES (999, 'folder', 'Orphan', 0, 0);",
                )
                .map_err(|error| error.to_string())
        });
        assert!(result.is_err());
        assert!(library.connection.is_autocommit());
        library.add_folder(None, "Saved").unwrap();
        assert!(
            library.connection.is_autocommit(),
            "the write was committed"
        );
        let titles: Vec<String> = library
            .bookmark_tree()
            .unwrap()
            .into_iter()
            .map(|node| node.title)
            .collect();
        assert_eq!(titles, ["Saved"]);
    }

    #[test]
    fn a_huge_retention_keeps_every_visit() {
        let now = 1_794_000_000;
        assert_eq!(retention_cutoff(now, 1), now - 86_400);
        assert_eq!(retention_cutoff(now, 30), now - 30 * 86_400);
        // A hand-edited setting of absurdly many days: the cutoff lies
        // before 1970, so nothing is removed.
        assert!(retention_cutoff(now, i64::MAX / 1_000) < 0);
        assert!(retention_cutoff(now, i64::MAX) < 0);
        let library = Library::open_in_memory();
        library
            .record_visit("https://example.com/", "", now)
            .unwrap();
        library
            .delete_visits_before(retention_cutoff(now, i64::MAX))
            .unwrap();
        assert_eq!(library.recent_visits(10).unwrap().len(), 1);
    }
}
