//! The rules for moving a tab out of its window (decision 57, ADR 0036
//! "Moving tabs between windows"): which tabs may leave, which window may
//! take them, whether the page itself moves or only its address, and
//! where a dropped tab lands.
//!
//! The window controller (`browser_window::tab_moving`) asks these rules
//! and then moves the web view; nothing here knows about views. Pure
//! and tested.

/// What kind of window a tab is in or would go to, as far as its data is
/// concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowKind {
    /// A standard window. All of them share the standard data and each
    /// container's.
    Standard,
    /// A private window. `store` tells its data store from every other
    /// private window's: only windows with the same number share
    /// cookies, and those are a private window and the windows opened
    /// from it by moving a tab out.
    Private { store: usize },
}

/// What matters about the tab that would move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovingTab {
    /// Pinned tabs and Essentials belong to their window: a pin is a
    /// place in that window's grid, and an Essential is shared by its
    /// workspaces.
    pub is_pinned: bool,
    /// How many tabs the window holds in all its workspaces together.
    pub tabs_in_window: usize,
}

/// Why a tab stays where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Pinned tabs and Essentials do not leave their window.
    Pinned,
    /// The window's only tab in a new window would be the same window
    /// again.
    OnlyTab,
    /// A standard tab never enters a private window, a private tab never
    /// a standard one or another private store's window.
    OtherKindOfWindow,
}

/// Whether `tab` may move into a new window of its own. The new window
/// is made for the tab, so it is always of the tab's kind.
pub fn may_move_to_new_window(tab: MovingTab) -> Result<(), Refusal> {
    if tab.is_pinned {
        Err(Refusal::Pinned)
    } else if tab.tabs_in_window <= 1 {
        Err(Refusal::OnlyTab)
    } else {
        Ok(())
    }
}

/// Whether `tab`, in a window of kind `from`, may move into an open
/// window of kind `to`. The window's only tab may: its window then
/// closes, as when its last tab is closed.
pub fn may_move_to_window(tab: MovingTab, from: WindowKind, to: WindowKind) -> Result<(), Refusal> {
    if tab.is_pinned {
        Err(Refusal::Pinned)
    } else if from != to {
        Err(Refusal::OtherKindOfWindow)
    } else {
        Ok(())
    }
}

/// What the tab shows, as far as moving it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovingPage {
    /// A loaded page of a website or a local file.
    Loaded,
    /// A sleeping tab: there is no page, only the address it wakes to.
    Asleep,
    /// One of wong's own pages or a page wong generated in the tab (the
    /// new tab page, the reader, an explanation): what it shows is kept
    /// by the window it is in.
    OwnPage,
}

/// What travels to the other window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carry {
    /// The web view itself: the page stays as it is, with its history,
    /// what was typed into it and what it plays. Nothing reloads.
    Page,
    /// Only the address: it is opened in the other window and the
    /// original tab is closed.
    Address,
}

/// Whether the page itself can move. It can when it is a loaded page
/// and the tab's data store is the one the target would give a new tab
/// (`same_data_store`): a web view cannot change its store, and a tab
/// that kept another container's cookies in a workspace of a different
/// container would break what containers promise.
pub fn carry(page: MovingPage, same_data_store: bool) -> Carry {
    if page == MovingPage::Loaded && same_data_store {
        Carry::Page
    } else {
        Carry::Address
    }
}

/// Where a tab dropped on another window's tab list lands: at the place
/// it was dropped (`dropped_before`, counted in tabs from the start of
/// the list), but never among the pinned tabs, which stay together at
/// the front. Without a place (dropped elsewhere on the window, or moved
/// by a menu command) it goes to the end.
pub fn landing_index(
    dropped_before: Option<usize>,
    pinned_count: usize,
    tab_count: usize,
) -> usize {
    let pinned_count = pinned_count.min(tab_count);
    dropped_before
        .unwrap_or(tab_count)
        .clamp(pinned_count, tab_count)
}

/// What is under the pointer when a dragged tab is let go outside its
/// own window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropSpot {
    /// Another browser window of wong.
    BrowserWindow(WindowKind),
    /// Another window of wong that holds no tabs (Settings, a dialog).
    OtherWongWindow,
    /// The desktop or another app's window.
    Outside,
}

/// What a drop outside the tab's own window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropOutcome {
    /// The tab moves into the browser window under the pointer.
    MoveToWindow,
    /// The tab gets a new window of its own kind where it was dropped.
    NewWindow,
    /// Nothing moves; the tab stays where it was.
    Stay(Refusal),
    /// Dropped on a window that takes no tabs: nothing happens.
    Ignored,
}

/// Decides a drop of `tab`, dragged out of a window of kind `from`.
pub fn drop_outcome(tab: MovingTab, from: WindowKind, spot: DropSpot) -> DropOutcome {
    match spot {
        DropSpot::BrowserWindow(to) => match may_move_to_window(tab, from, to) {
            Ok(()) => DropOutcome::MoveToWindow,
            Err(refusal) => DropOutcome::Stay(refusal),
        },
        DropSpot::OtherWongWindow => DropOutcome::Ignored,
        DropSpot::Outside => match may_move_to_new_window(tab) {
            Ok(()) => DropOutcome::NewWindow,
            Err(refusal) => DropOutcome::Stay(refusal),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAB: MovingTab = MovingTab {
        is_pinned: false,
        tabs_in_window: 3,
    };
    const PINNED: MovingTab = MovingTab {
        is_pinned: true,
        tabs_in_window: 3,
    };
    const ONLY: MovingTab = MovingTab {
        is_pinned: false,
        tabs_in_window: 1,
    };
    const PRIVATE_A: WindowKind = WindowKind::Private { store: 1 };
    const PRIVATE_B: WindowKind = WindowKind::Private { store: 2 };

    #[test]
    fn a_tab_gets_a_new_window_unless_pinned_or_alone() {
        assert_eq!(may_move_to_new_window(TAB), Ok(()));
        assert_eq!(may_move_to_new_window(PINNED), Err(Refusal::Pinned));
        assert_eq!(may_move_to_new_window(ONLY), Err(Refusal::OnlyTab));
    }

    #[test]
    fn standard_and_private_never_mix() {
        use WindowKind::Standard;
        assert_eq!(may_move_to_window(TAB, Standard, Standard), Ok(()));
        assert_eq!(
            may_move_to_window(TAB, Standard, PRIVATE_A),
            Err(Refusal::OtherKindOfWindow)
        );
        assert_eq!(
            may_move_to_window(TAB, PRIVATE_A, Standard),
            Err(Refusal::OtherKindOfWindow)
        );
    }

    #[test]
    fn a_private_tab_only_enters_a_window_of_its_own_store() {
        assert_eq!(may_move_to_window(TAB, PRIVATE_A, PRIVATE_A), Ok(()));
        assert_eq!(
            may_move_to_window(TAB, PRIVATE_A, PRIVATE_B),
            Err(Refusal::OtherKindOfWindow)
        );
    }

    #[test]
    fn pinned_tabs_stay_and_a_lone_tab_may_join_another_window() {
        use WindowKind::Standard;
        assert_eq!(
            may_move_to_window(PINNED, Standard, Standard),
            Err(Refusal::Pinned)
        );
        assert_eq!(may_move_to_window(ONLY, Standard, Standard), Ok(()));
    }

    #[test]
    fn the_page_moves_only_when_loaded_and_in_the_same_store() {
        assert_eq!(carry(MovingPage::Loaded, true), Carry::Page);
        assert_eq!(carry(MovingPage::Loaded, false), Carry::Address);
        // A sleeping tab is never woken just to be moved.
        assert_eq!(carry(MovingPage::Asleep, true), Carry::Address);
        assert_eq!(carry(MovingPage::OwnPage, true), Carry::Address);
    }

    #[test]
    fn a_dropped_tab_lands_where_dropped_but_after_the_pinned_tabs() {
        // Five tabs, two of them pinned.
        assert_eq!(landing_index(Some(3), 2, 5), 3);
        assert_eq!(landing_index(Some(5), 2, 5), 5);
        assert_eq!(landing_index(Some(0), 2, 5), 2, "not among the pinned");
        assert_eq!(landing_index(Some(1), 2, 5), 2);
        assert_eq!(landing_index(Some(9), 2, 5), 5, "not past the end");
        assert_eq!(landing_index(None, 2, 5), 5, "no place: at the end");
        assert_eq!(landing_index(None, 0, 0), 0);
        assert_eq!(landing_index(Some(0), 4, 1), 1);
    }

    #[test]
    fn drops_outside_the_window_are_decided_by_what_is_under_them() {
        use WindowKind::Standard;
        assert_eq!(
            drop_outcome(TAB, Standard, DropSpot::Outside),
            DropOutcome::NewWindow
        );
        assert_eq!(
            drop_outcome(TAB, PRIVATE_A, DropSpot::Outside),
            DropOutcome::NewWindow
        );
        assert_eq!(
            drop_outcome(TAB, Standard, DropSpot::BrowserWindow(Standard)),
            DropOutcome::MoveToWindow
        );
        assert_eq!(
            drop_outcome(TAB, Standard, DropSpot::BrowserWindow(PRIVATE_A)),
            DropOutcome::Stay(Refusal::OtherKindOfWindow)
        );
        assert_eq!(
            drop_outcome(TAB, PRIVATE_B, DropSpot::BrowserWindow(PRIVATE_A)),
            DropOutcome::Stay(Refusal::OtherKindOfWindow)
        );
        assert_eq!(
            drop_outcome(TAB, Standard, DropSpot::OtherWongWindow),
            DropOutcome::Ignored
        );
        assert_eq!(
            drop_outcome(PINNED, Standard, DropSpot::Outside),
            DropOutcome::Stay(Refusal::Pinned)
        );
        assert_eq!(
            drop_outcome(ONLY, Standard, DropSpot::Outside),
            DropOutcome::Stay(Refusal::OnlyTab)
        );
        assert_eq!(
            drop_outcome(ONLY, Standard, DropSpot::BrowserWindow(Standard)),
            DropOutcome::MoveToWindow
        );
    }
}
