# 0002: Tabs in two layouts

Date: 2026-11-13
Status: accepted

## Context

Tabs can sit on top (classic) or in a vertical sidebar; the user picks one
and can switch at any time (project decision 6).

## Decision

- **One model, two presentations.** A window owns a `TabList` of web views
  (`src/model/tab_list.rs`, pure and unit tested). The top strip and the sidebar
  list are both drawn from it with the same tab "pill" view.
- **One view structure.** Every window uses an `NSSplitViewController`. In
  the sidebar layout it has a sidebar item with the tab list; in the top
  layout that item is removed and a titlebar accessory with the tab strip is
  added under the toolbar. The page area never moves, so switching layouts
  does not reload pages.
- **Rebuild, don't diff.** On every change the pills are recreated. Windows
  rarely hold more than a few dozen tabs and this keeps the code simple.
  Rebuilds triggered from callbacks are deferred to the next run loop pass
  (`schedule_refresh`), so a button is never removed while its own action is
  running and bursts of title changes cause one rebuild.
- **macOS window tabs were not used.** Native `NSWindow` tabbing gives a top
  strip for free but makes each tab a window, which cannot share one sidebar.

## Consequences

- New pages opened by a site (`target="_blank"`, `window.open` after a
  click) become tabs in the same window, using the configuration WebKit
  supplies so they share the window's data store.
- Tab titles and addresses update through key-value observation of the web
  view's `title` and `URL`; observers are removed before a tab is released.

## Later changes

- The `NSSplitViewController` is gone: it kept the page below the title
  bar in the sidebar layout. The window's content view is wong's own
  (`browser_window/window_layout.rs`, ADR 0011), and the page card still
  stays where it is when the layout changes, so pages do not reload.
- A page opened by a site keeps the data store of the configuration
  WebKit supplies, but gets a content controller of its own with the same
  scripts (`make_tab`): blocking rules are switched per site on that
  controller, and a shared one let the pop-up's site turn blocking off in
  its opener (decision 46).
- **2026-11-20: links a page's script opens after a ⌘-click or
  middle-click.** A plain link clicked with ⌘ or the middle button opens
  in a background tab, but many sites answer the click in script
  (`location.href = …`, `window.open(…)`), and WebKit reports that
  navigation without the modifier. The window now remembers the last
  ⌘-click or middle-click on a page (`browser_window/modified_clicks.rs`,
  an AppKit event monitor), and a top-level `GET` navigation or
  `window.open` from that page within one second opens in a background
  tab (`model::modified_click`, tested; used by `navigation.rs` and
  `site_settings_views.rs`).
