//! The open windows and tabs, saved when wong quits and restored when it
//! starts again (project decision 30, 7f).
//!
//! Only standard windows are saved: private windows leave nothing behind.
//! The file is `~/Library/Application Support/wong/session.json` and holds
//! nothing but addresses and which tab was selected. Pure Rust and tested;
//! the window controller collects and restores the windows.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// At most this many tabs are restored per window, so a damaged or huge
/// file cannot open hundreds of pages at once.
const MAXIMUM_TABS_PER_WINDOW: usize = 100;

/// All saved windows, front to back.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub windows: Vec<WindowSession>,
}

/// One window: its tab addresses in order and the selected tab.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSession {
    pub tabs: Vec<String>,
    pub selected: usize,
}

impl Session {
    /// Keeps only addresses wong can open again (web and wong:// pages),
    /// drops empty windows and fixes out-of-range selections.
    pub fn sanitized(self) -> Session {
        let windows = self
            .windows
            .into_iter()
            .filter_map(|window| {
                let tabs: Vec<String> = window
                    .tabs
                    .into_iter()
                    .filter(|address| is_restorable(address))
                    .take(MAXIMUM_TABS_PER_WINDOW)
                    .collect();
                if tabs.is_empty() {
                    return None;
                }
                let selected = window.selected.min(tabs.len() - 1);
                Some(WindowSession { tabs, selected })
            })
            .collect();
        Session { windows }
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }
}

fn is_restorable(address: &str) -> bool {
    let lower = address.to_ascii_lowercase();
    ["https://", "http://", "wong://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

/// Where the session is kept.
pub fn default_path() -> PathBuf {
    crate::library::default_path().with_file_name("session.json")
}

/// Reads the saved session; a missing or unreadable file gives an empty
/// one (wong then starts with a single new tab).
pub fn load(path: &Path) -> Session {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|json| serde_json::from_str::<Session>(&json).ok())
        .map(Session::sanitized)
        .unwrap_or_default()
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
    let temporary = path.with_extension("json.partial");
    std::fs::write(&temporary, json)?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(tabs: &[&str], selected: usize) -> WindowSession {
        WindowSession {
            tabs: tabs.iter().map(|tab| tab.to_string()).collect(),
            selected,
        }
    }

    #[test]
    fn sanitizing_drops_what_cannot_be_reopened() {
        let session = Session {
            windows: vec![
                window(
                    &[
                        "https://a.com/",
                        "about:blank",
                        "file:///etc/passwd",
                        "wong://history/",
                    ],
                    3,
                ),
                window(&["javascript:alert(1)"], 0),
            ],
        }
        .sanitized();
        assert_eq!(
            session.windows,
            vec![window(&["https://a.com/", "wong://history/"], 1)]
        );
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
    fn damaged_files_give_an_empty_session() {
        let folder =
            std::env::temp_dir().join(format!("wong-session-damaged-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("session.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(load(&path).is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }
}
