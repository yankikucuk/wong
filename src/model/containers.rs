//! Containers (project decision 38): separate cookie jars, like Zen's
//! (Firefox's container tabs).
//!
//! Each container has its own WebKit data store, so cookies, local storage
//! and caches of one never reach another: logged in to a site at work and,
//! in another container, to the same site as yourself. A workspace can be
//! assigned a container; its new tabs then use that store (see
//! `workspaces` and the window controller). Workspaces without one share
//! the default store, as before containers existed.
//!
//! The list (id, name, colour) is stored in the settings. The id is a UUID,
//! the identifier of the container's data store. WebKit can only remove a
//! store no web view uses, so a deleted container's id waits in
//! `pending_removal` and its store is removed at the next launch, before any
//! tab opens.
//!
//! Pure Rust and tested.

use serde::{Deserialize, Serialize};

/// Colours a container can have, in the order the editor lists them.
pub const COLORS: [&str; 8] = [
    "blue",
    "turquoise",
    "green",
    "yellow",
    "orange",
    "red",
    "pink",
    "purple",
];

/// The containers a fresh install starts with (Firefox's four), with fixed
/// store identifiers so they are the same on every launch.
const DEFAULTS: [(&str, &str); 4] = [
    ("5a6f3b1e-8c2d-4e7a-9b10-2f4c6d8e0a11", "blue"),
    ("6b7a4c2f-9d3e-4f8b-8c21-3a5d7e9f1b22", "orange"),
    ("7c8b5d3a-ae4f-4a9c-9d32-4b6e8fa02c33", "green"),
    ("8d9c6e4b-bf5a-4bad-8e43-5c7f9ab13d44", "pink"),
];

const MAXIMUM_NAME_LENGTH: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Container {
    /// A UUID; also the identifier of the container's data store.
    pub id: String,
    pub name: String,
    /// One of [`COLORS`].
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Containers {
    pub list: Vec<Container>,
    /// Ids of deleted containers whose data stores are still to be removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_removal: Vec<String>,
}

impl Containers {
    /// Personal, Work, Banking and Shopping, named by the caller (in the
    /// interface language).
    pub fn initial(names: [&str; 4]) -> Containers {
        Containers {
            list: DEFAULTS
                .iter()
                .zip(names)
                .map(|((id, color), name)| Container {
                    id: id.to_string(),
                    name: clean_name(name),
                    color: color.to_string(),
                })
                .collect(),
            pending_removal: Vec::new(),
        }
    }

    /// Reads the stored JSON, dropping broken entries. Nothing stored gives
    /// [`Containers::initial`]; a stored empty list stays empty (the user
    /// deleted them all).
    pub fn from_json(json: Option<&str>, names: [&str; 4]) -> Containers {
        let Some(json) = json else {
            return Containers::initial(names);
        };
        let Ok(mut containers) = serde_json::from_str::<Containers>(json) else {
            return Containers::initial(names);
        };
        let mut seen = std::collections::HashSet::new();
        containers.list.retain(|container| {
            is_uuid(&container.id) && seen.insert(container.id.to_ascii_lowercase())
        });
        for container in &mut containers.list {
            container.name = clean_name(&container.name);
            container.color = valid_color(&container.color);
        }
        containers.pending_removal.retain(|id| is_uuid(id));
        containers
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<&Container> {
        self.list.iter().find(|container| container.id == id)
    }

    /// Adds a container with the store identifier `id` (a new UUID from
    /// the caller). Returns whether it was added.
    pub fn add(&mut self, id: &str, name: &str, color: &str) -> bool {
        if !is_uuid(id) || self.get(id).is_some() {
            return false;
        }
        self.list.push(Container {
            id: id.to_string(),
            name: clean_name(name),
            color: valid_color(color),
        });
        true
    }

    /// Removes a container and queues its store for removal at the next
    /// launch. Returns whether it existed.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|container| container.id != id);
        let removed = self.list.len() != before;
        if removed && !self.pending_removal.iter().any(|pending| pending == id) {
            self.pending_removal.push(id.to_string());
        }
        removed
    }

    /// Forgets a pending removal once its store is gone.
    pub fn removal_done(&mut self, id: &str) {
        self.pending_removal.retain(|pending| pending != id);
    }
}

/// `8-4-4-4-12` hexadecimal digits, the form `NSUUID` reads.
pub fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups.iter().zip([8, 4, 4, 4, 12]).all(|(group, length)| {
            group.len() == length && group.chars().all(|c| c.is_ascii_hexdigit())
        })
}

fn clean_name(name: &str) -> String {
    let single_line: String = name
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let trimmed: String = single_line
        .trim()
        .chars()
        .take(MAXIMUM_NAME_LENGTH)
        .collect();
    if trimmed.is_empty() {
        "•".to_string()
    } else {
        trimmed
    }
}

fn valid_color(color: &str) -> String {
    if COLORS.contains(&color) {
        color.to_string()
    } else {
        COLORS[0].to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 4] = ["Personal", "Work", "Banking", "Shopping"];

    #[test]
    fn a_fresh_install_has_four_containers_with_fixed_ids() {
        let containers = Containers::from_json(None, NAMES);
        assert_eq!(containers.list.len(), 4);
        assert!(
            containers
                .list
                .iter()
                .all(|container| is_uuid(&container.id))
        );
        assert_eq!(containers, Containers::from_json(None, NAMES));
    }

    #[test]
    fn deleting_every_container_is_remembered() {
        let mut containers = Containers::initial(NAMES);
        for id in containers.list.clone().iter().map(|c| c.id.clone()) {
            containers.remove(&id);
        }
        let reloaded = Containers::from_json(Some(&containers.to_json()), NAMES);
        assert!(reloaded.list.is_empty());
        assert_eq!(reloaded.pending_removal.len(), 4);
    }

    #[test]
    fn stored_lists_are_cleaned() {
        let json = r#"{"list":[
            {"id":"not-a-uuid","name":"x","color":"blue"},
            {"id":"5a6f3b1e-8c2d-4e7a-9b10-2f4c6d8e0a11","name":" Home\n","color":"neon"},
            {"id":"5A6F3B1E-8C2D-4E7A-9B10-2F4C6D8E0A11","name":"dup","color":"red"}
        ],"pending_removal":["bad","6b7a4c2f-9d3e-4f8b-8c21-3a5d7e9f1b22"]}"#;
        let containers = Containers::from_json(Some(json), NAMES);
        assert_eq!(containers.list.len(), 1);
        assert_eq!(containers.list[0].name, "Home");
        assert_eq!(containers.list[0].color, COLORS[0]);
        assert_eq!(containers.pending_removal.len(), 1);
    }

    #[test]
    fn adding_and_finishing_a_removal() {
        let mut containers = Containers::initial(NAMES);
        let id = "9e0d7f5c-c06b-4cbe-9f54-6d80abc24e55";
        assert!(containers.add(id, "Gaming", "purple"));
        assert!(!containers.add(id, "Again", "purple"), "ids are unique");
        assert!(!containers.add("nope", "Bad", "red"));
        assert!(containers.remove(id));
        assert_eq!(containers.pending_removal, vec![id.to_string()]);
        containers.removal_done(id);
        assert!(containers.pending_removal.is_empty());
    }

    #[test]
    fn uuids_are_recognised() {
        assert!(is_uuid("5a6f3b1e-8c2d-4e7a-9b10-2f4c6d8e0a11"));
        assert!(!is_uuid("5a6f3b1e8c2d4e7a9b102f4c6d8e0a11"));
        assert!(!is_uuid("../../etc-passwd-0000-000000000000"));
    }
}
