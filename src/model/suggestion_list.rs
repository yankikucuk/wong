//! What the address field suggests, and in which order (decision 50).
//!
//! The list follows the address bars people find clearest (Firefox's,
//! Arc's command bar): the first row always says what Return will do
//! (search for the text, or go to the address), then open tabs to switch
//! to, then pages from bookmarks and history, then menu commands. Each
//! group has a cap so one kind cannot crowd out the others, and a page
//! that is already open appears once, as the open tab.
//!
//! Pure and tested; the window builds the rows (`address_suggestions`).

/// The key that runs the action row, as its key label shows it.
pub const RETURN_KEY: &str = "↩";

/// What choosing a suggestion does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SuggestionKind {
    /// What Return does with the typed text: search, or open the address.
    Action,
    /// Switch to a tab that is already open.
    OpenTab,
    /// Open a page from bookmarks or history.
    #[default]
    Page,
    /// Run a menu command (decision 42).
    Command,
}

/// One row of the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestion {
    /// The address to open (pages, open tabs, the action).
    pub url: String,
    /// The page's or the command's title.
    pub title: String,
    /// The page is a bookmark, not only a page from the history.
    pub is_bookmark: bool,
    /// A menu command to run instead of a page to open.
    pub command: Option<String>,
    /// Shown at the row's end in the secondary colour: the site, "Switch
    /// to Tab", the search engine, or a command's menu.
    pub detail: String,
    /// The keys that do what the row does, shown as a key label after the
    /// detail: Return for the action row, a command's shortcut.
    pub keys: Option<String>,
    /// What choosing it does, and the group it is listed in.
    pub kind: SuggestionKind,
}

/// Most rows in the list.
pub const MAXIMUM_ROWS: usize = 10;
/// Most open tabs listed.
pub const MAXIMUM_OPEN_TABS: usize = 3;
/// Most commands listed.
pub const MAXIMUM_COMMANDS: usize = 3;

/// The list in display order: the action, open tabs, pages, commands.
/// Pages that are open as tabs are dropped (the tab row stands for them).
pub fn arrange(
    action: Option<Suggestion>,
    open_tabs: Vec<Suggestion>,
    pages: Vec<Suggestion>,
    commands: Vec<Suggestion>,
) -> Vec<Suggestion> {
    let open_tabs: Vec<Suggestion> = open_tabs.into_iter().take(MAXIMUM_OPEN_TABS).collect();
    let commands: Vec<Suggestion> = commands.into_iter().take(MAXIMUM_COMMANDS).collect();
    let fixed = usize::from(action.is_some()) + open_tabs.len() + commands.len();
    let room_for_pages = MAXIMUM_ROWS.saturating_sub(fixed);
    let pages: Vec<Suggestion> = pages
        .into_iter()
        .filter(|page| !open_tabs.iter().any(|tab| tab.url == page.url))
        .take(room_for_pages)
        .collect();
    action
        .into_iter()
        .chain(open_tabs)
        .chain(pages)
        .chain(commands)
        .collect()
}

/// The address whose site icon a row shows, if it shows one: open tabs,
/// pages, and the action row when Return goes to an address. A search and
/// a command have no site, so they show a symbol.
pub fn icon_address(item: &Suggestion) -> Option<&str> {
    match item.kind {
        SuggestionKind::OpenTab | SuggestionKind::Page => Some(&item.url),
        SuggestionKind::Action if goes_to_address(item) => Some(&item.url),
        SuggestionKind::Action | SuggestionKind::Command => None,
    }
}

/// Whether the action row opens an address (its detail is that address)
/// rather than searching (its detail is the search engine's name).
pub fn goes_to_address(item: &Suggestion) -> bool {
    item.kind == SuggestionKind::Action
        && (item.detail.starts_with("https://") || item.detail.starts_with("http://"))
}

/// The index the highlight lands on after moving `step` rows (−1 up, +1
/// down) from `selected` in a list of `count` rows: it stops at both ends
/// instead of wrapping round.
pub fn moved_selection(selected: usize, step: isize, count: usize) -> usize {
    let last = count.saturating_sub(1) as isize;
    (selected as isize + step).clamp(0, last) as usize
}

/// Indices where a group starts, with its kind: where the list shows a
/// section heading. The action row has no heading.
pub fn group_starts(items: &[Suggestion]) -> Vec<(usize, SuggestionKind)> {
    let mut starts = Vec::new();
    let mut previous: Option<SuggestionKind> = None;
    for (index, item) in items.iter().enumerate() {
        if previous != Some(item.kind) && item.kind != SuggestionKind::Action {
            starts.push((index, item.kind));
        }
        previous = Some(item.kind);
    }
    starts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: SuggestionKind, url: &str) -> Suggestion {
        Suggestion {
            url: url.into(),
            kind,
            ..Suggestion::default()
        }
    }

    #[test]
    fn the_action_comes_first_and_groups_follow_in_order() {
        let list = arrange(
            Some(item(SuggestionKind::Action, "search")),
            vec![item(SuggestionKind::OpenTab, "a")],
            vec![item(SuggestionKind::Page, "b")],
            vec![item(SuggestionKind::Command, "")],
        );
        let kinds: Vec<SuggestionKind> = list.iter().map(|item| item.kind).collect();
        assert_eq!(
            kinds,
            [
                SuggestionKind::Action,
                SuggestionKind::OpenTab,
                SuggestionKind::Page,
                SuggestionKind::Command
            ]
        );
        assert_eq!(
            group_starts(&list),
            [
                (1, SuggestionKind::OpenTab),
                (2, SuggestionKind::Page),
                (3, SuggestionKind::Command)
            ]
        );
    }

    #[test]
    fn only_rows_that_name_a_site_show_its_icon() {
        let tab = item(SuggestionKind::OpenTab, "https://example.org/a");
        let page = item(SuggestionKind::Page, "https://example.org/b");
        let go_to = Suggestion {
            detail: "https://example.org/".into(),
            ..item(SuggestionKind::Action, "https://example.org/")
        };
        let search = Suggestion {
            detail: "DuckDuckGo".into(),
            ..item(SuggestionKind::Action, "https://duckduckgo.com/?q=example")
        };
        let command = item(SuggestionKind::Command, "");
        assert_eq!(icon_address(&tab), Some("https://example.org/a"));
        assert_eq!(icon_address(&page), Some("https://example.org/b"));
        assert_eq!(icon_address(&go_to), Some("https://example.org/"));
        assert_eq!(icon_address(&search), None);
        assert_eq!(icon_address(&command), None);
        assert!(goes_to_address(&go_to));
        assert!(!goes_to_address(&search));
    }

    #[test]
    fn the_highlight_stops_at_both_ends() {
        assert_eq!(moved_selection(0, -1, 4), 0);
        assert_eq!(moved_selection(0, 1, 4), 1);
        assert_eq!(moved_selection(3, 1, 4), 3);
        assert_eq!(moved_selection(2, -1, 4), 1);
        assert_eq!(moved_selection(0, 1, 0), 0);
    }

    #[test]
    fn rows_keep_their_key_labels_when_arranged() {
        let action = Suggestion {
            keys: Some(RETURN_KEY.into()),
            ..item(SuggestionKind::Action, "search")
        };
        let command = Suggestion {
            keys: Some("⌘T".into()),
            ..item(SuggestionKind::Command, "")
        };
        let list = arrange(Some(action), Vec::new(), Vec::new(), vec![command]);
        let keys: Vec<Option<&str>> = list.iter().map(|item| item.keys.as_deref()).collect();
        assert_eq!(keys, [Some("↩"), Some("⌘T")]);
    }

    #[test]
    fn open_pages_appear_once_and_groups_are_capped() {
        let tabs = (0..5)
            .map(|n| item(SuggestionKind::OpenTab, &format!("t{n}")))
            .collect();
        let pages = (0..20)
            .map(|n| item(SuggestionKind::Page, &format!("t{n}")))
            .collect();
        let commands = (0..5).map(|_| item(SuggestionKind::Command, "")).collect();
        let list = arrange(
            Some(item(SuggestionKind::Action, "x")),
            tabs,
            pages,
            commands,
        );
        assert_eq!(list.len(), MAXIMUM_ROWS);
        let pages: Vec<&str> = list
            .iter()
            .filter(|item| item.kind == SuggestionKind::Page)
            .map(|item| item.url.as_str())
            .collect();
        assert_eq!(pages, ["t3", "t4", "t5"]);
        let commands = list
            .iter()
            .filter(|item| item.kind == SuggestionKind::Command)
            .count();
        assert_eq!(commands, MAXIMUM_COMMANDS);
    }
}
