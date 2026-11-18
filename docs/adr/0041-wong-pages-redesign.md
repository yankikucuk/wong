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
(`wong://start`) moves to the same design in its own step; until then it
keeps `style.css`. The app's own windows and panels follow ADR 0040.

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
- **Private windows** tint the same steps towards indigo (LookAway's brand
  surface colour) with an indigo-violet accent, set by `class="private"`
  on the root element so the overscroll area is tinted too (source page,
  JSON viewer). Error pages and the reader have no private form, as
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
- `style.css` is unchanged and still serves the new tab page; its list,
  row and source rules are now unused and go when the new tab page moves
  to `wong-pages.css`.
