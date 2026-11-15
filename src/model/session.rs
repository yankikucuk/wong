//! The open windows and tabs, saved when wong quits and restored when it
//! starts again (project decision 30, 7f). While wong runs, the session is
//! also saved every 30 seconds when it changed (decision 32, 8c), so a
//! crash or power loss loses at most that much.
//!
//! Only standard windows are saved: private windows leave nothing behind.
//! The file is `~/Library/Application Support/wong/session.json` and holds
//! nothing but addresses, which tab was selected, which tabs were pinned,
//! muted or in the split view (decision 35, 10c; decision 38), the names
//! the user gave tabs and the tab folders (decision 39). Pure Rust and
//! tested; the window controller collects and restores the windows, and
//! `services::session_store` reads and writes the file.
//!
//! A plain tab is still written as a bare address string, the format used
//! before pinning existed, so older files load unchanged; only pinned or
//! muted tabs are written as small objects.
//!
//! With workspaces (decision 37) a window also records which workspace its
//! tabs belong to and keeps the tabs of its other workspaces; both fields
//! are left out when empty, so files from before workspaces load as one
//! workspace.

use serde::{Deserialize, Serialize};

/// At most this many tabs are restored per window, so a damaged or huge
/// file cannot open hundreds of pages at once.
const MAXIMUM_TABS_PER_WINDOW: usize = 100;

/// All saved windows, front to back.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub windows: Vec<WindowSession>,
}

/// One window: the tabs of the workspace it shows, in order, the selected
/// tab, and the tabs of its other workspaces.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSession {
    pub tabs: Vec<SavedTab>,
    pub selected: usize,
    /// The workspace `tabs` belong to; empty in files from before
    /// workspaces (the first workspace then).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_workspaces: Vec<WorkspaceTabs>,
    /// The window's tab folders (decision 39), for all of its workspaces;
    /// tabs name theirs in `SavedTab::folder`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<SavedFolder>,
}

/// One tab folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedFolder {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
}

/// The tabs a window keeps for a workspace it does not show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceTabs {
    pub workspace: String,
    pub tabs: Vec<SavedTab>,
    pub selected: usize,
}

/// One saved tab.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedTabFormat", into = "SavedTabFormat")]
pub struct SavedTab {
    pub address: String,
    pub pinned: bool,
    pub muted: bool,
    /// Part of its workspace's split view (decision 38); the group is the
    /// marked tabs in tab order.
    pub split: bool,
    /// The name the user gave the tab (decision 39), empty for the page
    /// title.
    pub title: String,
    /// The id of the tab's folder (decision 39), empty outside folders.
    pub folder: String,
    /// Shared by every workspace of the window (decision 42).
    pub essential: bool,
    /// The address a pinned tab was pinned on (decision 42), empty when
    /// not pinned.
    pub home: String,
}

impl SavedTab {
    /// An ordinary tab: not pinned, not muted.
    pub fn plain(address: impl Into<String>) -> SavedTab {
        SavedTab {
            address: address.into(),
            ..SavedTab::default()
        }
    }
}

/// How a tab is written in the file: a bare address for ordinary tabs
/// (the original format), an object when it carries more.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum SavedTabFormat {
    Address(String),
    Detailed {
        address: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pinned: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        muted: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        split: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        folder: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        essential: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        home: String,
    },
}

impl From<SavedTabFormat> for SavedTab {
    fn from(format: SavedTabFormat) -> SavedTab {
        match format {
            SavedTabFormat::Address(address) => SavedTab::plain(address),
            SavedTabFormat::Detailed {
                address,
                pinned,
                muted,
                split,
                title,
                folder,
                essential,
                home,
            } => SavedTab {
                address,
                pinned,
                muted,
                split,
                title,
                folder,
                essential,
                home,
            },
        }
    }
}

impl From<SavedTab> for SavedTabFormat {
    fn from(tab: SavedTab) -> SavedTabFormat {
        if tab.pinned
            || tab.muted
            || tab.split
            || !tab.title.is_empty()
            || !tab.folder.is_empty()
            || tab.essential
            || !tab.home.is_empty()
        {
            SavedTabFormat::Detailed {
                address: tab.address,
                pinned: tab.pinned,
                muted: tab.muted,
                split: tab.split,
                title: tab.title,
                folder: tab.folder,
                essential: tab.essential,
                home: tab.home,
            }
        } else {
            SavedTabFormat::Address(tab.address)
        }
    }
}

impl Session {
    /// Keeps only addresses wong can open again (web and wong:// pages),
    /// drops empty windows, fixes out-of-range selections and moves pinned
    /// tabs to the front (where the tab list keeps them) without losing
    /// which tab was selected.
    pub fn sanitized(self) -> Session {
        let windows = self
            .windows
            .into_iter()
            .filter_map(|window| {
                let (tabs, selected) = sanitized_tabs(window.tabs, window.selected)?;
                let other_workspaces = window
                    .other_workspaces
                    .into_iter()
                    .filter(|other| other.workspace != window.workspace)
                    .filter_map(|other| {
                        let (tabs, selected) = sanitized_tabs(other.tabs, other.selected)?;
                        Some(WorkspaceTabs {
                            workspace: other.workspace,
                            tabs,
                            selected,
                        })
                    })
                    .collect();
                Some(WindowSession {
                    tabs,
                    selected,
                    workspace: window.workspace,
                    other_workspaces,
                    folders: window.folders,
                })
            })
            .collect();
        Session { windows }
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    /// Every address the session keeps: each tab of each window, shown or
    /// waiting in another workspace, and the home pages of Essentials.
    /// These are the tab addresses that are on disk (the site icon cache
    /// may keep icons for their sites, `model::site_icon_cache`).
    pub fn addresses(&self) -> Vec<&str> {
        self.windows
            .iter()
            .flat_map(|window| {
                window.tabs.iter().chain(
                    window
                        .other_workspaces
                        .iter()
                        .flat_map(|other| other.tabs.iter()),
                )
            })
            .flat_map(|tab| [tab.address.as_str(), tab.home.as_str()])
            .filter(|address| !address.is_empty())
            .collect()
    }
}

/// Keeps only addresses wong can open again (at most
/// [`MAXIMUM_TABS_PER_WINDOW`]), fixes an out-of-range selection and moves
/// pinned tabs to the front (where the tab list keeps them) without losing
/// which tab was selected. `None` when no tab is left.
fn sanitized_tabs(tabs: Vec<SavedTab>, selected: usize) -> Option<(Vec<SavedTab>, usize)> {
    let kept: Vec<(usize, SavedTab)> = tabs
        .into_iter()
        .enumerate()
        .filter(|(_, tab)| is_restorable(&tab.address))
        .take(MAXIMUM_TABS_PER_WINDOW)
        .collect();
    if kept.is_empty() {
        return None;
    }
    let selected_position = kept
        .iter()
        .position(|(original, _)| *original == selected)
        .unwrap_or_else(|| selected.min(kept.len() - 1));
    let selected_original = kept[selected_position].0;
    let (pinned, unpinned): (Vec<_>, Vec<_>) = kept.into_iter().partition(|(_, tab)| tab.pinned);
    let ordered: Vec<(usize, SavedTab)> = pinned.into_iter().chain(unpinned).collect();
    let selected = ordered
        .iter()
        .position(|(original, _)| *original == selected_original)
        .unwrap_or(0);
    Some((ordered.into_iter().map(|(_, tab)| tab).collect(), selected))
}

fn is_restorable(address: &str) -> bool {
    let lower = address.to_ascii_lowercase();
    ["https://", "http://", "wong://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

/// How often a running wong saves a changed session.
pub const AUTOSAVE_INTERVAL_SECONDS: f64 = 30.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn window(tabs: &[&str], selected: usize) -> WindowSession {
        WindowSession {
            tabs: tabs.iter().map(|tab| SavedTab::plain(*tab)).collect(),
            selected,
            ..WindowSession::default()
        }
    }

    #[test]
    fn every_saved_address_is_listed() {
        let pinned = SavedTab {
            pinned: true,
            home: "https://home.example/".into(),
            ..SavedTab::plain("https://home.example/inbox")
        };
        let session = Session {
            windows: vec![
                WindowSession {
                    tabs: vec![pinned, SavedTab::plain("https://a.com/")],
                    other_workspaces: vec![WorkspaceTabs {
                        workspace: "work".into(),
                        tabs: vec![SavedTab::plain("https://b.org/")],
                        selected: 0,
                    }],
                    ..WindowSession::default()
                },
                window(&["https://c.net/"], 0),
            ],
        };
        assert_eq!(
            session.addresses(),
            [
                "https://home.example/inbox",
                "https://home.example/",
                "https://a.com/",
                "https://b.org/",
                "https://c.net/"
            ]
        );
        assert!(Session::default().addresses().is_empty());
    }

    #[test]
    fn other_workspaces_round_trip_and_are_cleaned() {
        let session = Session {
            windows: vec![WindowSession {
                workspace: "workspace-1".into(),
                other_workspaces: vec![
                    WorkspaceTabs {
                        workspace: "main".into(),
                        tabs: vec![
                            SavedTab::plain("https://a.com/"),
                            SavedTab::plain("file:///x"),
                        ],
                        selected: 7,
                    },
                    WorkspaceTabs {
                        workspace: "workspace-2".into(),
                        tabs: vec![SavedTab::plain("javascript:alert(1)")],
                        selected: 0,
                    },
                    WorkspaceTabs {
                        workspace: "workspace-1".into(),
                        tabs: vec![SavedTab::plain("https://dup.com/")],
                        selected: 0,
                    },
                ],
                ..window(&["https://b.com/"], 0)
            }],
        };
        let json = serde_json::to_string(&session).unwrap();
        let loaded: Session = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, session);
        let cleaned = loaded.sanitized();
        let others = &cleaned.windows[0].other_workspaces;
        assert_eq!(others.len(), 1, "empty and duplicate workspaces dropped");
        assert_eq!(others[0].workspace, "main");
        assert_eq!(others[0].tabs, vec![SavedTab::plain("https://a.com/")]);
        assert_eq!(others[0].selected, 0);
    }

    #[test]
    fn plain_tabs_keep_the_original_file_format() {
        let old_file = r#"{"windows":[{"tabs":["https://a.com/"],"selected":0}]}"#;
        let session: Session = serde_json::from_str(old_file).unwrap();
        assert_eq!(
            session,
            Session {
                windows: vec![window(&["https://a.com/"], 0)]
            }
        );
        assert_eq!(serde_json::to_string(&session).unwrap(), old_file);
    }

    #[test]
    fn pinned_muted_split_named_and_foldered_tabs_round_trip() {
        let session = Session {
            windows: vec![WindowSession {
                tabs: vec![
                    SavedTab {
                        address: "https://mail.example/".into(),
                        pinned: true,
                        muted: false,
                        split: true,
                        title: "Mail".into(),
                        folder: String::new(),
                        essential: true,
                        home: "https://mail.example/inbox".into(),
                    },
                    SavedTab {
                        address: "https://radio.example/".into(),
                        pinned: false,
                        muted: true,
                        split: true,
                        title: String::new(),
                        folder: "f1".into(),
                        essential: false,
                        home: String::new(),
                    },
                ],
                selected: 1,
                folders: vec![SavedFolder {
                    id: "f1".into(),
                    name: "Music".into(),
                    collapsed: true,
                }],
                ..WindowSession::default()
            }],
        };
        let json = serde_json::to_string(&session).unwrap();
        assert!(json.contains(
            r#"{"address":"https://mail.example/","pinned":true,"split":true,"title":"Mail","essential":true,"home":"https://mail.example/inbox"}"#
        ));
        assert!(json.contains(
            r#"{"address":"https://radio.example/","muted":true,"split":true,"folder":"f1"}"#
        ));
        assert!(json.contains(r#""folders":[{"id":"f1","name":"Music","collapsed":true}]"#));
        assert_eq!(serde_json::from_str::<Session>(&json).unwrap(), session);
    }

    #[test]
    fn sanitizing_moves_pinned_tabs_first_and_keeps_the_selection() {
        let mut saved = window(&["https://a.com/", "https://b.com/", "https://c.com/"], 1);
        saved.tabs[2].pinned = true;
        let session = Session {
            windows: vec![saved],
        }
        .sanitized();
        let addresses: Vec<&str> = session.windows[0]
            .tabs
            .iter()
            .map(|tab| tab.address.as_str())
            .collect();
        assert_eq!(
            addresses,
            ["https://c.com/", "https://a.com/", "https://b.com/"]
        );
        assert_eq!(session.windows[0].selected, 2);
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
}
