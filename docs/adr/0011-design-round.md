# 0011: Design round inspired by Zen Browser

Date: 2026-11-13
Status: accepted (project decision 36)

The owner asked for a plainer, more useful look and pointed at Zen Browser
(zen-browser.app). Zen is a Firefox fork under MPL-2.0; wong takes ideas and
measurements from its design and source, never its code or assets. The
owner chose every item below.

## The window

- **Card view.** Pages sit on a card with rounded corners (10 pt) and a soft
  shadow, inset 8 pt from the window edges, over the sidebar material that
  fills the whole window. The sidebar is transparent, so sidebar and margins
  read as one surface (`page_card.rs`, `window_layout.rs`).
- **No split view controller.** `NSSplitViewController` keeps its content
  pane below the title bar even without a toolbar, and gives the sidebar a
  separate material, so the card could not reach the top of the window.
  `window_layout.rs` places background, sidebar, card and a resize handle
  with plain constraints; the sidebar width (240–400 pt) is dragged on its
  right edge and remembered.
- **Sidebar is the default layout.** Top tabs stay available in the View
  menu and in Settings, with the toolbar as before (and the card under it).

## Single toolbar (sidebar layout)

The window has no toolbar. Back, forward, reload, reader and the shield sit
in the sidebar's top row beside the window buttons; the address field fills
the row below; downloads and extension buttons sit at the bottom next to
New Tab (`sidebar_controls.rs`). The shield and downloads buttons open the
same menus as their toolbar items (`toolbar::protection_look`,
`toolbar::downloads_menu`). The address field moves between the toolbar
and the sidebar when the layout changes.

## Compact mode

View > Show or Hide Sidebar (⇧⌘L) in the sidebar layout hides the sidebar
and the window buttons; the card fills the window. Moving the pointer to
the left edge slides the sidebar in over the card (0.2 s); leaving it
slides it out, unless the address field is being edited. Esc in the field
gives the page the focus. The menu item uses its own selector
(`toggleCompactSidebar:`) because NSWindow answers the standard
`toggleSidebar:` itself and the window delegate would never see it.

## Floating address bar

⌘L and new tabs move the address field into a glass panel centred a
little above the middle of the page (`address_palette.rs`); it returns when
editing ends. Moving the one field, instead of showing a second one, keeps
typing, suggestions (which follow the field), Enter and Esc on the existing
code paths. End of editing is decided one run-loop pass later, because
focusing the field again (⌘L while typing) ends and restarts editing.
Clicking the field edits it in place.

## Tabs

- **Slim rows.** The selected tab is a filled surface, others light up
  under the pointer, and the close button shows only on the selected and
  the hovered tab (it keeps its place, so titles do not move).
- **Pinned tabs as tiles.** In the sidebar, pinned tabs are tiles, four to a
  row, above the tab list (Zen's "Essentials"). Dragging works out its
  target from each row's own tab index, so the list after the grid and each
  grid row reorder correctly.
- **Site icons.** WebKit loads no icons by itself, so showing them takes one
  request. When a page finishes loading, wong asks it (in WebKit's client
  content world, out of reach of the page's scripts) which icons it
  declares, picks one on the same site (vector first, then the size closest
  to 32 px) or `/favicon.ico`, and loads that file inside the page's own web
  view without cookies and refusing redirects. So the request goes only to
  the site already open, through the same content blocking and data store
  (a private window's stays private). Icons are kept per window in memory,
  never on disk (`site_icons.rs`). The owner chose this after Friday
  corrected an earlier claim that no request was needed.

## Not done in this round

Workspaces, split view and Glance were approved to start after the design
work; their order is decided with the owner.

## Later changes

- The downloads button opens the downloads panel since ADR 0034
  (step S6); `toolbar::downloads_menu` is gone.
- **2026-11-20.** The sidebar can be dragged between 180 and 420 points
  wide (`window_layout::SIDEBAR_MINIMUM_WIDTH` / `SIDEBAR_MAXIMUM_WIDTH`,
  248 by default). The shield is inside the address field (ADR 0029),
  not in the sidebar's top row. The sidebar's footer has the library and
  extension buttons at its leading end, the workspace switcher in the
  middle and downloads at the trailing end (`sidebar_controls.rs`); New
  Tab is the last row of the tab list (`tab_views/sidebar.rs`).
- **Site icons are kept on disk** since ADR 0034 (step S5): icons of
  bookmarked sites and saved tabs are cached in
  `~/Library/Application Support/wong/site-icons/`
  (`services/site_icon_store.rs`, `model::site_icon_cache`), pruned when
  no bookmark or tab uses the site, and removed with the site's data.
