//! The copies of filter lists the user's "Update Lists" button brought
//! (ADR 0050), in `~/Library/Application Support/wong/FilterLists/`.
//! Never inside the app bundle, which stays as signed.
//!
//! The folder holds one `<list id>.txt` per updated list, which is always
//! the last copy that passed every check and compiled, and `state.json`
//! with when the lists were last checked and why a list's last update
//! failed. A copy is replaced only by writing the new text beside it and
//! renaming it over the old one, so an interrupted update leaves the
//! previous copy whole. "Use Bundled Lists" removes the folder's lists.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::catalog::{FilterList, ListHeader};

/// Name of the record file inside the folder.
const STATE_FILE: &str = "state.json";

/// The folder of updated lists.
pub struct ListStore {
    directory: PathBuf,
}

/// What the folder remembers besides the lists themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreState {
    /// When the user last ran an update (seconds since 1970).
    pub last_check: Option<u64>,
    /// Per list id.
    pub lists: BTreeMap<String, ListRecord>,
}

/// What is remembered about one list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListRecord {
    /// When the stored copy was accepted (seconds since 1970).
    pub updated_at: Option<u64>,
    /// How the list's last update ended.
    pub last_result: Option<UpdateResult>,
}

/// How one list's update ended. Stored, so Settings can say it in the
/// language of the day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "kebab-case")]
pub enum UpdateResult {
    /// A new copy passed every check and is in use.
    Updated,
    /// The server had the copy wong already uses.
    UpToDate,
    /// The new copy passed every check and is in use until wong quits,
    /// but could not be written to disk (the message says why); the next
    /// launch uses the previous copy again.
    NotKept { message: String },
    /// The update was refused; the previous copy stays in use.
    Refused { reason: Refusal },
}

/// Why a downloaded copy was refused (ADR 0050, "Safeguards").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "check", rename_all = "kebab-case")]
pub enum Refusal {
    /// No answer, an error status, or a redirect to another host.
    Download { status: Option<i64> },
    /// Larger than the size cap.
    TooLarge { limit: u64 },
    /// Not UTF-8 text.
    NotText,
    /// The header is not a filter list's, or names another list.
    WrongHeader { title: Option<String> },
    /// Far more or far fewer filters than the bundled copy.
    FilterCount { found: u64, bundled: u64 },
    /// The rules would not fit WebKit's lists.
    TooManyRules { rules: u64 },
    /// It adds more whole-site exceptions than routine changes do.
    WholeSiteExceptions { added: u64 },
    /// WebKit did not compile the rules (its message).
    Compile { message: String },
}

impl ListStore {
    /// The folder in the user's Application Support; `None` without a
    /// home folder.
    pub fn default_location() -> Option<ListStore> {
        let home = std::env::var_os("HOME").filter(|home| !home.is_empty())?;
        Some(ListStore::at(
            Path::new(&home).join("Library/Application Support/wong/FilterLists"),
        ))
    }

    /// A store in `directory` (tests use a temporary one).
    pub fn at(directory: PathBuf) -> ListStore {
        ListStore { directory }
    }

    fn list_path(&self, list: &FilterList) -> PathBuf {
        self.directory.join(format!("{}.txt", list.id))
    }

    /// The updated copy of `list`, if there is one that still reads as
    /// that list (its header names it). Anything else is ignored, and
    /// wong uses the bundled copy.
    pub fn text(&self, list: &FilterList) -> Option<String> {
        let text = fs::read_to_string(self.list_path(list)).ok()?;
        (ListHeader::parse(&text).title.as_deref() == Some(list.title)).then_some(text)
    }

    /// Whether a copy of `list` is stored, readable or not.
    pub fn has_copy(&self, list: &FilterList) -> bool {
        self.list_path(list).is_file()
    }

    /// Removes the stored copy of `list`, if there is one; the bundled
    /// copy is used again.
    pub fn remove(&self, list: &FilterList) -> io::Result<()> {
        match fs::remove_file(self.list_path(list)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Makes `text` the stored copy of `list`. The text is written beside
    /// the old copy and renamed over it, so the old copy stays whole until
    /// the new one is complete.
    pub fn replace(&self, list: &FilterList, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let path = self.list_path(list);
        let partial = path.with_extension("txt.partial");
        fs::write(&partial, text)?;
        fs::rename(&partial, &path)
    }

    /// Removes every stored copy ("Use Bundled Lists"); the record goes
    /// too, except the time of the last check.
    pub fn remove_all(&self, lists: &[FilterList]) -> io::Result<()> {
        for list in lists {
            self.remove(list)?;
        }
        let state = StoreState {
            last_check: self.state().last_check,
            lists: BTreeMap::new(),
        };
        self.save_state(&state)
    }

    /// The record; empty when there is none or it cannot be read.
    pub fn state(&self) -> StoreState {
        fs::read(self.directory.join(STATE_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Saves the record the same way lists are saved (beside, then
    /// renamed).
    pub fn save_state(&self, state: &StoreState) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let path = self.directory.join(STATE_FILE);
        let partial = path.with_extension("json.partial");
        let bytes = serde_json::to_vec_pretty(state).map_err(io::Error::other)?;
        fs::write(&partial, bytes)?;
        fs::rename(&partial, &path)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::services::content_blocking::catalog;

    /// A fresh, empty folder for one test, removed when dropped.
    pub(crate) struct TemporaryFolder(pub PathBuf);

    impl TemporaryFolder {
        pub(crate) fn new(name: &str) -> TemporaryFolder {
            let path =
                std::env::temp_dir().join(format!("wong-list-store-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("temporary folder");
            TemporaryFolder(path)
        }
    }

    impl Drop for TemporaryFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_stored_copy_is_used_only_while_it_names_its_list() {
        let folder = TemporaryFolder::new("names");
        let store = ListStore::at(folder.0.clone());
        let list = catalog::list("easylist").unwrap();
        assert_eq!(store.text(list), None);
        store
            .replace(
                list,
                "[Adblock Plus 2.0]\n! Title: EasyList\n||ads.example^\n",
            )
            .unwrap();
        assert!(store.text(list).unwrap().contains("ads.example"));
        // Something else written there is not taken for the list.
        fs::write(folder.0.join("easylist.txt"), "<html>").unwrap();
        assert_eq!(store.text(list), None);
        assert!(store.has_copy(list));
        store.remove_all(&catalog::LISTS).unwrap();
        assert!(!store.has_copy(list));
        store.replace(list, "! Title: EasyList\n").unwrap();
        store.remove(list).unwrap();
        store.remove(list).unwrap();
        assert!(!store.has_copy(list));
    }

    #[test]
    fn the_record_round_trips_and_survives_damage() {
        let folder = TemporaryFolder::new("record");
        let store = ListStore::at(folder.0.clone());
        let mut state = StoreState {
            last_check: Some(1_790_000_000),
            ..StoreState::default()
        };
        state.lists.insert(
            "easylist".into(),
            ListRecord {
                updated_at: None,
                last_result: Some(UpdateResult::Refused {
                    reason: Refusal::FilterCount {
                        found: 10,
                        bundled: 70_000,
                    },
                }),
            },
        );
        store.save_state(&state).unwrap();
        assert_eq!(store.state(), state);
        fs::write(folder.0.join(STATE_FILE), "{").unwrap();
        assert_eq!(store.state(), StoreState::default());
    }
}
