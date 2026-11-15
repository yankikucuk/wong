# 0035: Fixes from the code audit

Date: 2026-11-15
Status: accepted

A read-only review of the code (thirty findings, F01 to F30, ranked by
what they cost the owner) was followed by this round, which checked each
finding against the code as it is now and fixed what was real. This note
records what was found, what was changed and why, and what could not be
seen in the running app.

## How the round worked

- **Verify first.** Each finding was read again in the current code. Where
  the logic is pure, a unit test that shows the fault was written and seen
  to fail before the fix (the import panic, the title and the capitals in
  suggestions, the blocked page, and others below).
- **Move logic to where it can be tested.** Rules that lived inside window
  code moved into `src/model` or into service functions that take their
  inputs as arguments: which workspace follows an emptied one
  (`Workspaces::next_with_tabs`), closing many tabs (`TabList::close_many`),
  which windows a launch opens (`session::windows_at_launch`), settling
  titles (`model::pending_titles`), text folding (`model::text_folding`),
  the live folder bookkeeping (`live_folder_fetch::FetchBook`), the marks
  of generated pages (`page_overrides`), download lists and names.
- **No launch.** The app could not be started during the round. What
  depends on AppKit or WebKit was checked by reading. Five things that
  hinge on WebKit's behaviour were also run against the system WebKit in
  small scripts with a web view that has no window: the compiled filter
  lists, the history page, the zap picker, the navigation object of
  `loadHTMLString`, and a web content process ended on purpose. They are
  marked (W) below. The scripts are not part of the repository.

## Data loss and crashes

- **F01, bookmark import panic.** `decode_entities` took a slice of ten
  bytes after an `&` and searched it for `;`. The slice could end inside a
  character, which panics: `Bahçe &amp; Çiçekçilik` ended the app in the
  middle of an import. The ten bytes are now searched byte by byte.
- **F02, closing a workspace's last tab discarded the window's other
  workspaces.** The tab list knows only the shown workspace, and an empty
  list closed the window. Now the window shows the next workspace (in the
  workspaces' order, wrapping around) that still has tabs and closes only
  when none has. Three more ways of losing the same tabs were closed with
  it: a window that shows only a new tab page is saved with its other
  workspaces (the session used to drop it whole); a window that closes
  hands the tabs of all its workspaces to Reopen Closed Tab; and the
  window closed last is the saved session while no other window has
  anything to save, so closing the last window and then quitting brings
  it back. A window that closes because its last tab was closed clears
  that fallback: it was emptied on purpose.
- **F03, an unreadable session file was deleted by the next autosave.**
  A file that is there but cannot be read or parsed is renamed to
  `session.json.unreadable-<seconds since 1970>` before wong writes
  anything. The temporary file is also synced before it is renamed, so a
  power loss cannot leave the name pointing at an empty file.
- **F04, 100 tabs per window and no local file tabs.** The limit dated
  from when restored tabs loaded at once. Restored tabs sleep now, so it
  only guards against a damaged file: 2,000 per workspace
  (`MAXIMUM_TABS_PER_WORKSPACE`), far above use and far below what would
  stall a launch. `file://` addresses are restored.

## Wrong behaviour

- **F25, plain block filters blocked the page itself (W).** An Adblock
  Plus filter without a type covers what pages load, not the page or a
  pop-up; a WebKit trigger without `resource-type` covers everything. The
  network list now has this order: ordinary blocks, ordinary exceptions,
  two rules that lift everything above for main-frame documents and for
  pop-ups, blocks that name `$document` or `$popup` (converted now, 571
  and about 2,900 filters), exceptions that name `$popup`, sites where
  blocking is off. This keeps frames blocked (a list of resource types
  without `document` would have let advert frames through) and adds two
  rules instead of doubling 87,000. The converter version is 2, so the
  lists compile again once. Checked with the bundled lists: a plain path
  filter loads as a page and is blocked as a script and as a frame, and a
  `$document` filter fails with WebKit's error 104; the old form of the
  rule blocked the page.
- **F05.** The blocking rules of a tab are switched only when the
  navigation loads in that tab. A failed navigation gives the shown page
  its rules back. A content controller remembers which lists it has (an
  associated object, so the note cannot outlive the controller) and is
  left alone when that is what is wanted.
- **F06, F14, tab sound.** Sound reports and the mute answer reach tabs
  of workspaces that are not shown. A frame that plays re-checks itself
  every two seconds, says goodbye when its document goes, and is asked
  once a minute whether it still plays; a frame that no longer answers is
  forgotten. At most 64 frames are remembered per tab.
- **F26 to F28, downloads.** Cancelling marks the download as ended at
  once. Each private window has its own list, which ends with the window;
  a transfer that is still running finishes unlisted, because stopping it
  would lose the file without a word. Destinations of running downloads
  count as taken, and names are shortened to 200 bytes with the extension
  kept.
- **F11, suggestions.** The title is the latest visit's, and text is
  matched on folded text in memory (see Performance).
- **F12, cold launch from a link.** Launch set-up runs in
  `applicationWillFinishLaunching:`. With protection off, held pages are
  released. No empty window opens next to the link's window, which stays
  in front of a restored session.
- **F18, generated pages (W).** The reader and error marks are tied to
  the navigation `loadHTMLString` returns.
- **F19.** A closed tab's key leaves the multi-selection.
- **F20, live folders.** Entries stay while they are fetched again; times
  are wall-clock; a failed fetch is retried after a minute; answers for
  removed or changed folders are dropped.
- **F22, history page (W).** Read 200 visits at a time, continued on
  scroll; a deleted row is removed in place; the day difference is
  rounded.
- **F23, site icons.** "No answer" is told apart from "no icon"; after
  website data is cleared, the icons still shown are written again.
- **F29, zap selectors (W).** The walk goes up to `<body>` and the
  selector is checked to find exactly the picked element.
- **New: a page whose web content process ended (W).** The navigation
  delegate had no `webViewWebContentProcessDidTerminate:`. The tab now
  shows the error page with "This page stopped working" and a Reload
  button (English and Turkish). wong never loads the page again by
  itself, and when the process of one of its own error pages ends it
  shows nothing more: both would loop on a page that brings its process
  down every time.

## Performance and memory

- **F07 to F09.** The sleep rule also runs over open tabs of workspaces
  that are not shown. A restored workspace opens asleep, like a restored
  window. Clear, Close Other Tabs, Close N Tabs and Close Tabs in Folder
  take their tabs out together and refresh once; no tab is woken to be
  closed.
- **F10, F11, library reads.** The bookmark tree is read with one query
  and kept until a bookmark changes. The visited pages (one summary per
  address) are read once and kept until a visit changes; suggestions are
  matched against them in memory, which also ends the per-key query of
  the older known issue. A summary table in the database was considered
  and left out: it has to be kept in step on every write path, and the
  in-memory copy is dropped by the same few functions that write.
  Recent visits walk the time index and stop at the limit. The History
  and Bookmarks menus are rebuilt only after the library changed.
- **F13.** An icon that declares more than 512 pixels a side is not
  decoded; the window keeps a copy of at most 64 pixels; the page-side
  script stops reading past the size limit.
- **F15.** One read of the workspace list per refresh; bookmark rows and
  the workspace header and marks are rebuilt only when a fingerprint of
  what they show (and of language, density, appearance, layout and icon
  rail) changed; the shield and the sidebar controls are refreshed once.
  The tab rows are still rebuilt on every refresh, see "Left".
- **F17.** A title is written to the history once it has stayed the same
  for a second. A background tab's title change refreshes the list after
  0.3 seconds.
- **F21.** Bookmark moves and deletes are transactions; an insert takes
  its position from the index.

## F24, smaller items

Done: the password mark is cleared at commit; history retention is applied
daily; only reopenable addresses are remembered as closed tabs; the
bookmarks page resets its drag state; `NSNotFound` for a tab in no
window; extensions hear of a closing window's tabs first and with "window
is closing"; the "preparing" flag is cleared when the rule store is
missing; link hints show one set of labels; the icon folder is tidied
once at quit.

## Left

Listed in `docs/KNOWN-ISSUES.md` with the reasons: F16 (toolbar replaced
when the address bar closes with tabs on top) and F30 (JSON viewer) are
in files another piece of work was changing; stale tab indices in menus,
`alert()` in a loop, the drop position on the bookmarks page, the
doubled set-up of sleeping tabs, the extensions' launch refresh, the
GitHub sign-in timers and "addresses at launch replace the session" from
F24 need a decision or a larger change. Rebuilding only the tab rows that
changed (the rest of F15 and F17, and the older known issue) was not
attempted without seeing the window.

No finding turned out not to be a fault. For F26 it is still not known
whether WebKit calls a delegate method after a cancel; the fix does not
depend on it. For a web content process that ends, a web view without a
window and without the delegate method was seen to stay empty, with no
address left: the page did not come back by itself.

## Not seen in the running app

Everything in this round. The list of what to try by hand is in
`docs/KNOWN-ISSUES.md` under "From the code audit of 2026-11-15".
