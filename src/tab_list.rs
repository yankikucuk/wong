//! The ordered tabs of one window and which one is selected.
//!
//! Generic over the tab type and free of AppKit, so the rules for where new
//! tabs go and what gets selected after a close are unit tested here. The
//! window controller stores its web views in a `TabList<Tab>`.

/// An ordered, non-empty-or-empty list with exactly one selected item when
/// it is not empty.
#[derive(Debug)]
pub struct TabList<T> {
    items: Vec<T>,
    selected: usize,
}

/// What closing a tab left behind.
#[derive(Debug, PartialEq, Eq)]
pub enum AfterClose<T> {
    /// The closed tab; another one is now selected.
    Closed(T),
    /// The closed tab was the last one; the window should close.
    ClosedLast(T),
}

impl<T> TabList<T> {
    pub const fn new() -> Self {
        TabList {
            items: Vec::new(),
            selected: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        self.items.get(index)
    }

    pub fn selected_index(&self) -> Option<usize> {
        (!self.is_empty()).then_some(self.selected)
    }

    pub fn selected(&self) -> Option<&T> {
        self.items.get(self.selected)
    }

    pub fn position(&self, predicate: impl Fn(&T) -> bool) -> Option<usize> {
        self.items.iter().position(predicate)
    }

    /// Adds a tab at the end and selects it (⌘T).
    pub fn push_and_select(&mut self, item: T) -> usize {
        self.items.push(item);
        self.selected = self.items.len() - 1;
        self.selected
    }

    /// Inserts a tab right after the selected one (links opened in a new
    /// tab stay next to the page they came from). Selects it when `select`.
    pub fn insert_after_selected(&mut self, item: T, select: bool) -> usize {
        let index = if self.items.is_empty() {
            0
        } else {
            self.selected + 1
        };
        self.items.insert(index, item);
        if select || self.items.len() == 1 {
            self.selected = index;
        }
        index
    }

    /// Selects `index`; out-of-range indices are ignored.
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.selected = index;
            true
        } else {
            false
        }
    }

    /// Moves the tab at `from` to position `to` (dragging a tab). The
    /// selection stays on the same tab. Out-of-range indices do nothing.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || to >= self.items.len() || from == to {
            return;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.selected = if self.selected == from {
            to
        } else if from < self.selected && to >= self.selected {
            self.selected - 1
        } else if from > self.selected && to <= self.selected {
            self.selected + 1
        } else {
            self.selected
        };
    }

    /// The tab ⌘1…⌘8 selects (`number` 1-8), or the last tab for ⌘9, as in
    /// Safari. `None` when there is no such tab.
    pub fn index_for_shortcut(&self, number: usize) -> Option<usize> {
        match number {
            9 => self.items.len().checked_sub(1),
            1..=8 if number <= self.items.len() => Some(number - 1),
            _ => None,
        }
    }

    /// Selects the next tab, wrapping around at the end.
    pub fn select_next(&mut self) {
        if !self.items.is_empty() {
            self.selected = (self.selected + 1) % self.items.len();
        }
    }

    /// Selects the previous tab, wrapping around at the start.
    pub fn select_previous(&mut self) {
        if !self.items.is_empty() {
            self.selected = (self.selected + self.items.len() - 1) % self.items.len();
        }
    }

    /// Removes the tab at `index`. Closing the selected tab selects its right
    /// neighbour, or the left one when it was the last, like Safari.
    pub fn close(&mut self, index: usize) -> Option<AfterClose<T>> {
        if index >= self.items.len() {
            return None;
        }
        let removed = self.items.remove(index);
        if self.items.is_empty() {
            self.selected = 0;
            return Some(AfterClose::ClosedLast(removed));
        }
        if index < self.selected || self.selected == self.items.len() {
            self.selected -= 1;
        }
        Some(AfterClose::Closed(removed))
    }
}

impl<T> Default for TabList<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list_of(items: &[&'static str], selected: usize) -> TabList<&'static str> {
        let mut list = TabList::new();
        for item in items {
            list.push_and_select(*item);
        }
        list.select(selected);
        list
    }

    #[test]
    fn empty_list_has_no_selection() {
        let list: TabList<u8> = TabList::new();
        assert_eq!(list.selected_index(), None);
        assert_eq!(list.selected(), None);
    }

    #[test]
    fn push_selects_the_new_tab() {
        let list = list_of(&["a", "b"], 1);
        assert_eq!(list.selected(), Some(&"b"));
    }

    #[test]
    fn insert_after_selected_keeps_tabs_together() {
        let mut list = list_of(&["a", "b", "c"], 0);
        let index = list.insert_after_selected("link", false);
        assert_eq!(index, 1);
        assert_eq!(
            list.iter().copied().collect::<Vec<_>>(),
            ["a", "link", "b", "c"]
        );
        assert_eq!(list.selected(), Some(&"a"));

        list.insert_after_selected("front", true);
        assert_eq!(list.selected(), Some(&"front"));
    }

    #[test]
    fn closing_selected_tab_selects_right_neighbour() {
        let mut list = list_of(&["a", "b", "c"], 1);
        assert_eq!(list.close(1), Some(AfterClose::Closed("b")));
        assert_eq!(list.selected(), Some(&"c"));
    }

    #[test]
    fn closing_last_selected_tab_selects_left_neighbour() {
        let mut list = list_of(&["a", "b", "c"], 2);
        list.close(2);
        assert_eq!(list.selected(), Some(&"b"));
    }

    #[test]
    fn closing_a_tab_before_the_selection_keeps_the_same_tab_selected() {
        let mut list = list_of(&["a", "b", "c"], 2);
        list.close(0);
        assert_eq!(list.selected(), Some(&"c"));
    }

    #[test]
    fn closing_a_tab_after_the_selection_keeps_the_same_tab_selected() {
        let mut list = list_of(&["a", "b", "c"], 0);
        list.close(2);
        assert_eq!(list.selected(), Some(&"a"));
    }

    #[test]
    fn closing_the_only_tab_reports_it() {
        let mut list = list_of(&["a"], 0);
        assert_eq!(list.close(0), Some(AfterClose::ClosedLast("a")));
        assert!(list.is_empty());
        assert_eq!(list.close(0), None);
    }

    #[test]
    fn moving_keeps_the_selected_tab_selected() {
        let mut list = list_of(&["a", "b", "c", "d"], 1);
        list.move_tab(1, 3);
        assert_eq!(
            list.iter().copied().collect::<Vec<_>>(),
            ["a", "c", "d", "b"]
        );
        assert_eq!(list.selected(), Some(&"b"));

        list.move_tab(0, 2);
        assert_eq!(
            list.iter().copied().collect::<Vec<_>>(),
            ["c", "d", "a", "b"]
        );
        assert_eq!(list.selected(), Some(&"b"));

        list.move_tab(3, 0);
        assert_eq!(
            list.iter().copied().collect::<Vec<_>>(),
            ["b", "c", "d", "a"]
        );
        assert_eq!(list.selected(), Some(&"b"));
    }

    #[test]
    fn moving_other_tabs_across_the_selection_shifts_it() {
        let mut list = list_of(&["a", "b", "c"], 1);
        list.move_tab(0, 2);
        assert_eq!(list.selected(), Some(&"b"));
        list.move_tab(2, 0);
        assert_eq!(list.selected(), Some(&"b"));
        list.move_tab(5, 0);
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn number_shortcuts_follow_safari() {
        let list = list_of(&["a", "b", "c"], 0);
        assert_eq!(list.index_for_shortcut(1), Some(0));
        assert_eq!(list.index_for_shortcut(3), Some(2));
        assert_eq!(list.index_for_shortcut(4), None);
        assert_eq!(list.index_for_shortcut(9), Some(2));
        assert_eq!(TabList::<u8>::new().index_for_shortcut(9), None);
    }

    #[test]
    fn next_and_previous_wrap_around() {
        let mut list = list_of(&["a", "b", "c"], 2);
        list.select_next();
        assert_eq!(list.selected(), Some(&"a"));
        list.select_previous();
        assert_eq!(list.selected(), Some(&"c"));
    }
}
