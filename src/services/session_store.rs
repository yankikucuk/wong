//! Reading and writing the session file (see `model::session` for what it
//! holds). Kept apart from the model so the model stays free of file I/O
//! (ADR 0030).

use std::path::{Path, PathBuf};

use crate::model::session::Session;

thread_local! {
    /// The last session written, to skip writes when nothing changed.
    static LAST_SAVED: std::cell::RefCell<Option<Session>> = const { std::cell::RefCell::new(None) };
}

/// Saves `session` unless it equals the last one saved. Returns whether a
/// write happened.
pub fn save_if_changed(path: &Path, session: &Session) -> std::io::Result<bool> {
    let unchanged = LAST_SAVED.with_borrow(|last| last.as_ref() == Some(session));
    if unchanged {
        return Ok(false);
    }
    save(path, session)?;
    LAST_SAVED.set(Some(session.clone()));
    Ok(true)
}

/// Where the session is kept.
pub fn default_path() -> PathBuf {
    super::library::default_path().with_file_name("session.json")
}

/// Reads the saved session; a missing or unreadable file gives an empty
/// one (wong then starts with a single new tab).
///
/// A file that is there but cannot be read or parsed (cut short by a
/// power loss, written by a newer build) is renamed first, see
/// [`unreadable_copy_path`]: the next autosave writes or removes
/// `session.json`, and it used to take the only copy of the owner's
/// windows, pinned tabs and folders with it (ADR 0035, F03).
pub fn load(path: &Path) -> Session {
    let json = match std::fs::read_to_string(path) {
        Ok(json) => json,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Session::default(),
        Err(error) => {
            set_unreadable_file_aside(path, &error.to_string());
            return Session::default();
        }
    };
    match serde_json::from_str::<Session>(&json) {
        Ok(session) => session.sanitized(),
        Err(error) => {
            set_unreadable_file_aside(path, &error.to_string());
            Session::default()
        }
    }
}

/// Where a session file that could not be read is kept:
/// `session.json.unreadable-<seconds since 1970>` next to it. The time
/// keeps an older copy from being replaced by a later one.
pub fn unreadable_copy_path(path: &Path, seconds_since_epoch: u64) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(format!(".unreadable-{seconds_since_epoch}"));
    path.with_file_name(name)
}

/// Renames the unreadable file and says so on standard error; when the
/// rename fails too, the file stays where it is and only the note is
/// written.
fn set_unreadable_file_aside(path: &Path, reason: &str) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let copy = unreadable_copy_path(path, now);
    match std::fs::rename(path, &copy) {
        Ok(()) => eprintln!(
            "wong: the saved session could not be read ({reason}); kept as {}",
            copy.display()
        ),
        Err(rename_error) => eprintln!(
            "wong: the saved session could not be read ({reason}) and could not be set aside ({rename_error})"
        ),
    }
}

/// Writes the session, replacing the previous one. An empty session
/// removes the file.
pub fn save(path: &Path, session: &Session) -> std::io::Result<()> {
    if session.is_empty() {
        return match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let json = serde_json::to_string_pretty(session).map_err(std::io::Error::other)?;
    // Write next to the file, then rename: a crash never leaves half a file.
    // The data is flushed to the disk before the rename, so a power loss
    // right after it cannot leave the new name pointing at an empty file.
    let temporary = path.with_extension("json.partial");
    let mut file = std::fs::File::create(&temporary)?;
    std::io::Write::write_all(&mut file, json.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::session::{SavedTab, WindowSession};

    fn window(tabs: &[&str], selected: usize) -> WindowSession {
        WindowSession {
            tabs: tabs.iter().map(|tab| SavedTab::plain(*tab)).collect(),
            selected,
            ..WindowSession::default()
        }
    }

    #[test]
    fn saving_and_loading_round_trips() {
        let folder = std::env::temp_dir().join(format!("wong-session-test-{}", std::process::id()));
        let path = folder.join("session.json");
        let session = Session {
            windows: vec![window(&["https://a.com/", "https://b.org/"], 1)],
        };
        save(&path, &session).unwrap();
        assert_eq!(load(&path), session);

        save(&path, &Session::default()).unwrap();
        assert!(!path.exists());
        assert!(load(&path).is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn unchanged_sessions_are_not_written_again() {
        let folder =
            std::env::temp_dir().join(format!("wong-session-autosave-{}", std::process::id()));
        let path = folder.join("session.json");
        let session = || Session {
            windows: vec![window(&["https://a.com/"], 0)],
        };
        assert!(save_if_changed(&path, &session()).unwrap());
        assert!(!save_if_changed(&path, &session()).unwrap());
        let changed = Session {
            windows: vec![window(&["https://b.com/"], 0)],
        };
        assert!(save_if_changed(&path, &changed).unwrap());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn damaged_files_give_an_empty_session() {
        let folder =
            std::env::temp_dir().join(format!("wong-session-damaged-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("session.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(load(&path).is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_damaged_file_is_kept_aside_and_survives_the_next_save() {
        let folder =
            std::env::temp_dir().join(format!("wong-session-set-aside-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("session.json");
        let damaged = r#"{"windows":[{"tabs":["https://a.com/"],"selec"#;
        std::fs::write(&path, damaged).unwrap();

        assert!(load(&path).is_empty());
        assert!(!path.exists(), "the damaged file no longer has the name");
        // What the first autosave does with the empty session of the
        // window that opened instead.
        save(&path, &Session::default()).unwrap();

        let copies: Vec<PathBuf> = std::fs::read_dir(&folder)
            .unwrap()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|kept| {
                kept.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("session.json.unreadable-"))
            })
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), damaged);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_copy_is_named_after_the_file_and_the_time() {
        assert_eq!(
            unreadable_copy_path(Path::new("/data/wong/session.json"), 1_794_000_000),
            Path::new("/data/wong/session.json.unreadable-1794000000")
        );
    }

    #[test]
    fn a_missing_file_is_an_empty_session_and_leaves_nothing_behind() {
        let folder =
            std::env::temp_dir().join(format!("wong-session-missing-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(load(&folder.join("session.json")).is_empty());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(folder);
    }
}
