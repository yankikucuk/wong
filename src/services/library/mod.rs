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

use std::cell::RefCell;
use std::path::{Path, PathBuf};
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
pub struct Library {
    connection: Connection,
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
        Ok(Library { connection })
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
        let cutoff = now() - days * 24 * 60 * 60;
        with_library(|library| library.delete_visits_before(cutoff));
    }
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
}
