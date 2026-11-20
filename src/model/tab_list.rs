//! The ordered tabs of one window and which one is selected.
//!
//! Generic over the tab type and free of AppKit, so the rules for where new
//! tabs go and what gets selected after a close are unit tested here. The
//! window controller stores its web views in a `TabList<Tab>`.
//!
//! Pinned tabs (project decision 35, 10c) are always the first
//! `pinned_count` items. Every operation keeps that invariant: new tabs
//! never land among the pinned ones, and dragging a tab never crosses the
//! border between the two groups (pin or unpin it instead).

/// An ordered list of tabs with exactly one selected when it is not
/// empty.
#[derive(Debug)]
pub struct TabList<T> {
    items: Vec<T>,
    selected: usize,
    /// How many tabs at the start of `items` are pinned.
    pinned_count: usize,
}

/// What ⌘W does to the selected tab.
#[derive(Debug, PartialEq, Eq)]
pub enum CloseShortcut {
    /// Close the tab at this index.
    Close(usize),
    /// The tab is pinned: keep it and show this unpinned tab instead, as
    /// Safari does, so ⌘W never throws away a pinned tab by accident.
    Select(usize),
    /// The tab is pinned and every other tab is too: nothing happens.
    Stay,
}

/// What "Clear" does to a workspace's tabs (decision 55): it closes the
/// unpinned ones and never leaves the window without a tab.
#[derive(Debug, PartialEq, Eq)]
pub struct ClearPlan {
    /// Indices of the tabs to close, in list order.
    pub close: Vec<usize>,
    /// Whether a new tab has to open first, because no pinned tab would
    /// be left and closing the last tab closes the window.
    pub opens_new_tab: bool,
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
    /// An empty list.
    pub const fn new() -> Self {
        TabList {
            items: Vec::new(),
            selected: 0,
            pinned_count: 0,
        }
    }

    /// How many tabs the list holds.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the list holds no tab.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The tabs in order, pinned ones first.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }

    /// The tab at `index`, if there is one.
    pub fn get(&self, index: usize) -> Option<&T> {
        self.items.get(index)
    }

    /// Where the selected tab is; `None` only when the list is empty.
    pub fn selected_index(&self) -> Option<usize> {
        (!self.is_empty()).then_some(self.selected)
    }

    /// The selected tab; `None` only when the list is empty.
    pub fn selected(&self) -> Option<&T> {
        self.items.get(self.selected)
    }

    /// Where the first tab `predicate` accepts is.
    pub fn position(&self, predicate: impl Fn(&T) -> bool) -> Option<usize> {
        self.items.iter().position(predicate)
    }

    /// Adds a tab at the end and selects it (⌘T).
    pub fn push_and_select(&mut self, item: T) -> usize {
        self.items.push(item);
        self.selected = self.items.len() - 1;
        self.selected
    }

    /// Adds a tab at the end without changing the selection (restoring a
    /// session). The first tab of an empty list becomes the selected one.
    pub fn push(&mut self, item: T) -> usize {
        self.items.push(item);
        self.items.len() - 1
    }

    /// Inserts a tab right after the selected one (links opened in a new
    /// tab stay next to the page they came from). Selects it when `select`.
    /// A link opened from a pinned tab goes right after the pinned group,
    /// so the new tab is never pinned itself.
    pub fn insert_after_selected(&mut self, item: T, select: bool) -> usize {
        let index = if self.items.is_empty() {
            0
        } else {
            (self.selected + 1).max(self.pinned_count)
        };
        self.items.insert(index, item);
        if select || self.items.len() == 1 {
            self.selected = index;
        }
        index
    }

    /// Inserts `item` at `index` and selects it: a tab that arrives from
    /// another window at the place it was dropped. The place is kept
    /// after the pinned tabs and within the list.
    pub fn insert_and_select(&mut self, index: usize, item: T) -> usize {
        let index = index.clamp(self.pinned_count, self.items.len());
        self.items.insert(index, item);
        self.selected = index;
        index
    }

    /// Inserts `item` at `index`, selecting it only when `select`: a tab a
    /// web extension opens (`tabs.create`, `tabs.duplicate`), which may ask
    /// to stay in the background. The place is kept after the pinned tabs
    /// and within the list; the selected tab stays selected otherwise.
    pub fn insert_at(&mut self, index: usize, item: T, select: bool) -> usize {
        let was_empty = self.items.is_empty();
        let index = index.clamp(self.pinned_count, self.items.len());
        self.items.insert(index, item);
        if select || was_empty {
            self.selected = index;
        } else if index <= self.selected {
            self.selected += 1;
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
    /// The target is kept inside the tab's own group: a pinned tab stays
    /// among the pinned ones and an unpinned tab cannot be dropped there.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || to >= self.items.len() {
            return;
        }
        let to = if from < self.pinned_count {
            to.min(self.pinned_count - 1)
        } else {
            to.max(self.pinned_count)
        };
        self.move_item(from, to);
    }

    /// Moves an item without looking at the pinned groups.
    fn move_item(&mut self, from: usize, to: usize) {
        if from == to {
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

    /// Puts `item` in place of the item at `index` (same position, pin and
    /// selection) and returns the old one.
    pub fn replace(&mut self, index: usize, item: T) -> Option<T> {
        let slot = self.items.get_mut(index)?;
        Some(std::mem::replace(slot, item))
    }

    /// How many tabs are pinned (they are the first ones).
    pub fn pinned_count(&self) -> usize {
        self.pinned_count
    }

    /// Whether the tab at `index` is in the pinned group.
    pub fn is_pinned(&self, index: usize) -> bool {
        index < self.pinned_count
    }

    /// Pins or unpins the tab at `index` and returns where it is now. A
    /// newly pinned tab goes to the end of the pinned group; an unpinned
    /// one becomes the first unpinned tab, right where the border was, so
    /// it moves as little as possible. The selection stays on the same tab.
    pub fn set_pinned(&mut self, index: usize, pinned: bool) -> Option<usize> {
        if index >= self.items.len() {
            return None;
        }
        if pinned == self.is_pinned(index) {
            return Some(index);
        }
        let destination = if pinned {
            self.pinned_count
        } else {
            self.pinned_count - 1
        };
        self.move_item(index, destination);
        if pinned {
            self.pinned_count += 1;
        } else {
            self.pinned_count -= 1;
        }
        Some(destination)
    }

    /// What ⌘W should do with the selected tab. An unpinned tab closes; a
    /// pinned one stays and the nearest unpinned tab is shown instead (the
    /// first one after the pinned group). The tab's own close command in
    /// its context menu still closes a pinned tab.
    pub fn close_shortcut(&self) -> Option<CloseShortcut> {
        let selected = self.selected_index()?;
        if !self.is_pinned(selected) {
            return Some(CloseShortcut::Close(selected));
        }
        Some(if self.pinned_count < self.items.len() {
            CloseShortcut::Select(self.pinned_count)
        } else {
            CloseShortcut::Stay
        })
    }

    /// Removes the tab at `index`. Closing the selected tab selects its right
    /// neighbour, or the left one when it was the last, like Safari.
    pub fn close(&mut self, index: usize) -> Option<AfterClose<T>> {
        if index >= self.items.len() {
            return None;
        }
        if index < self.pinned_count {
            self.pinned_count -= 1;
        }
        let removed = self.items.remove(index);
        if self.items.is_empty() {
            self.selected = 0;
            self.pinned_count = 0;
            return Some(AfterClose::ClosedLast(removed));
        }
        if index < self.selected || self.selected == self.items.len() {
            self.selected -= 1;
        }
        Some(AfterClose::Closed(removed))
    }

    /// Removes the tabs at `indices` in one step and returns them in list
    /// order. The selected tab stays selected when it is not among them;
    /// otherwise the nearest tab after it that stays is selected, or
    /// failing that the nearest before it, as when tabs are closed one
    /// by one. Indices outside the list are ignored.
    ///
    /// For Clear, Close Other Tabs and the like: closing one by one
    /// selected, showed and (for a sleeping tab) started loading each tab
    /// that was closed a moment later (ADR 0035, F09).
    pub fn close_many(&mut self, indices: &[usize]) -> Vec<T> {
        let count = self.items.len();
        // A mark per tab: looking each index up in `indices` made closing
        // most of a long list quadratic.
        let mut marked = vec![false; count];
        for &index in indices.iter().filter(|&&index| index < count) {
            marked[index] = true;
        }
        let closing = |index: usize| marked[index];
        // Where the selection goes, as an index in the list before anything
        // is removed.
        let kept_selection = (self.selected..count)
            .chain((0..self.selected).rev())
            .find(|index| !closing(*index));
        let selected_after = kept_selection.map_or(0, |kept| {
            kept - (0..kept).filter(|index| closing(*index)).count()
        });
        self.pinned_count -= (0..self.pinned_count)
            .filter(|index| closing(*index))
            .count();
        let mut removed = Vec::new();
        for (index, item) in std::mem::take(&mut self.items).into_iter().enumerate() {
            if closing(index) {
                removed.push(item);
            } else {
                self.items.push(item);
            }
        }
        self.selected = selected_after;
        removed
    }

    /// What "Clear" would do now: close every unpinned tab. `None` when
    /// there is nothing to clear, which is when no tab is unpinned or the
    /// only unpinned tab is blank (`is_blank`: a tab with no page worth
    /// reopening, such as the new tab page). Pinned tabs always stay.
    pub fn clear_plan(&self, is_blank: impl Fn(&T) -> bool) -> Option<ClearPlan> {
        let close: Vec<usize> = (self.pinned_count..self.items.len()).collect();
        let nothing_to_clear = match close.as_slice() {
            [] => true,
            [only] => is_blank(&self.items[*only]),
            _ => false,
        };
        if nothing_to_clear {
            return None;
        }
        Some(ClearPlan {
            close,
            opens_new_tab: self.pinned_count == 0,
        })
    }

    /// Puts `items` first, pinned, in their order, keeping the selected tab
    /// selected (Essentials arriving from another workspace, decision 42).
    pub fn insert_pinned_front(&mut self, items: Vec<T>) {
        let count = items.len();
        let was_empty = self.items.is_empty();
        self.items.splice(0..0, items);
        self.pinned_count += count;
        if !was_empty {
            self.selected += count;
        }
    }
}

impl<T> Default for TabList<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_background_insert_keeps_the_selected_tab_selected() {
        let mut tabs = TabList::new();
        for tab in ["a", "b", "c"] {
            tabs.push(tab);
        }
        tabs.select(1);
        assert_eq!(tabs.insert_at(0, "new", false), 0);
        assert_eq!(tabs.selected(), Some(&"b"));
        assert_eq!(tabs.insert_at(99, "end", false), 4);
        assert_eq!(tabs.selected(), Some(&"b"));
        assert_eq!(tabs.insert_at(2, "front", true), 2);
        assert_eq!(tabs.selected(), Some(&"front"));
    }

    #[test]
    fn an_insert_never_lands_among_the_pinned_tabs() {
        let mut tabs = TabList::new();
        for tab in ["pin", "a"] {
            tabs.push_and_select(tab);
        }
        tabs.set_pinned(0, true);
        assert_eq!(tabs.insert_at(0, "new", false), 1);
        assert_eq!(
            tabs.iter().copied().collect::<Vec<_>>(),
            ["pin", "new", "a"]
        );
        let mut empty = TabList::new();
        assert_eq!(empty.insert_at(5, "only", false), 0);
        assert_eq!(empty.selected(), Some(&"only"));
    }

    #[test]
    fn an_arriving_tab_is_inserted_after_the_pinned_tabs_and_selected() {
        let mut tabs = TabList::new();
        for tab in ["pin", "a", "b"] {
            tabs.push_and_select(tab);
        }
        tabs.set_pinned(0, true);
        assert_eq!(tabs.insert_and_select(2, "moved"), 2);
        assert_eq!(
            tabs.iter().copied().collect::<Vec<_>>(),
            ["pin", "a", "moved", "b"]
        );
        assert_eq!(tabs.selected(), Some(&"moved"));
        // Never among the pinned tabs, never past the end.
        assert_eq!(tabs.insert_and_select(0, "front"), 1);
        assert_eq!(tabs.insert_and_select(99, "last"), 5);
        assert_eq!(tabs.selected(), Some(&"last"));
        assert_eq!(tabs.pinned_count(), 1);
        let mut empty = TabList::new();
        assert_eq!(empty.insert_and_select(3, "only"), 0);
        assert_eq!(empty.selected(), Some(&"only"));
    }

    #[test]
    fn clear_closes_the_unpinned_tabs_and_keeps_the_pinned_ones() {
        let mut tabs = TabList::new();
        for tab in ["pin", "a", "b", "c"] {
            tabs.push_and_select(tab);
        }
        tabs.set_pinned(0, true);
        assert_eq!(
            tabs.clear_plan(|_| false),
            Some(ClearPlan {
                close: vec![1, 2, 3],
                opens_new_tab: false,
            })
        );
    }

    #[test]
    fn clear_opens_a_new_tab_when_no_pinned_tab_would_be_left() {
        let mut tabs = TabList::new();
        tabs.push_and_select("a");
        tabs.push_and_select("b");
        assert_eq!(
            tabs.clear_plan(|_| false),
            Some(ClearPlan {
                close: vec![0, 1],
                opens_new_tab: true,
            })
        );
    }

    #[test]
    fn closing_many_tabs_keeps_the_selected_one() {
        let mut list = list_of(&["a", "b", "c", "d", "e"], 2);
        assert_eq!(list.close_many(&[0, 3, 4, 9]), ["a", "d", "e"]);
        assert_eq!(order(&list), ["b", "c"]);
        assert_eq!(list.selected(), Some(&"c"));
    }

    #[test]
    fn closing_many_tabs_with_the_selected_one_selects_a_neighbour() {
        // The next tab that stays …
        let mut list = list_of(&["a", "b", "c", "d", "e"], 1);
        assert_eq!(list.close_many(&[1, 2]), ["b", "c"]);
        assert_eq!(list.selected(), Some(&"d"));
        // … or, when none follows, the nearest before.
        let mut list = list_of(&["a", "b", "c", "d", "e"], 3);
        assert_eq!(list.close_many(&[2, 3, 4]), ["c", "d", "e"]);
        assert_eq!(list.selected(), Some(&"b"));
    }

    #[test]
    fn clear_as_one_step_keeps_the_pinned_tabs_and_shows_one_of_them() {
        let mut list = pinned_list(&["mail", "chat", "a", "b", "c"], 2, 3);
        let plan = list.clear_plan(|_| false).unwrap();
        assert_eq!(list.close_many(&plan.close), ["a", "b", "c"]);
        assert_eq!(order(&list), ["mail", "chat"]);
        assert_eq!(list.pinned_count(), 2);
        assert_eq!(list.selected(), Some(&"chat"));
        // Pinned tabs can be among the closed ones.
        assert_eq!(list.close_many(&[0]), ["mail"]);
        assert_eq!(list.pinned_count(), 1);
        assert_eq!(list.selected(), Some(&"chat"));
    }

    #[test]
    fn closing_every_tab_at_once_leaves_an_empty_list() {
        let mut list = pinned_list(&["mail", "a"], 1, 1);
        assert_eq!(list.close_many(&[0, 1]), ["mail", "a"]);
        assert!(list.is_empty());
        assert_eq!(list.selected(), None);
        assert_eq!(list.pinned_count(), 0);
        assert!(list.close_many(&[0]).is_empty());
    }

    #[test]
    fn clear_has_nothing_to_do_without_unpinned_pages() {
        let empty: TabList<&str> = TabList::new();
        assert_eq!(empty.clear_plan(|_| false), None);

        let mut only_pinned = TabList::new();
        only_pinned.push_and_select("pin");
        only_pinned.set_pinned(0, true);
        assert_eq!(only_pinned.clear_plan(|_| false), None);

        // One blank tab is what Clear would leave behind anyway.
        let mut blank = TabList::new();
        blank.push_and_select("");
        assert_eq!(blank.clear_plan(|tab| tab.is_empty()), None);

        // A blank tab among others is cleared with them.
        blank.push_and_select("a");
        assert_eq!(
            blank.clear_plan(|tab| tab.is_empty()),
            Some(ClearPlan {
                close: vec![0, 1],
                opens_new_tab: true,
            })
        );

        // A single unpinned page is worth clearing.
        let mut one = TabList::new();
        one.push_and_select("a");
        assert!(one.clear_plan(|tab| tab.is_empty()).is_some());
    }

    #[test]
    fn essentials_arrive_pinned_in_front_without_moving_the_selection() {
        let mut tabs = TabList::new();
        tabs.push_and_select("p");
        tabs.push_and_select("a");
        tabs.push_and_select("b");
        tabs.set_pinned(0, true);
        tabs.select(2);
        tabs.insert_pinned_front(vec!["e1", "e2"]);
        assert_eq!(tabs.pinned_count(), 3);
        assert_eq!(tabs.get(0), Some(&"e1"));
        assert_eq!(tabs.get(2), Some(&"p"));
        assert_eq!(tabs.selected(), Some(&"b"));
        let mut empty: TabList<&str> = TabList::new();
        empty.insert_pinned_front(vec!["e"]);
        assert_eq!(empty.selected(), Some(&"e"));
        assert_eq!(empty.pinned_count(), 1);
    }

    #[test]
    fn replacing_keeps_position_pin_and_selection() {
        let mut tabs = TabList::new();
        tabs.push_and_select("a");
        tabs.push_and_select("b");
        tabs.set_pinned(0, true);
        tabs.select(1);
        assert_eq!(tabs.replace(0, "a2"), Some("a"));
        assert!(tabs.is_pinned(0));
        assert_eq!(tabs.selected(), Some(&"b"));
        assert_eq!(tabs.get(0), Some(&"a2"));
        assert_eq!(tabs.replace(5, "x"), None);
    }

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

    fn pinned_list(
        items: &[&'static str],
        pinned: usize,
        selected: usize,
    ) -> TabList<&'static str> {
        let mut list = list_of(items, selected);
        for index in 0..pinned {
            list.set_pinned(index, true);
        }
        list
    }

    fn order(list: &TabList<&'static str>) -> Vec<&'static str> {
        list.iter().copied().collect()
    }

    #[test]
    fn pinning_moves_the_tab_to_the_end_of_the_pinned_group() {
        let mut list = list_of(&["a", "b", "c", "d"], 3);
        assert_eq!(list.set_pinned(2, true), Some(0));
        assert_eq!(order(&list), ["c", "a", "b", "d"]);
        assert_eq!(list.set_pinned(3, true), Some(1));
        assert_eq!(order(&list), ["c", "d", "a", "b"]);
        assert_eq!(list.pinned_count(), 2);
        assert!(list.is_pinned(1) && !list.is_pinned(2));
        assert_eq!(list.selected(), Some(&"d"));
        // Pinning a pinned tab changes nothing.
        assert_eq!(list.set_pinned(0, true), Some(0));
        assert_eq!(list.pinned_count(), 2);
    }

    #[test]
    fn unpinning_puts_the_tab_first_after_the_pinned_group() {
        let mut list = pinned_list(&["a", "b", "c", "d"], 3, 0);
        assert_eq!(list.set_pinned(0, false), Some(2));
        assert_eq!(order(&list), ["b", "c", "a", "d"]);
        assert_eq!(list.pinned_count(), 2);
        assert_eq!(list.selected(), Some(&"a"));
        assert_eq!(list.set_pinned(9, false), None);
    }

    #[test]
    fn dragging_never_crosses_the_pinned_border() {
        let mut list = pinned_list(&["a", "b", "c", "d"], 2, 0);
        list.move_tab(0, 3);
        assert_eq!(order(&list), ["b", "a", "c", "d"]);
        list.move_tab(3, 0);
        assert_eq!(order(&list), ["b", "a", "d", "c"]);
        assert_eq!(list.pinned_count(), 2);
    }

    #[test]
    fn links_from_a_pinned_tab_open_after_the_pinned_group() {
        let mut list = pinned_list(&["a", "b", "c"], 2, 0);
        assert_eq!(list.insert_after_selected("link", false), 2);
        assert_eq!(order(&list), ["a", "b", "link", "c"]);
        assert_eq!(list.pinned_count(), 2);
    }

    #[test]
    fn command_w_keeps_pinned_tabs() {
        let mut list = pinned_list(&["a", "b", "c"], 1, 0);
        assert_eq!(list.close_shortcut(), Some(CloseShortcut::Select(1)));
        list.select(2);
        assert_eq!(list.close_shortcut(), Some(CloseShortcut::Close(2)));
        let only_pinned = pinned_list(&["a", "b"], 2, 1);
        assert_eq!(only_pinned.close_shortcut(), Some(CloseShortcut::Stay));
        assert_eq!(TabList::<u8>::new().close_shortcut(), None);
    }

    #[test]
    fn closing_a_pinned_tab_shrinks_the_pinned_group() {
        let mut list = pinned_list(&["a", "b", "c"], 2, 2);
        list.close(0);
        assert_eq!(list.pinned_count(), 1);
        assert_eq!(order(&list), ["b", "c"]);
        list.close(1);
        list.close(0);
        assert_eq!(list.pinned_count(), 0);
    }

    #[test]
    fn pushing_keeps_the_selection() {
        let mut tabs = TabList::default();
        tabs.push("a");
        tabs.push("b");
        assert_eq!(tabs.selected(), Some(&"a"));
        tabs.select(1);
        tabs.push("c");
        assert_eq!(tabs.selected(), Some(&"b"));
        assert_eq!(tabs.len(), 3);
    }
}
