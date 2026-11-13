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
- **Ending.** View > Close Split View, closing members until one is left,
  or switching workspace. The group is not saved with the session: a
  restored window opens its tabs one at a time, which is the safer guess
  after a restart.
- **Placement.** `show_selected_tab` hands the shown web views to
  `place_web_views`, which re-lays them out only when the set changes, so
  selecting another pane does not reload or move anything.
