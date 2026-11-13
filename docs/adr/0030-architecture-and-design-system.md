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

## Consequences

- Moving the files kept their history (`git mv`); only paths changed.
- Each layer's `mod.rs` lists its modules with a one-line purpose; the
  README's "Project layout" shows the whole tree.
