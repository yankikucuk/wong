# 0013: Split view

Date: 2026-11-13
Status: accepted (project decision 37)

Up to four tabs side by side on the page card, like Zen's split view. The
owner asked for it second of the three bigger features; the details are
Friday's defaults, reported to the owner.

- **One group per window.** A tab's menu offers Open in Split View (not on
  the selected tab, not when the group is full); it joins the selected tab,
  or the selected tab's group. Two or three panes sit in a row, four in a
  2×2 grid, with a small gap through which the window background shows
  (`browser_window/split_view.rs`).
- **The selected tab is the focused pane.** It is outlined in the accent
  colour, and the address field, reader, shield and menus act on it.
  Clicking in another pane selects its tab: a local event monitor sees the
  click (and passes it on unchanged), because WebKit does not report which
  web view took the focus.
- **Showing.** Selecting any member shows the whole group; selecting a tab
  outside it shows that tab alone. Members look selected in the tab list.
- **Ending.** View > Close Split View, or closing members until one is
  left.
- **Kept and saved (decision 38, added the same day).** Each workspace
  keeps its own group while another is shown, and the group is saved with
  the session as a `split` mark on its tabs, as Zen saves its split views
  (checked in Zen's session code). The first version ended the group on a
  workspace switch and did not save it.
- **Placement.** `show_selected_tab` hands the shown web views to
  `place_web_views`, which re-lays them out only when the set changes, so
  selecting another pane does not reload or move anything.
- **Dragging and selecting (decision 39, added the same day).** Dragging a
  tab from the list over the page tints the page's right half; dropping it
  there opens the tab in the split view, the same as its menu item. While a
  tab is dragged the list's drag loop asks the window whether the point is
  over the page. ⌘-click and ⇧-click select several tabs, like Zen's
  multi-select; their shared menu splits (two to four), closes or moves them
  all. The selection is kept by page key, so it survives list rebuilds, and
  a plain click ends it (`browser_window/tab_selection.rs`).
