# 0023: Workspace themes

Date: 2026-11-13
Status: accepted (project decision 42)

Zen's gradient generator, picked by the owner: a workspace can have a
gradient of its own colours over the window background.

- **Model.** `workspace_themes.rs` (pure, tested): one to three "#RRGGBB"
  colours and a strength from 10 to 100 percent, stored on the workspace
  (`theme`, left out when unset, so older lists load). A theme replaces
  the single tint colour of decision 39; removing it shows that colour
  again. Invalid colours are dropped when saved.
- **Drawing.** The existing tint view now draws a `Tint`: its colours
  evenly spread from the top left, fading from a strong to a faint
  opacity (55 % and 12 % at full strength). A single colour fades into
  itself, as before. A key per tint avoids redrawing an unchanged one on
  every refresh.
- **Panel.** Window > Workspace Theme… opens a small floating panel for
  the shown workspace: eight ready-made gradients (colour-word names, not
  translated), a colour count, one colour well per colour and a strength
  slider. Every change is saved and shown at once in every window showing
  the workspace. Zen's picker also has a texture (grain) setting and a
  colour wheel with dots; wong keeps to the system colour wells for now.
- The panel's width is fixed: the stack view's fitting size left out the
  slider row and clipped it (seen while testing).

## Later changes (2026-11-20)

- The theme panel is no longer a floating utility window: since ADR 0034
  (step S6) it is a `design::panel` shown inside the browser window over
  a corner of the page card (`browser_window/theme_panel.rs`,
  `floating_panel.rs`), drawn as a transient surface since ADR 0042.
