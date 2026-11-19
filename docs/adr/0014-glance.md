# 0014: Glance

Date: 2026-11-13
Status: accepted (project decision 37)

Previewing a link over the current page without opening a tab, like Zen's
Glance. The owner asked for it third of the three bigger features; the
details are Friday's defaults, reported to the owner.

- **Trigger: ⌥-click on a link**, as in Zen. Safari uses ⌥-click to download
  a link; following Zen was the owner's direction for this round, and
  downloads remain available from the page's own links and context menu.
  If the trigger should change, `opens_glance` is the one place.
- **Look.** The page dims and the preview sits on a large rounded card with
  a shadow; Close, Open as Tab and Open in Split View sit in a column
  beside it, a capsule of the transient surfaces since decisions 65/3A and
  66 (ADR 0042; a small glass bar before) (`browser_window/glance.rs`).
- **Closing.** A click on the dimmed area, Esc (a local key monitor, since
  the preview's web view has the focus), the Close button, or selecting
  another tab. Closing releases the preview's web view.
- **Keeping.** Open as Tab moves the same web view into the tab list right
  after the current tab, so the page, its scroll position and its history
  are kept; Open in Split View does the same and shows it beside the
  current tab (ADR 0013).
- **Privacy.** The preview is made like any tab of its window, so it uses
  the window's data store and content blocking; a private window's
  previews stay private. Previewed pages count as visits in standard
  windows, like any page the user opens.
