//! Workspaces (project decision 37): named groups of tabs, like Zen's.
//!
//! The list of workspaces (id, name, icon) is shared by every window and
//! stored in the settings as JSON. Each standard window shows one workspace
//! at a time; the tabs of the others wait in the window (see the window
//! controller). There is always at least one workspace. Private windows
//! have none.
//!
//! Pure Rust and tested; `settings` stores the list.

use serde::{Deserialize, Serialize};

/// Icons a workspace can have (SF Symbols), in the order the editor lists
/// them; the first is the default. The list is shared with containers and
/// lives in `icons` (decision 60 b).
pub use crate::model::icons::SYMBOLS;

/// Id of the workspace that exists before the user makes any.
pub const FIRST_ID: &str = "main";

/// Longest name kept, in characters.
const MAXIMUM_NAME_LENGTH: usize = 40;

/// One workspace: a named, iconed group of tabs that every standard
/// window can show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    /// Stable and unique: windows, routes and the session name it.
    pub id: String,
    /// Single line, at most 40 characters, never empty.
    pub name: String,
    /// One of [`SYMBOLS`].
    pub symbol: String,
    /// Id of the container its new tabs use (decision 38), empty for the
    /// shared cookies. Lists from before containers have none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub container: String,
    /// Window tint (decision 39): one of `containers::COLORS`, empty for
    /// none. Lists from before colours have none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// Gradient theme (decision 42); replaces `color` when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<crate::model::workspace_themes::Theme>,
}

/// The ordered list of workspaces.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspaces {
    /// In the order the switcher shows them; never empty once read.
    pub list: Vec<Workspace>,
}

impl Workspaces {
    /// The list a fresh install starts with: one workspace called
    /// `first_name` (localized by the caller).
    pub fn initial(first_name: &str) -> Workspaces {
        Workspaces {
            list: vec![Workspace {
                id: FIRST_ID.to_string(),
                name: first_name.to_string(),
                symbol: SYMBOLS[0].to_string(),
                container: String::new(),
                color: String::new(),
                theme: None,
            }],
        }
    }

    /// Reads the stored JSON, dropping broken entries; falls back to
    /// [`Workspaces::initial`] when nothing usable is left.
    pub fn from_json(json: Option<&str>, first_name: &str) -> Workspaces {
        let mut workspaces = json
            .and_then(|json| serde_json::from_str::<Workspaces>(json).ok())
            .unwrap_or_else(|| Workspaces { list: Vec::new() });
        let mut seen = std::collections::HashSet::new();
        workspaces
            .list
            .retain(|workspace| !workspace.id.is_empty() && seen.insert(workspace.id.clone()));
        for workspace in &mut workspaces.list {
            workspace.name = clean_name(&workspace.name);
            workspace.symbol = valid_symbol(&workspace.symbol);
        }
        if workspaces.list.is_empty() {
            Workspaces::initial(first_name)
        } else {
            workspaces
        }
    }

    /// The list as stored in the settings.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The workspace with `id`.
    pub fn get(&self, id: &str) -> Option<&Workspace> {
        self.list.iter().find(|workspace| workspace.id == id)
    }

    /// The first workspace's id: where a window without a known workspace
    /// goes. [`FIRST_ID`] for an empty list, which [`Workspaces::from_json`]
    /// never returns.
    pub fn first_id(&self) -> &str {
        self.list
            .first()
            .map(|workspace| workspace.id.as_str())
            .unwrap_or(FIRST_ID)
    }

    /// Adds a workspace at the end and returns its new id.
    pub fn add(&mut self, name: &str, symbol: &str) -> String {
        let id = (1..)
            .map(|number| format!("workspace-{number}"))
            .find(|candidate| self.get(candidate).is_none())
            .expect("an unused id exists");
        self.list.push(Workspace {
            id: id.clone(),
            name: clean_name(name),
            symbol: valid_symbol(symbol),
            container: String::new(),
            color: String::new(),
            theme: None,
        });
        id
    }

    /// Sets workspace `id`'s gradient theme (`None` removes it); invalid
    /// colours are dropped.
    pub fn set_theme(&mut self, id: &str, theme: Option<crate::model::workspace_themes::Theme>) {
        if let Some(workspace) = self.list.iter_mut().find(|workspace| workspace.id == id) {
            workspace.theme = theme.and_then(crate::model::workspace_themes::Theme::sanitized);
        }
    }

    /// Sets workspace `id`'s window tint; anything not in
    /// `containers::COLORS` means none.
    pub fn set_color(&mut self, id: &str, color: &str) {
        if let Some(workspace) = self.list.iter_mut().find(|workspace| workspace.id == id) {
            workspace.color = if crate::model::containers::COLORS.contains(&color) {
                color.to_string()
            } else {
                String::new()
            };
        }
    }

    /// Assigns container `container` (empty for none) to workspace `id`.
    pub fn set_container(&mut self, id: &str, container: &str) {
        if let Some(workspace) = self.list.iter_mut().find(|workspace| workspace.id == id) {
            workspace.container = container.to_string();
        }
    }

    /// After container `container` was deleted, its workspaces go back to
    /// the shared cookies.
    pub fn clear_container(&mut self, container: &str) {
        for workspace in &mut self.list {
            if workspace.container == container {
                workspace.container.clear();
            }
        }
    }

    /// Renames workspace `id` and changes its icon, cleaned as [`Workspaces::add`]
    /// cleans them; an unknown id changes nothing.
    pub fn edit(&mut self, id: &str, name: &str, symbol: &str) {
        if let Some(workspace) = self.list.iter_mut().find(|workspace| workspace.id == id) {
            workspace.name = clean_name(name);
            workspace.symbol = valid_symbol(symbol);
        }
    }

    /// Removes a workspace unless it is the last one. Returns whether it
    /// was removed.
    pub fn remove(&mut self, id: &str) -> bool {
        if self.list.len() <= 1 {
            return false;
        }
        let before = self.list.len();
        self.list.retain(|workspace| workspace.id != id);
        self.list.len() != before
    }

    /// The workspace after (`step` 1) or before (`step` -1) `id`, wrapping
    /// around. An unknown id gives the first workspace.
    pub fn neighbour(&self, id: &str, step: isize) -> &str {
        let count = self.list.len() as isize;
        match self.list.iter().position(|workspace| workspace.id == id) {
            Some(index) if count > 0 => {
                let next = (index as isize + step).rem_euclid(count) as usize;
                &self.list[next].id
            }
            _ => self.first_id(),
        }
    }

    /// The workspace a window shows next when the last tab of workspace
    /// `id` was closed: the nearest following one (wrapping around) for
    /// which `has_tabs` says the window still holds tabs. `None` when no
    /// other workspace has any; only then may the window close.
    ///
    /// Closing the window whenever the shown list ran empty discarded
    /// the tabs of all its other workspaces (ADR 0035, F02).
    pub fn next_with_tabs(&self, id: &str, has_tabs: impl Fn(&str) -> bool) -> Option<&str> {
        let count = self.list.len();
        let start = self
            .list
            .iter()
            .position(|workspace| workspace.id == id)
            .map_or(0, |index| index + 1);
        (0..count)
            .map(|offset| self.list[(start + offset) % count].id.as_str())
            .find(|candidate| *candidate != id && has_tabs(candidate))
    }
}

/// Trimmed, single-line, at most [`MAXIMUM_NAME_LENGTH`] characters; never
/// empty (a lone bullet stands in, the editor asks for a name anyway).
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

/// `symbol` when it is one of [`SYMBOLS`], else the default icon: a
/// workspace always shows an icon.
fn valid_symbol(symbol: &str) -> String {
    crate::model::icons::known_or_default(symbol).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_broken_list_gives_one_workspace() {
        let fresh = Workspaces::from_json(None, "Main");
        assert_eq!(fresh.list.len(), 1);
        assert_eq!(fresh.first_id(), FIRST_ID);
        assert_eq!(Workspaces::from_json(Some("not json"), "Main"), fresh);
        assert_eq!(Workspaces::from_json(Some(r#"{"list":[]}"#), "Main"), fresh);
    }

    #[test]
    fn stored_lists_are_cleaned() {
        let json = r#"{"list":[
            {"id":"a","name":"  Work\n","symbol":"briefcase"},
            {"id":"a","name":"Duplicate","symbol":"house"},
            {"id":"","name":"No id","symbol":"house"},
            {"id":"b","name":"","symbol":"rm -rf"}
        ]}"#;
        let workspaces = Workspaces::from_json(Some(json), "Main");
        assert_eq!(workspaces.list.len(), 2);
        assert_eq!(workspaces.list[0].name, "Work");
        assert_eq!(workspaces.list[1].name, "•");
        assert_eq!(workspaces.list[1].symbol, SYMBOLS[0]);
    }

    #[test]
    fn icons_of_the_grown_list_are_kept_and_unknown_ones_fall_back() {
        let json = r#"{"list":[
            {"id":"a","name":"Garden","symbol":"leaf"},
            {"id":"b","name":"Old","symbol":"star"},
            {"id":"c","name":"Future","symbol":"symbol.from.a.later.version"}
        ]}"#;
        let workspaces = Workspaces::from_json(Some(json), "Main");
        assert_eq!(workspaces.list[0].symbol, "leaf");
        assert_eq!(workspaces.list[1].symbol, "star");
        assert_eq!(workspaces.list[2].symbol, "house");
    }

    #[test]
    fn adding_editing_and_removing() {
        let mut workspaces = Workspaces::initial("Main");
        let work = workspaces.add("Work", "briefcase");
        let study = workspaces.add("Study", "unknown");
        assert_ne!(work, study);
        assert_eq!(workspaces.get(&study).unwrap().symbol, SYMBOLS[0]);
        workspaces.edit(&work, "Office", "hammer");
        assert_eq!(workspaces.get(&work).unwrap().name, "Office");
        assert!(workspaces.remove(&work));
        assert!(workspaces.remove(&study));
        assert!(!workspaces.remove(FIRST_ID), "the last one stays");
        let round_trip = Workspaces::from_json(Some(&workspaces.to_json()), "x");
        assert_eq!(round_trip, workspaces);
    }

    #[test]
    fn containers_are_assigned_and_cleared() {
        let mut workspaces = Workspaces::initial("Main");
        let work = workspaces.add("Work", "briefcase");
        workspaces.set_container(&work, "c1");
        assert_eq!(workspaces.get(&work).unwrap().container, "c1");
        let old_format = r#"{"list":[{"id":"main","name":"Main","symbol":"house"}]}"#;
        assert_eq!(
            Workspaces::from_json(Some(old_format), "x").list[0].container,
            ""
        );
        workspaces.clear_container("c1");
        assert_eq!(workspaces.get(&work).unwrap().container, "");
    }

    #[test]
    fn colours_are_checked() {
        let mut workspaces = Workspaces::initial("Main");
        workspaces.set_color(FIRST_ID, "purple");
        assert_eq!(workspaces.list[0].color, "purple");
        workspaces.set_color(FIRST_ID, "chartreuse");
        assert_eq!(workspaces.list[0].color, "");
    }

    #[test]
    fn neighbours_wrap_around() {
        let mut workspaces = Workspaces::initial("Main");
        let second = workspaces.add("Two", "star");
        assert_eq!(workspaces.neighbour(FIRST_ID, 1), second);
        assert_eq!(workspaces.neighbour(&second, 1), FIRST_ID);
        assert_eq!(workspaces.neighbour(FIRST_ID, -1), second);
        assert_eq!(workspaces.neighbour("gone", 1), FIRST_ID);
    }

    #[test]
    fn closing_the_last_tab_leads_to_the_next_workspace_that_has_tabs() {
        let mut workspaces = Workspaces::initial("Main");
        let second = workspaces.add("Two", "star");
        let third = workspaces.add("Three", "star");
        let only_third = |id: &str| id == third;
        assert_eq!(
            workspaces.next_with_tabs(FIRST_ID, only_third),
            Some(third.as_str())
        );
        // Wraps around, and never answers with the emptied workspace.
        assert_eq!(
            workspaces.next_with_tabs(&third, |id| id == FIRST_ID || id == third),
            Some(FIRST_ID)
        );
        assert_eq!(
            workspaces.next_with_tabs(&second, |_| true),
            Some(third.as_str())
        );
        // Nothing left anywhere: the window may close.
        assert_eq!(workspaces.next_with_tabs(FIRST_ID, |_| false), None);
        assert_eq!(
            workspaces.next_with_tabs(FIRST_ID, |id| id == FIRST_ID),
            None
        );
        // A workspace deleted meanwhile still finds the others.
        assert_eq!(
            workspaces.next_with_tabs("gone", |id| id == second),
            Some(second.as_str())
        );
    }
}
