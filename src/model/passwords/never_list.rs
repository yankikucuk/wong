//! The sites the user answered "Never" for, per container (project
//! decision 80; ADR 0048, "Save or update").
//!
//! Kept in the settings as JSON. A site is an origin; the container is
//! the one the bar was answered in ("" for the shared store), so "Never"
//! in the Work container does not silence the bar in Personal. Private
//! windows never add to it: they never show the bar.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::origin::Origin;

/// The most entries kept; a list this long is not managed by hand.
pub const ENTRY_LIMIT: usize = 2000;

/// One "Never": an origin in a container.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NeverEntry {
    /// The container id in lower case; empty for the shared store.
    pub container: String,
    /// The origin as the web writes it (`https://example.com`).
    pub origin: String,
}

/// Every "Never", sorted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NeverList {
    entries: BTreeSet<NeverEntry>,
}

impl NeverList {
    /// The list stored as `json`; unreadable or missing text is an empty
    /// list, and entries that are not https origins are dropped.
    pub fn from_json(json: Option<&str>) -> NeverList {
        let entries: Vec<NeverEntry> = json
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default();
        let entries = entries
            .into_iter()
            .filter_map(|entry| {
                let origin = Origin::parse(&entry.origin).filter(Origin::is_https)?;
                Some(NeverEntry {
                    container: entry.container.to_ascii_lowercase(),
                    origin: origin.serialized(),
                })
            })
            .take(ENTRY_LIMIT)
            .collect();
        NeverList { entries }
    }

    /// The list as the settings store it, sorted.
    pub fn to_json(&self) -> String {
        let entries: Vec<&NeverEntry> = self.entries.iter().collect();
        serde_json::to_string(&entries).unwrap_or_else(|_| "[]".to_string())
    }

    /// Whether the bar must stay quiet for `origin` in `container`.
    pub fn contains(&self, container: &str, origin: &Origin) -> bool {
        self.entries.contains(&NeverEntry {
            container: container.to_ascii_lowercase(),
            origin: origin.serialized(),
        })
    }

    /// Adds `origin` in `container`. Returns `false` when the list is full.
    pub fn add(&mut self, container: &str, origin: &Origin) -> bool {
        if self.entries.len() >= ENTRY_LIMIT {
            return false;
        }
        self.entries.insert(NeverEntry {
            container: container.to_ascii_lowercase(),
            origin: origin.serialized(),
        });
        true
    }

    /// Removes one entry (Settings > Passwords > Remove).
    pub fn remove(&mut self, entry: &NeverEntry) {
        self.entries.remove(entry);
    }

    /// Every entry, sorted by container and origin.
    pub fn entries(&self) -> impl Iterator<Item = &NeverEntry> {
        self.entries.iter()
    }

    /// Whether no site was answered "Never".
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(address: &str) -> Origin {
        Origin::parse(address).unwrap()
    }

    #[test]
    fn never_is_kept_per_container() {
        let mut list = NeverList::default();
        list.add("Work", &origin("https://example.com/login"));
        assert!(list.contains("work", &origin("https://example.com")));
        assert!(!list.contains("", &origin("https://example.com")));
        assert!(!list.contains("work", &origin("https://www.example.com")));
    }

    #[test]
    fn the_list_round_trips_and_drops_what_is_not_https() {
        let mut list = NeverList::default();
        list.add("", &origin("https://example.com"));
        list.add("work", &origin("https://example.com:8443"));
        let again = NeverList::from_json(Some(&list.to_json()));
        assert_eq!(again, list);
        let mixed = NeverList::from_json(Some(
            r#"[{"container":"","origin":"http://example.com"},
                {"container":"","origin":"nonsense"},
                {"container":"X","origin":"https://Example.com/"}]"#,
        ));
        assert_eq!(mixed.entries().count(), 1);
        assert!(mixed.contains("x", &origin("https://example.com")));
        assert!(NeverList::from_json(Some("{broken")).is_empty());
        assert!(NeverList::from_json(None).is_empty());
    }

    #[test]
    fn entries_can_be_removed() {
        let mut list = NeverList::default();
        list.add("", &origin("https://example.com"));
        let entry = list.entries().next().unwrap().clone();
        list.remove(&entry);
        assert!(list.is_empty());
    }
}
