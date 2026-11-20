# 0006: Downloads and reader view

Date: 2026-11-13
Status: accepted

## Downloads

- A navigation becomes a `WKDownload` when the link asks for it
  (`download` attribute), the server sends `Content-Disposition:
  attachment`, or the tab cannot display the content type.
- Files go to `~/Downloads` under a sanitised name (no folders, no hidden
  files, no control characters) and never overwrite an existing file:
  `name (2).ext`, like Safari (`src/services/downloads/file_names.rs`, tested).
- Finished files get the macOS quarantine attribute with the source
  addresses, so Gatekeeper checks downloaded apps and scripts on first
  open.
- The list exists for the running session only. The toolbar shows a
  downloads button once something was downloaded; its menu shows progress,
  reveals finished files in Finder, cancels running ones and clears the
  list.

## Reader view

- Extraction uses Mozilla Readability 0.6.0 (Apache-2.0, vendored unmodified
  in `src/services/reader/vendor/` with its licence), the library behind Firefox's
  reader view.
- It runs through `callAsyncJavaScript` in WebKit's client content world,
  so the page's scripts can neither see nor alter it.
- The article is rendered by `src/services/reader/page.rs` (tested) into a page with
  `script-src 'none'` and loaded with the article address as base URL, so
  images resolve. Leaving the reader reloads the original page.
- Reader pages are not added to history (the original visit already is).

## Consequences

- No persistent download history: a deliberate privacy choice; Finder's
  Downloads folder remains the record.
- Readability updates are manual: replace the vendored files and run the
  tests.

## Later changes

- Downloads go to the folder chosen in Settings, or a save panel names
  each file (decision 57); the standard Downloads folder is the default
  and the fallback.
- Running downloads can be paused and resumed; the data to go on with is
  kept in memory only, and quitting stops them (ADR 0036).
- A site's first download asks whether it may download (decision 53b).
- Private windows each keep their own list (ADR 0035, F27), and their
  files' quarantine data leaves out where they came from (ADR 0036).
- The reader page's policy is `default-src 'none'` (scripts, forms and
  everything else but its style, https images, media and fonts) and every
  `<meta>` of the article is removed (decision 53h).
- **2026-11-20.** The downloads button no longer opens a menu: it opens
  the downloads panel (ADR 0034, step S6), whose rows pause, resume and
  stop downloads (`ui/browser_window/downloads_panel.rs`); the library
  panel lists them too (ADR 0024).
