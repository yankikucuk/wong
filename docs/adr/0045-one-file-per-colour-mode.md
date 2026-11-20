# 0045: One file per colour mode

Date: 2026-11-18
Status: built (project decision 69(2)). Changes where the colours of ADR
0034, ADR 0040, ADR 0041, ADR 0042 and ADR 0043 are written down, not
what they are: every value stayed exactly as it was.

## Context

The owner asked to "put the dark mode colours in one file and the light
mode colours in one file, and make the colours come from a single
file", so that agents and developers who want to change a colour know
where to go. Before this, colour values were spread over:

- `ui/design/palette.rs`: the redesign's tokens (Settings, transient
  surfaces, dialogs) and the twelve-step ramp;
- `ui/design/colors.rs`: the browser window's Quiet Graphite tokens and
  the private-window set;
- private constants in `dialog_window.rs` (warning and danger tiles,
  keycaps on a filled button) and `choice_tiles.rs` (the focus ring);
- fixed opacities and system whites in `panel.rs` (the panel switch),
  `page_scroll.rs` (the scroll edge) and the tile glyphs;
- `wong-pages.css`: hand-written `:root` blocks for light, dark, private
  windows, Increase Contrast and the new tab page's glow, plus five
  literal colours inside rules.

Tests kept some of the CSS in step with the Rust tokens, but a colour
change still meant finding every copy.

## Decision

### Two Rust files, one per appearance

`src/ui/design/theme/dark.rs` and `src/ui/design/theme/light.rs` hold
every colour value of their appearance as `pub const NAME: Shade`, under
the same names, grouped as surfaces, lines, text, accent, controls,
semantic colours, the ramp and pictures, the `wong://` pages and the
browser window's chrome. Each constant has a doc comment that says where
it shows and which token or CSS property carries it.

- They are Rust, not a data file, so they are type-checked and need no
  parser or build step: a typo is a compile error, and a name missing
  from one of the two files does not compile, because every token pairs
  `dark::NAME` with `light::NAME`.
- A colour that is the same in both appearances (the ramp, the dialog
  tiles, the wallpaper foot, white text on the accent) is still written
  in both files, so each appearance can change alone. Gradients
  (`shape::Fill::Gradient`) therefore take tokens and resolve them for
  the view's appearance, where they used to take one fixed shade.
- A few constants are derived on purpose and say so:
  `ACCENT.with_opacity(0.5)` for a choice tile's focus ring, the page
  focus rings from the accent, the panel switch's off track from the
  chrome's secondary text at 35 %. Changing the accent moves them with it.
- `theme/shade.rs` holds the `Shade` type (moved from `colors.rs`, which
  re-exports it) and is the one place that turns numbers into an
  `NSColor`: `Shade::fixed_color` for theme values, and `user_color` for
  colours the user picked (workspace themes), which are user data and
  never go into a theme file.

`palette.rs` and `colors.rs` keep their token names and roles; each token
now only pairs two theme constants. Their own module docs say so, and
nothing outside the theme folder builds a colour from numbers.

### The pages' CSS is written from the same constants

`wong-pages.css` keeps only `var(--…)` references. Where its token
section begins it has one marker line,
`/* @colour-tokens: … */`; `theme::page_tokens::assemble` puts the
generated colour blocks there. (Since 2026-11-20 `page_tokens::css`
only writes the blocks: `main` hands them to
`internal_pages::install_colour_tokens`, and the service puts them in
place, so the service no longer calls `ui`; ADR 0030 "Later changes".) The blocks mirror the hand-written ones
they replaced, rule for rule and in the same cascade order: light values
on `:root`, dark ones in `@media (prefers-color-scheme: dark)`, the
private accent on `:root.private`, Increase Contrast under
`prefers-contrast: more`, and `--start-glow` on `.start-page` and
`:root.private .start-page`. Five literals that sat inside rules became
tokens: `--on-tile` (the icon tile's glyph), `--icon-plate` (the dark
mode plate under a dark site icon, the chrome's `ICON_PLATE`),
`--popover-shadow`, `--switch-knob` and `--switch-knob-shadow`.

The sheet is assembled at serve time, not by a `build.rs`:
`internal_pages::page_style_sheet()` builds it once on first use and
keeps it for the life of the app (`OnceLock`). Every consumer goes
through it: the linked `wong-pages.css` of `wong://` pages, the inlined
sheet of error pages and the reader, and the sheet the JSON viewer
adopts. `PAGE_STYLE_SHEET` (a `&'static str` from `include_str!`)
became that function.

`Shade::css` writes `#rrggbb` for opaque colours, `rgba(…)` for
translucent ones and `transparent` for fully clear ones.

### A test keeps it that way

`theme::stray_colours` reads every text file under `src/` and fails on a
CSS hex colour, `rgb()`, `rgba()`, `hsl()`, an `NSColor` built from
components, a literal opacity given to `colorWithAlphaComponent`,
`whiteColor()` or `blackColor()`, a `Shade` built outside the theme, or
a six-digit Rust hex number. A bare quoted pattern (`"rgb("`, a test that
looks for colours) and HTML character references (`&#305;`) are not
colours. The allow-list is the whole of:

| Entry | Why |
|---|---|
| `theme/dark.rs`, `theme/light.rs` | the colour tables themselves |
| `theme/shade.rs` | the colour type, its `NSColor` conversion, `user_color` |
| `theme/stray_colours.rs` | the test spells out the patterns it looks for |
| `model/workspace_themes.rs` | user data: the theme presets and tests of their hex parsing |
| `settings_window/layout.rs`, `blackColor()` | an image mask for the sidebar material; only its alpha counts |
| `page_scroll.rs`, `colorWithAlphaComponent(0.0)` | the fully clear end of the scroll edge's fade |

A second test fails when an entry no longer matches anything, so a stale
entry cannot hide a new colour. Named system colours (`systemRedColor`
for the recording dot and the insecure-page warning, the container
colours by name, `clearColor`) are not values and stay allowed: they
follow the user's system settings or draw nothing.

## Proof that nothing changed

- Every Rust colour (72 tokens and derived values, both appearances,
  including the ramp's computed bottoms and what main drew with
  `whiteColor` and `shadowColor`) was dumped from main 1c58578 and from
  this change by a temporary test and compared: identical.
- The page style sheet was compared by resolving, in all eight
  combinations of light or dark, Increase Contrast and private window,
  every custom property and every `var()` of every rule as the cascade
  does: 4412 resolved values, none different.
- Screenshots of Settings, the downloads panel, a dialog, the new tab
  page and history, in dark and light, from main's build and this
  change's build (18 window pairs), compared pixel by pixel: 16 are
  identical, and the two others differ only in the new tab page's clock,
  whose minute turned between the two launches.

## Not chosen

- **A data file (TOML or JSON) read by `build.rs`.** It would need a
  parser crate or a hand-written one, and a typo would fail at build
  time with a worse message than the compiler's. Rust constants are the
  same "one file per mode" with type checking for free.
- **`build.rs` generating the CSS.** It would have to compile the theme
  files a second time outside the crate (they depend on the `Shade`
  type and its AppKit conversion). Assembling once at first use costs a
  few microseconds and keeps one copy of the code.
- **One file with both modes side by side.** The owner asked for one
  file per mode; with the same names in both, comparing them is a plain
  diff.

## Consequences

- To change a colour, edit `theme/dark.rs` or `theme/light.rs` and
  nothing else (README "Changing colours").
- A new colour is a new constant in both files and a token (or a row of
  `page_tokens`) that pairs them; the test rejects a shortcut.
- Code written in parallel before this change that adds a colour value
  outside the theme files fails `stray_colours` after merging and has to
  move its value into the two files.
