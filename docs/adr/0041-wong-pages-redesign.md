# 0041: The pages redesign

Date: 2026-11-18
Status: accepted (project decisions 64 and 65, step R3, pages part)

Decision 64 rebuilds wong's look in the spirit of the macOS app LookAway;
decision 65 (2A) chose its blue-violet tinted dark surfaces, its blue
accent and the orchid-to-gold ramp as a small accent. This record covers
the pages wong draws inside a tab: `wong://history`, `wong://bookmarks`,
`wong://source` (View Source), the error and refusal pages (offline,
unknown site, timeout, failed secure connection, the plain-http "Open
Anyway" page, blocked by protection, a file wong cannot show, a page
that stopped), the reader view and the JSON viewer. The new tab page
(`wong://start`) moved to the same design in its own step (see "The new
tab page" below). The app's own windows and panels follow ADR 0040.

## One style sheet

- **`src/services/internal_pages/assets/wong-pages.css`** is the one
  style sheet of every page in a tab. Rust exposes it as
  `internal_pages::PAGE_STYLE_SHEET`.
- **wong:// pages link it** (`<link href="wong-pages.css">`, served by
  `routes.rs`), within their `style-src 'self'` policy.
- **Pages wong builds for a site's address inline it.** Error pages and
  the reader are loaded with the site's address as base URL, so they run
  with the site's origin and cannot load a `wong://` file; their policy
  already allows inline style (`style-src 'unsafe-inline'`) and nothing
  else. The policies are unchanged.
- **The JSON viewer adopts it.** wong sends the sheet with the viewer's
  settings; the script adds it as a constructed style sheet (which a
  site's `default-src 'none'` does not refuse), followed by its own rules,
  which draw only with the sheet's custom properties. A test checks that
  every `var(--…)` the script uses is declared by the sheet and that the
  script writes no colour.
- **Scoped so a page's content is not restyled.** Base typography is on
  `body.wong-page`; every component is a class (`.card`, `.row`,
  `.button`, …). The reader's article and a JSON document keep their own
  elements untouched. The list column is `.page-column`, not `.page`:
  Readability keeps the class `page` on the article it returns.

## Tokens

The sheet declares the redesign's token table as custom properties:

| Token | Dark | Light |
|---|---|---|
| `--page` | `#1f1f28` | `#ffffff` |
| `--card` | `#26262e` | `#f7f7f7` |
| `--control` | `#36363e` | `#e4e4e4` |
| `--separator` | `#303038` | `#e6e6e8` |
| `--row-hover` | `#2d2d34` | `#efeff1` |
| `--text` | white at 92 % | `#1d1d1f` |
| `--text-secondary` | `#9a9aa2` | `#6e6e73` |
| `--accent` | `#387bf5` | `#0273f3` |
| `--ramp` | `#d771d1` → `#e7697f` → `#eaab37` | same |

- **Light secondary text is `#6e6e73`,** one step darker than the
  palette's `#86868b`: pages set long runs of 12–13 px secondary text,
  and `#86868b` on the `#f7f7f7` card is about 3.4:1, below 4.5:1.
- **Private windows** keep the same surfaces as every page and change only
  the accent to violet, set by `class="private"` on the root element
  (source page, JSON viewer, new tab page). An earlier indigo tint of the
  surfaces was removed on 2026-11-18 (decision 66: no blue or indigo
  backgrounds). Error pages and the reader have no private form, as
  before.
- **Increase Contrast** strengthens separators and secondary text.
- Type: SF Pro (`-apple-system`), SF Pro Rounded (`ui-rounded`) for
  numerals (a visit's time, the source line count, the JSON size), SF
  Mono (`ui-monospace`) for code. Page title 26 px bold, error title
  22 px bold, section headers 13 px bold outside cards, rows 13 px,
  notes 12 px, keycaps 11 px semibold.
- `internal_pages` tests pin the token values and that the sheet loads
  nothing from outside (no `@import`, `url(`, web fonts or addresses).

## Components

- **Page header**: a 32 px icon tile with the ramp and a white line
  glyph (the one place the ramp appears), the title, the page's control
  (search field, New Folder).
- **Grouped cards** with 12 px corners and no shadow; rows of at least
  38 px with 1 px separators inset by the row padding, hidden next to a
  row under the pointer so the highlight reads as one shape.
- **Row marks**: a neutral 28 px circle with the site's letter, or the
  cached icon on a control-coloured circle. Colour stays off rows.
- **Buttons**: filled, borderless, 8 px corners; one primary in the
  accent per page. **Keycaps**: an outlined capsule with 11 px semibold
  text.
- **Message pages** (errors): a centred column with a 56 px icon tile per
  kind of failure, a short title, one sentence, a card with the address
  and what to check (or what is wrong with the certificate), then the
  buttons.

## Error pages

- **One sentence.** The explanations were rewritten to one sentence each
  in English and Turkish (a test checks it). What did not fit moved to a
  row of the card: "turn protection off for the site you came from" is
  the new `ErrorBlockedTip`. The Turkish "page stopped" text now uses the
  informal "sen" like the rest of the app.
- **The primary button** is Try Again (Reload for a page that stopped,
  Open in Default App for a file). Its keycap is the live shortcut of
  View > Reload Page, read from the menu bar when the page is made
  (`BrowserWindowController::reload_keys`), so a shortcut the user
  changed is the one shown, and none is shown when it was removed. ⌘R
  on an error page loads the failed address again (`reload_tab`).
- **Open Anyway is never the primary button.** It lowers the page's
  protection for the session, so it is a plain filled button with the
  explanation under it. Show Certificate is a secondary button beside
  Try Again. Blocked pages still offer nothing.
- Still no script, still links the window answers; the tests on escaping,
  the policy and "nothing leads past a failed secure connection" stay.

## Reader view

The reader carries the shared sheet, then `reader.css`. Every rule in
`reader.css` draws with `--reader-…` properties, whose defaults on
`:root` come from the shared tokens (`--reader-paper: var(--page)`, and
so on). A reader setting (font, size, paper) therefore only has to set
`--reader-…` on a more specific selector, and the page design can never
override what the reader chose. wong has no reader settings yet; zoom
(⌘+ / ⌘−) and the minimum font size apply as before. The column is
680 px of 20 px system serif; the site name and byline sit above the
title in small interface type, with a short rule under the heading;
quotes and code are on cards.

## View Source and JSON

Both show their text on a card in SF Mono with the line numbers (source)
or indentation guides (JSON) in separator colour. The source bar is
sticky on the page colour, with the icon tile, "Source of" and the
address, and the line count in a capsule. The JSON toolbar has the
Formatted / Raw capsule picker, the size in rounded numerals and the
filter field.

## What changed outside the pages

- `ui::design::colors` lost its test `the_reader_uses_the_same_colours`:
  the reader no longer declares Quiet Graphite colours. Its successor is
  `reader::page::tests::the_reader_takes_its_defaults_from_the_shared_sheet`.
- The JSON viewer no longer builds its colours from `ui::design::colors`
  (`theme_css` is gone); it sends the shared sheet and whether the
  window is private.
- `style.css` was unchanged at first and still served the new tab page;
  it went when the new tab page moved to `wong-pages.css` (see "The new
  tab page").

## The new tab page

Decision 65/5: the page has a clock, a search field and favourites; the
clock and favourites can each be switched off so only the search field
remains.

- **On the shared sheet.** `start.html` links `wong-pages.css` and one
  script, `start.js`. The page's rules are the sheet's section 5, scoped
  to `.start-page`, drawing only with the shared tokens. `style.css` and
  `start-options.js` / `.css` are gone; their two `ui::design` tests,
  which compared Quiet Graphite custom properties, went with them, and
  the display-size test reads `--type-display` in section 5.
- **One script.** The clock and the favourites option moved from
  `start-options.js` into `start.js`, which draws everything from one
  answer of `api/data`: simpler than two scripts asking separately and
  watching each other's DOM.
- **Clock.** SF Pro Rounded bold at the app's display size (44 px,
  `type_size::DISPLAY`), tabular numerals, the Mac's 24-hour or 12-hour
  format, redrawn at each new minute.
- **Search field.** A 52 px card with 14 px corners that wakes the
  address field (`wong://action/focus-address`, as before; the page has
  no field of its own, so typing and submitting stay in the address
  palette that opens in place). Its hints: the address field's shortcut
  as a keycap, read from the shortcut settings
  (`model::new_tab_page::address_field_keys`: ⌘L unless changed, none
  when removed), and the first three switched-on search shortcuts that
  apply in every window (`search_shortcut_hints`), as small capsules.
  The page does not know its window's workspace, so it names only
  shortcuts that work wherever it is.
- **Placement.** The search field's centre stays at 38 % of the page's
  height, where the address palette puts its input, with or without the
  clock above it (`--above-search`).
- **Favourites.** Six 64 px tiles on the card colour, 16 px apart, with
  the site's cached icon at 30 px or its initial in rounded bold, and
  the name under it. Recent sites stay capsules.
- **Ramp, sparingly.** Only the empty page's card carries the
  orchid-to-gold tile; the private note's tile takes the private accent.
  Dark and private pages have a faint glow of their own tint at the top,
  after LookAway's break screen.
- **Private windows** are served with `class="private"` on the root
  element, so the private accent applies from the first paint. They show the clock, the search field and
  favourites as set, plus the private note, and no Customise.
- **Customise** keeps its corner button and gains a clock switch beside
  favourites and recent sites, drawn as macOS-style switches on a small
  floating card (the page's only shadow; Esc or a click elsewhere closes
  it). It writes the same settings as Settings > Tabs > New Tab Page;
  the action already accepted `clock`.
- **Live updates.** The page asks for its data again when it becomes
  visible, when its window gets focus, when the pointer comes back to it
  and at each new minute, and redraws only when the answer changed;
  after a redraw, keyboard focus returns to the same control. A Settings
  change therefore shows on an open new tab page as soon as it is looked
  at, without the app having to reach into the page.
- **Keyboard.** Every link has `tabIndex = 0`: WebKit leaves links out of
  the Tab order unless "Press Tab to highlight each item" is on. Focus
  shows the shared 3 px ring (on the tile for a favourite).
- **Workspace colours** stay off the page (decision 65 2A: only the
  sidebar and the address field take them).
- **Fixed on the way.** The favourites and recent chips called a
  `siteName` helper that an earlier sweep removed from the page, so a
  page with bookmarks stopped drawing after the search field; it is back
  in `start.js`. The Turkish empty-page and private texts now use the
  informal "sen" like the rest of the app.

## Later: neutral dark greys (decision 67c)

The pages' dark tokens follow `palette.rs` (ADR 0040, "Later: neutral
dark greys"): each blue-violet step became the grey of the same luminance
in the browser window's own cool lean, so steps and contrasts are
unchanged and light mode is untouched.

| Token | Dark before | Dark now |
|---|---|---|
| `--page` | `#1f1f28` | `#1f2022` |
| `--card` | `#26262e` | `#262729` |
| `--control` | `#36363e` | `#363739` |
| `--control-hover` | `#3f3f48` | `#3f4042` |
| `--row-hover` | `#2d2d34` | `#2d2e30` |
| `--separator` | `#303038` | `#303133` |
| `--icon-circle` | `#3a3a42` | `#3a3b3d` |
| `--text-secondary` | `#9a9aa2` | `#9a9b9d` |
| `--separator` (Increase Contrast) | `#4a4a55` | `#4a4b4d` |
| `--text-secondary` (Increase Contrast) | `#c2c2ca` | `#c2c3c5` |

The new tab page's clock glow (`--start-glow`) and the private accent
keep their violet, as the owner answered. A test,
`the_dark_page_tokens_are_neutral_greys`, checks that every opaque colour
of the dark token block other than the accents and danger is a grey whose
channels are at most five apart, the browser chrome's own spread.

## Later: neutral light greys

The pages' light tokens follow `palette.rs` (ADR 0040, "Later: neutral
light greys"): the light browser chrome (#ecedee) is the reference, and
every light grey whose channels were more than two apart, or that leaned
elsewhere than the chrome, became the grey of the same luminance in the
chrome's lean. `--page`, `--card`, `--control`, `--control-hover`,
`--row-hover`, `--separator` and `--text` already qualified.

| Token | Light before | Light now | Contrast |
|---|---|---|---|
| `--icon-circle` | `#8e8e93` | `#8e8f90` | white glyph 3.26 → 3.24:1 |
| `--text-secondary` | `#6e6e73` | `#6e6f70` | on `--card` 4.73 → 4.70:1 |
| `--separator` (Increase Contrast) | `#c7c7cc` | `#c7c8c9` | unchanged step |
| `--text-secondary` (Increase Contrast) | `#545458` | `#535455` | on `--card` 7.04 → 7.08:1 |

The secondary text keeps the AA level that made R3b choose a darker grey
than the windows' (`#6e6f70` on `#f7f7f7` is 4.70:1, above 4.5:1). Two
tests guard this: `the_light_page_tokens_are_neutral_greys` (every opaque
grey of the light block and of the light Increase Contrast block, accents,
danger and ramp aside) and
`light_secondary_page_text_reads_at_aa_contrast_on_the_card`. The accent,
the private accent, the danger red, the ramp and the new tab page's glow
are unchanged.

## Later: colour tokens generated from the theme files (ADR 0045)

`wong-pages.css` no longer writes its colour tokens. Its light, dark,
private, Increase Contrast and new-tab glow blocks are generated from
`src/ui/design/theme/dark.rs` and `light.rs` when
`internal_pages::page_style_sheet()` builds the sheet, in the place of
its `@colour-tokens` line; the rest of the sheet only says `var(--…)`.
The values are unchanged.
`internal_pages::PAGE_STYLE_SHEET`, named under "One style sheet",
became that function.
