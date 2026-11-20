# 0029: Calmer interface

Date: 2026-11-13
Status: accepted (project decision 43)

After a design survey (Apple's Human Interface Guidelines and Liquid Glass
sessions, Safari 26's compact layout, Arc, Zen, Brave's Focus Mode) the
owner chose nine changes to make wong plainer and more modern. Each is
recorded here as it lands.

Common threads from the survey: content first, with as little chrome as
possible over the page (Arc); related toolbar controls grouped on one
piece of glass, glass used sparingly and never on non-interactive items,
corners concentric with the window (Apple); hidden chrome must come back
only when asked, not when the pointer brushes an edge (the most common
complaint about Zen's compact mode).

## 1. Address field shows the site

`address_field.rs`: an `NSTextField` subclass keeps the page's full
address and shows only its host without "www." (`display_form` in
`address_input.rs`, tested), centred, while the field is not being edited.
Focusing it (click or ⌘L) shows the full address, left-aligned and
selected; leaving it shows the site again. Two traps found while testing:
a new window already has the field focused, so ⌘L swaps the editor's text
when it still holds the short form; and `selectText:` ends editing and
starts it again at once, so shortening waits for the next run loop pass
and only happens if nothing is editing then.

## 2. Fewer, grouped controls

- Back, forward and reload sit on one capsule of glass in the sidebar
  (`sidebar_controls::glass_group`); in the top layout AppKit already
  groups adjacent toolbar items on glass.
- The reader button shows only when the page reads like an article
  (`reader_detection.rs`): after each load, a script in WebKit's client
  world scores visible paragraphs, `<pre>` blocks and articles over 140
  characters the way Mozilla's `isProbablyReaderable` does (threshold 20),
  skipping comment, footer, sidebar and navigation blocks. While the
  reader view is open the button stays. example.com counts as readable
  (its five long paragraphs pass the threshold); DuckDuckGo's home page
  does not.
- The shield moved into the address field as a borderless badge at its
  trailing edge, with the same menu; it hides while the field is edited.
  The toolbar's separate shield item and the sidebar's shield button are
  gone.

## 3. Sidebar hierarchy

- `sidebar_metrics.rs` holds the sidebar's sizes on a 4/8 point grid (tab
  rows 32, pinned rows and live folder rows 24, folder headers 28, indent
  16, section gap 8) and its three type sizes (13 titles, 12 entries, 11
  headings); the tab list, folders and live folders take theirs from it.
- Live folders read as a side section: their headers are 11 point
  semibold in the secondary colour, their entries 12 point, and a hairline
  with a section gap separates them from the tabs. New live folders start
  closed (existing ones keep their state).
- Tab folder headers are 13 point semibold, as large as tab titles: a
  folder holds tabs, so it reads with them.

## 4. One-line footer

The footer had two lines (workspaces above, New Tab and downloads below).
New Tab is now the last row of the tab list, as in Zen and Arc, with its
symbol in line with the tabs' icons, and the footer is a single line:
downloads and extension buttons on the left, the workspace switcher
(with its "+") in the middle. One "+" per place: new tab in the list, new
workspace in the footer.

## 5. Calm new tab page

- Recently visited shows each site once (`one_per_site` in
  `internal_pages/routes.rs`, tested), named by its host.
- Tiles are neutral: the same surface, hairline and grey letter for every
  site instead of a colour each. The page still contacts no website, so
  letters stay in place of site icons.
- A wide search field at the top looks like a field and is a link to
  `wong://action/focus-address`, which only wong's own pages may use; the
  window cancels that navigation and focuses the real address field. The
  field sits where the floating address bar opens (120 points above the
  window's middle), so a click seems to wake it in place.
- The shield badge shows only on web pages; the new tab page has none.

## 6. Page card polish

- Concentric corners: the card's radius is the window's corner radius
  (16 points on macOS 26 and 27, measured from captures, since AppKit does
  not publish it) minus the card's 8 point inset, with continuous curves;
  the floating sidebar panel uses the same radius.
- A fainter, wider shadow (opacity 0.12, radius 10) lifts the card without
  a dark edge.
- Scroll edge: once the page leaves its top, a 12 point shade fades down
  from the card's top edge, as Apple's scroll edge effect does. WKWebView
  on macOS does not expose its scroll view, so a script in wong's own
  content world posts only the change between "at the top" and
  "scrolled" (`page_scroll.rs`); a new page starts at the top. Pages that
  scroll an inner element instead of the document keep a plain edge.

## 7. Gentle motion

`motion.rs` holds the durations and the one rule: with the system's
Reduce Motion setting on, nothing animates. The tab list is rebuilt from
the model on every change, so its rows are new views each time; sliding
them from old places would make fresh views fly in from a corner. Rows of
tabs that were not listed at the previous rebuild (a new tab, the tabs of
a folder that opens, the tabs of a workspace switched to) fade in over
0.18 seconds instead, in the sidebar and in the top strip. The compact
sidebar keeps its 0.2 second slide, now also instant under Reduce Motion.
Closing a tab simply removes its row.

## 8. One type scale, the workspace's colour

- The sidebar uses the three sizes in `sidebar_metrics`: 13 point tab
  titles (was 12.5), 12 point bookmarks and live folder entries, 11 point
  semibold headings (workspace name, Bookmarks, live folders).
- `workspace_accent` gives the shown workspace's colour: its theme's
  first colour, else its plain colour. The selected tab is filled with it
  at 24 % (instead of the system's grey), and the Essentials' outline, the
  split view's focus line and the loading line use it. A workspace with
  neither keeps the system's quiet colours.

## 9. Focus mode

View > Focus Mode (⇧⌘F, `focus_mode.rs`) leaves only the page, like
Brave's Focus Mode and Zen's compact mode taken further. In the sidebar
layout it enters compact mode (remembering whether the sidebar was shown)
and hides the window buttons; with tabs on top it hides the toolbar and
the tab strip and makes the title bar transparent. In both, the card loses
its margins and rounding (`WindowLayout::set_focus`) and reaches the
window's top.

The sidebar does not jump out when the pointer brushes the left edge,
the complaint most often made about Zen's compact mode: in focus mode it
comes only after the pointer rests at the edge for 0.6 seconds (moving
away cancels it), or with ⇧⌘L, which brings it over the page. ⇧⌘F again
restores the previous state. Compact mode outside focus mode keeps its
immediate reveal.

## Follow-ups (owner's review, same day)

- **Navigation row on the window buttons' line.** The row was placed with
  fixed numbers and sat a point or two high, touching the top edge. It is
  now centred on the zoom button's centre line and starts a fixed 12
  points right of it, both measured from the real buttons
  (`align_navigation_row`) whenever the layout is applied or the floating
  sidebar comes in.
- **Reader threshold.** example.com passed Mozilla's score of 20 and
  offered an empty reader view; wong asks for 30. Wikipedia and blog posts
  still pass.
- **Inner scrolling.** The scroll edge also follows a large inner element
  that scrolls (web apps), seen through a capturing scroll listener.
- **Window corner radius** stays a measured constant: AppKit offers no
  public way to read it.

## Tab strip from two tabs (decision 45)

With tabs on top, the strip shows only once the window has two tabs, as
Safari does; a single page needs no tab, and the page moves up into the
freed space. Closing back to one tab hides it again
(`refresh_tab_strip_visibility`, which focus mode uses too).

## New tab page, second pass (decision 45)

- **Favourites** (top-level bookmarks, up to twelve, six to a row) are
  64 point tiles with 18 point corners, each in a quiet tone of its own
  (hue from the site's name, low saturation, light and dark variants),
  lifting slightly under the pointer. The letter comes from the bookmark's
  name; the label is the name when short, else the site without "www."
  or a short language prefix (en.wikipedia.org reads wikipedia.org).
- **Recently visited** sites are small chips under the favourites,
  clearly secondary.
- **Empty page:** a short card, "Make this page yours", saying that
  bookmarks (⌘D) appear here, with Import Bookmarks… (a
  `wong://action/import-bookmarks` link only wong's pages may use; the
  window opens the import and reloads the page).
- **Private window:** a card with a lock saying pages are not added to
  history and their cookies and site data are forgotten when the window
  closes; favourites only, under a faint violet glow instead of the
  accent's.
- A faint glow of the accent colour at the top; transitions off under
  Reduce Motion. Checked in a throwaway profile (HOME in the scratchpad)
  so the owner's own library was not touched.

## Later changes

- Nothing is glass since ADR 0034 (Quiet Graphite):
  `sidebar_controls::glass_group` is gone, and back, forward and reload
  sit in the sidebar's header row (`sidebar_controls`).
- **Sizes and colours (2026-11-20).** The row heights, the page card's
  shadow and the use of the workspace colour above were changed again by
  ADR 0032, ADR 0034 and ADR 0040. Current values: tab rows 34 points
  (28 in Compact), pinned tab rows 32 (26), live folder rows 28, folder
  headers as tall as a tab row (`browser_window/sidebar_metrics.rs`);
  the page card's shadow is 0.08 and drawn in light appearance only,
  dark relies on its hairline (`page_card.rs`); the selected tab row is
  the neutral selected-row colour with a hairline, not the workspace
  colour (`tab_views/pill.rs`); a workspace without a colour or theme
  uses the window's accent token (`window_refresh.rs`). The footer has
  the library and extension buttons at its leading end and downloads at
  its trailing end (`sidebar_controls.rs`). The new tab page shows six
  favourites in one row since ADR 0041.
