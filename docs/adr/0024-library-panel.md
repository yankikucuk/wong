# 0024: Library panel

Date: 2026-11-13
Status: accepted (project decision 42)

Zen's Library, picked by the owner: downloads, history and bookmarks in a
panel over the sidebar instead of a page or a window.

- **Over the sidebar, not beside it.** A glass view fills the sidebar's
  root and sits above the tab list, so the page keeps its size and the
  tabs come back unchanged when it closes. It is offered in the sidebar
  layout only; the top layout keeps the History and Bookmarks menus and
  the internal pages.
- **Sections.** A segmented control switches between Downloads (newest
  first, progress or state; finished pictures show a preview read from the
  saved file, Zen's media preview; clicking a finished download shows it
  in Finder), History (60 recent visits, or matches of the search field)
  and Bookmarks (the tree, folders as headings). Pages open in a new tab.
- **Fresh data.** The list is rebuilt when the panel opens, the section or
  search changes, and whenever downloads change (the existing downloads
  change handler now also refreshes the panel).
- View > Show Library has ⌥⌘L, Safari's shortcut for its downloads list,
  and shows a check mark while open.

## Later changes (2026-11-20)

- The library is no longer a glass view over the sidebar. Since ADR 0034
  it is a mode of the sidebar: the header and footer stay, and the
  library takes the place of the address field and the tab list, on a
  transient surface since ADR 0042 (`browser_window/library_panel.rs`).
