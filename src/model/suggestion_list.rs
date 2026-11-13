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
    pub title: String,
    pub is_bookmark: bool,
    /// A menu command to run instead of a page to open.
    pub command: Option<String>,
    /// Shown at the row's end: the site, "Switch to Tab", the search
    /// engine, or a command's menu and shortcut.
    pub detail: String,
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
