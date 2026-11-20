# 0030: Architecture layers and design system

Date: 2026-11-13
Status: accepted (project decision 46)

wong grew to about ninety source files in a flat `src/` folder. Finding
where something lives, and which code may depend on which, took reading.
The owner asked for a modular, professional, maintainable layout and one
standard design used everywhere.

## Layers

`src/` is split into four layers plus the interface strings:

| Folder | Holds | May use |
|--------|-------|---------|
| `model/` | Pure rules and data: tab order, sessions, site routes, Boosts, shortcuts, workspaces. No AppKit or WebKit types; every module has unit tests. | nothing else in wong except `localization` |
| `services/` | Side effects: the SQLite library, `NSUserDefaults`, the Keychain, wong's own network requests, content rule lists, downloads, extensions, internal pages, the WebKit configuration. No window state. | `model`, `localization` |
| `ui/` | Windows, views and dialogs: `browser_window/`, `settings_window/`, `welcome_window`, `extensions/` (WebKit's extension controller opens tabs and windows) and `dialogs/` shared by several windows. | `model`, `services`, `localization`; `app` only for the menu bar and the interface language |
| `app/` | Process-wide AppKit objects: the application delegate and the menu bar. | everything |
| `localization/` | Interface strings, one file per language. | nothing |

The core rule is that nothing below the interface reaches up: `model`
uses no other layer, and `services` never calls `ui` or `app`. When a
service's data changes it posts a notice (`services::change_notices`) that
the application delegate forwards to the windows; downloads use the same
kind of handler. A model module that needs a setting gets it passed in; it
never reads `NSUserDefaults` itself, and file I/O lives in a service (the
session file is written by `services::session_store`, not by
`model::session`).

`ui` and `app` are the two top layers. The menu bar and the interface
language are app-wide, so Settings and the window controller call `app`
for those (changing a shortcut, reapplying the language); everything else
flows from `app` into `ui`. This keeps the tested core free of AppKit and
makes the place of a new file obvious: if it has no side effects it goes in
`model/`, if it touches the system but not a window it goes in `services/`,
and if it draws it goes in `ui/`.

Rust paths follow the folders (`crate::model::tab_list`,
`crate::services::library`), so an import says which layer it reaches.

## Large files by topic

The browser window controller is an Objective-C class declared with one
`define_class!` invocation, which has to stay in one place
(`browser_window/mod.rs`). Its Objective-C methods are kept short and call
plain Rust methods; those live in topic files (`navigation.rs`,
`tab_lifecycle.rs`, `address_bar.rs` …), each an
`impl BrowserWindowController` block that shares `mod.rs`'s imports with
`use super::*`. The module doc of `browser_window/mod.rs` lists the topics.

The tab views became a folder (`tab_views/pill.rs`, `strip.rs`,
`sidebar.rs`), and the Settings window has one file per pane plus
`form.rs` for the row helpers they share. No source file is longer than
about 2,000 lines now, and that one is the selector table of the window
class.

Files in `browser_window/` keep a flat folder: their names already group
them (`tab_*`, `page_*`, `address_*`, `window_*`, `workspace_*`), and
nesting them deeper would add paths without adding meaning.

## Design system

`ui/design/` is the one place the interface's numbers come from:

- `tokens.rs`: spacing on a 4/8 point grid (`space::HAIRLINE` 2 up to
  `space::HUGE` 32), corner radii concentric with the window
  (`radius::WINDOW` 16 measured; `OVERLAY` 16, `PANEL` 12, `CARD` 8,
  `CONTROL` 8, `capsule(height)`), the macOS text styles
  (`type_size::LARGE_TITLE` 26, `TITLE_2` 17, `BODY` 13, `CALLOUT` 12,
  `CAPTION` 11), SF Symbol sizes and the icon button size. Compile-time
  assertions keep the radii shrinking from the window inwards.
- `controls.rs`: `font`, `label`, `secondary_label`, `symbol_image`,
  `symbol_button`, `icon_button`, `set_symbol` and `glass_surface`. Every
  symbol button gets a tooltip and a spoken label from the same string,
  which fixed the find bar's unlabeled arrows.

When the tokens were introduced, values off the grid were moved onto it:
6 → 8, 10 → 8 in rows and 12 in stacks, 14 → 12, 18 → 16; radii 9, 10 →
8, 14 → 12, 18 → 16; type 14 and 15 → 13 and 17, 24 and 28 → 26. The
sidebar's side padding went from 10 to 8 (`sidebar_metrics::SIDE_PADDING`).

The internal pages' `style.css` declares the same values as custom
properties (`--space-*`, `--radius-*`, `--type-*`), and a unit test fails
when the two disagree. The error page builds its style sheet from the
tokens directly. The reader keeps its own reading typography, with its
spacing and radii on the same grid.

Components may keep named constants for sizes that only make sense to
them (a panel's width, a row's height), as long as they are on the grid.
Toolbar and menu symbols stay unsized; AppKit scales those itself.

## Consequences

- Moving the files kept their history (`git mv`); only paths changed.
- Each layer's `mod.rs` lists its modules with a one-line purpose; the
  README's "Project layout" shows the whole tree.

## Later changes

- `controls::glass_surface` is gone since ADR 0034 ("Sweep"): nothing is
  glass any more.
- `sidebar_metrics::SIDE_PADDING` became `sidebar_metrics::side_padding()`,
  which follows the density setting (decision 50, `design::density`).
- The internal pages' `style.css` was replaced by the one shared sheet
  `wong-pages.css` (ADR 0041); the test in `design::tokens` compares the
  Rust sizes with that sheet.
- **2026-11-20, the layer rule in practice.** Two services reach into
  `ui::design`: `services::internal_pages` builds its colour tokens with
  `ui::design::theme::page_tokens` (ADR 0045), and
  `services::crash_journal` shows its after-crash notice with
  `ui::design::dialog_window` (ADR 0046, temporary). `model` code uses
  `services` only in one test (`model::passwords::codes::totp`, the
  system HMAC). The longest file is `browser_window/mod.rs` at about
  2,800 lines, not 2,000.
- **2026-11-20, later the same day.** Both services' reaches into
  `ui::design` are gone. `main` hands the pages' colour tokens
  (`theme::page_tokens::css`) to `internal_pages::install_colour_tokens`
  at launch, and the service puts them in its sheet; only its unit
  tests, which run without `main`, still read them from `ui` directly.
  The after-crash note moved to `ui::dialogs::crash_notice`, which asks
  `crash_journal::unoffered_crash` for the file and answers through it.
  `escape_html`, written three times (the source page, the error page,
  the reader), is now one function in `model::html_text`.
- The design system this record started has grown: Quiet Graphite
  (ADR 0034), the LookAway-derived tokens and controls (ADR 0040), and
  every colour value in two theme files (ADR 0045).
- **2026-11-20, `mod.rs` back under 2,000 lines.** The window's state
  moved to `browser_window/window_state.rs`, free helpers to
  `page_facts.rs` and `control_helpers.rs`, and the bodies of the longer
  Objective-C methods to topic files (`web_view_events.rs`,
  `text_field_events.rs`, `workspace_actions.rs` and others); the
  `define_class!` method list stays in `mod.rs`, now about 1,960 lines.
