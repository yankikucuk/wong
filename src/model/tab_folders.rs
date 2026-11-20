//! Tab folders (project decision 39), like Zen's: named, collapsible groups
//! of tabs in the sidebar.
//!
//! The model is kept apart from AppKit so it can be tested. A window keeps
//! one [`Folders`] for all of its workspaces: folder ids are unique, and a
//! tab (keyed by its page key) belongs to at most one folder. A folder's
//! tabs always sit next to each other in the tab list; [`Folders::tidy`]
//! restores that after tabs are opened, moved or pinned, so the sidebar can
//! draw a folder as one block.

use std::collections::{HashMap, HashSet};

/// One folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// Unique in the window; tabs name their folder by it.
    pub id: String,
    /// As the user named it.
    pub name: String,
    /// Collapsed folders show only their selected tab, if any.
    pub collapsed: bool,
}

/// A window's folders and which tab is in which.
#[derive(Debug, Default)]
pub struct Folders {
    list: Vec<Folder>,
    /// Page key → folder id.
    members: HashMap<usize, String>,
}

impl Folders {
    /// Adds a folder (or replaces the details of one with the same id).
    pub fn insert(&mut self, folder: Folder) {
        match self
            .list
            .iter_mut()
            .find(|existing| existing.id == folder.id)
        {
            Some(existing) => *existing = folder,
            None => self.list.push(folder),
        }
    }

    /// The folder with `id`.
    pub fn get(&self, id: &str) -> Option<&Folder> {
        self.list.iter().find(|folder| folder.id == id)
    }

    /// Every folder, in the order they were added.
    pub fn all(&self) -> &[Folder] {
        &self.list
    }

    /// The folder of the tab with page key `key`.
    pub fn folder_of(&self, key: usize) -> Option<&Folder> {
        self.members.get(&key).and_then(|id| self.get(id))
    }

    /// Puts the tab in folder `id` (an unknown id does nothing).
    pub fn add(&mut self, key: usize, id: &str) {
        if self.get(id).is_some() {
            self.members.insert(key, id.to_string());
        }
    }

    /// Takes the tab out of its folder.
    pub fn remove(&mut self, key: usize) {
        self.members.remove(&key);
    }

    /// The tab's page key changed (a sleeping tab gets a new web view).
    pub fn rekey(&mut self, old: usize, new: usize) {
        if let Some(id) = self.members.remove(&old) {
            self.members.insert(new, id);
        }
    }

    /// Renames the folder with `id`; an unknown id changes nothing.
    pub fn rename(&mut self, id: &str, name: &str) {
        if let Some(folder) = self.list.iter_mut().find(|folder| folder.id == id) {
            folder.name = name.to_string();
        }
    }

    /// Opens or closes the folder with `id` in the sidebar.
    pub fn toggle_collapsed(&mut self, id: &str) {
        if let Some(folder) = self.list.iter_mut().find(|folder| folder.id == id) {
            folder.collapsed = !folder.collapsed;
        }
    }

    /// Removes the folder; its tabs stay open, outside any folder.
    pub fn delete(&mut self, id: &str) {
        self.list.retain(|folder| folder.id != id);
        self.members.retain(|_, folder| folder != id);
    }

    /// Page keys of the folder's tabs among `order` (the tab list's keys),
    /// in tab order.
    pub fn members_in(&self, id: &str, order: &[usize]) -> Vec<usize> {
        order
            .iter()
            .copied()
            .filter(|key| self.members.get(key).is_some_and(|folder| folder == id))
            .collect()
    }

    /// Keeps the model consistent with a workspace's tab list: `order` are
    /// its page keys in tab order and `pinned` how many come first pinned.
    ///
    /// - Pinned tabs leave their folder (pinned tabs have their own grid).
    /// - A tab between two tabs of the same folder joins it, so a folder's
    ///   tabs stay together (a tab opened from inside a folder lands
    ///   there).
    pub fn tidy(&mut self, order: &[usize], pinned: usize) {
        for key in order.iter().take(pinned) {
            self.members.remove(key);
        }
        let unpinned = order.get(pinned..).unwrap_or_default();
        // One pass from the end notes the nearest member after each tab,
        // one from the start the nearest before: this runs before every
        // refresh of the tab list, and looking both ways from each tab
        // was quadratic in the number of tabs. A tab that joins a folder
        // takes the folder of the member before it, so it changes neither
        // what later tabs find before them nor what earlier ones found
        // after them.
        let mut nearest_after: Vec<Option<usize>> = vec![None; unpinned.len()];
        let mut next_member = None;
        for (position, key) in unpinned.iter().enumerate().rev() {
            nearest_after[position] = next_member;
            if self.members.contains_key(key) {
                next_member = Some(position);
            }
        }
        let mut folder_before: Option<String> = None;
        for (position, key) in unpinned.iter().enumerate() {
            if let Some(folder) = self.members.get(key) {
                folder_before = Some(folder.clone());
                continue;
            }
            let folder_after =
                nearest_after[position].and_then(|after| self.members.get(&unpinned[after]));
            // The nearest members on both sides are in the same folder.
            if let Some(folder) = &folder_before
                && folder_after == Some(folder)
            {
                self.members.insert(*key, folder.clone());
            }
        }
    }

    /// Forgets tabs that are gone and folders with no tabs left. `alive`
    /// are the page keys of every open tab of the window (all workspaces);
    /// `referenced` are folder ids saved tabs of not-yet-opened workspaces
    /// still use.
    pub fn retain_alive(&mut self, alive: &HashSet<usize>, referenced: &HashSet<String>) {
        self.members.retain(|key, _| alive.contains(key));
        let used: HashSet<&String> = self.members.values().collect();
        self.list
            .retain(|folder| used.contains(&folder.id) || referenced.contains(&folder.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(id: &str) -> Folder {
        Folder {
            id: id.into(),
            name: id.to_uppercase(),
            collapsed: false,
        }
    }

    fn with_folders(ids: &[&str]) -> Folders {
        let mut folders = Folders::default();
        for id in ids {
            folders.insert(folder(id));
        }
        folders
    }

    #[test]
    fn tabs_join_and_leave_folders() {
        let mut folders = with_folders(&["a"]);
        folders.add(1, "a");
        folders.add(2, "missing");
        assert_eq!(folders.folder_of(1).map(|f| f.id.as_str()), Some("a"));
        assert!(folders.folder_of(2).is_none());
        folders.rekey(1, 9);
        assert!(folders.folder_of(1).is_none());
        assert_eq!(folders.members_in("a", &[5, 9, 7]), vec![9]);
        folders.remove(9);
        assert!(folders.members_in("a", &[9]).is_empty());
    }

    #[test]
    fn a_tab_between_members_joins_the_folder() {
        let mut folders = with_folders(&["a", "b"]);
        folders.add(10, "a");
        folders.add(12, "a");
        folders.add(20, "b");
        // 11 sits inside folder a; 13 sits between a and b (no join).
        folders.tidy(&[10, 11, 12, 13, 20], 0);
        assert_eq!(folders.members_in("a", &[10, 11, 12, 13]), vec![10, 11, 12]);
        assert!(folders.folder_of(13).is_none());
    }

    #[test]
    fn a_member_of_another_folder_breaks_the_run() {
        let mut folders = with_folders(&["a", "b"]);
        folders.add(1, "a");
        folders.add(3, "b");
        folders.add(5, "a");
        folders.tidy(&[1, 2, 3, 4, 5], 0);
        assert!(folders.folder_of(2).is_none());
        assert!(folders.folder_of(4).is_none());
    }

    #[test]
    fn long_gaps_fill_and_runs_of_two_folders_stay_apart() {
        let mut folders = with_folders(&["a", "b"]);
        folders.add(1, "a");
        folders.add(5, "a");
        folders.add(6, "b");
        folders.add(9, "b");
        folders.tidy(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 0);
        assert_eq!(
            folders.members_in("a", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]),
            vec![1, 2, 3, 4, 5]
        );
        assert_eq!(
            folders.members_in("b", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]),
            vec![6, 7, 8, 9]
        );
        assert!(folders.folder_of(0).is_none());
        assert!(folders.folder_of(10).is_none());
    }

    #[test]
    fn pinned_tabs_leave_their_folder() {
        let mut folders = with_folders(&["a"]);
        folders.add(1, "a");
        folders.add(2, "a");
        folders.tidy(&[1, 2], 1);
        assert!(folders.folder_of(1).is_none());
        assert!(folders.folder_of(2).is_some());
    }

    #[test]
    fn empty_folders_go_unless_saved_tabs_use_them() {
        let mut folders = with_folders(&["a", "b", "c"]);
        folders.add(1, "a");
        folders.add(2, "b");
        let alive = HashSet::from([1]);
        let referenced = HashSet::from(["c".to_string()]);
        folders.retain_alive(&alive, &referenced);
        let ids: Vec<&str> = folders.all().iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
    }

    #[test]
    fn renaming_collapsing_and_deleting() {
        let mut folders = with_folders(&["a"]);
        folders.add(1, "a");
        folders.rename("a", "Work");
        folders.toggle_collapsed("a");
        assert_eq!(
            folders.get("a").map(|f| (f.name.as_str(), f.collapsed)),
            Some(("Work", true))
        );
        folders.delete("a");
        assert!(folders.get("a").is_none());
        assert!(folders.folder_of(1).is_none());
    }
}
