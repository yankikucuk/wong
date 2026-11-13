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
