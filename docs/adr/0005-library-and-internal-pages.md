# 0005: History, bookmarks and wong:// pages

Date: 2026-11-13
Status: accepted

## Context

v1 includes bookmarks (with folders) and history (project decision 8). Both
are personal data, so they must stay on this Mac, private windows must
never write to them, and websites must not be able to read or change them.

## Decision

- **Storage:** one SQLite database,
  `~/Library/Application Support/wong/library.sqlite3`, through `rusqlite`
  and the system SQLite. Schema changes are numbered migrations tracked with
  `PRAGMA user_version` (`src/services/library/mod.rs`).
- **History:** a row per finished page load in standard windows (http and
  https only). Reloads within a minute update the last row instead of
  adding one. History older than 30 days is removed at launch (project
  decision 16). Private windows and `wong://` pages are never recorded.
- **Bookmarks:** a tree of folders and bookmarks with dense positions.
- **Menus:** History and Bookmarks menus list recent pages and the bookmark
  tree, rebuilt each time they open (`src/app/library_menus.rs`).
- **Suggestions:** typing in the address field lists matching bookmarks
  and history in a glass panel under the field (`library/suggestions.rs`
  ranks them: address prefix, then bookmark, then visit count and
  recency). The panel never takes keyboard focus; the field forwards
  ↑ ↓ Enter Esc to it.
- **Sidebar:** the sidebar layout lists top-level bookmarks under the tabs.
  Changes from the bookmarks page or the Add Bookmark sheet refresh every
  window.
- **Pages:** `wong://history` and `wong://bookmarks` are HTML pages compiled
  into the binary and served by a `WKURLSchemeHandler`. Searching, renaming,
  moving and deleting happen there. Each page reads and changes data through
  `api/` routes on its own origin.

## Security

- `api/` routes answer only when the request's main document is a
  `wong://` page; a website's `fetch` gets nothing and changes nothing.
- Websites cannot navigate to `wong://`: the window controller allows it
  only for loads wong starts itself (address field, menus), back/forward,
  reload, or links from another internal page.
- Internal pages send a strict Content-Security-Policy (own scripts and
  styles only) and draw letter badges instead of fetching favicons, so
  opening History contacts no website.

Verified on 2026-11-13 with a local test page that tried all three (read,
change, navigate); each was refused.

## Consequences

- Rendering the pages with web technology keeps them quick to build and
  style; the rest of the interface stays native AppKit.
- Clearing history removes history rows only; cookies and site data are a
  separate setting (planned with the settings window).

## Later changes

- History retention is a setting (decision 23, default 30 days); expired
  visits go at launch, once a day and when the setting changes.
- History > Clear History… asks for a period and the kinds of data,
  cookies and site data among them (ADR 0010, `services/browsing_data.rs`).
- The pages show a site's icon where wong keeps one for a bookmark or a
  saved tab, read from disk through `api/icon` (ADR 0034, step S5); a
  letter badge stands in otherwise. Opening History still contacts no
  website.
- `wong://start` (the new tab page) and `wong://source` (page source,
  decision 57) are served the same way.
