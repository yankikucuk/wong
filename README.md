# wong

A simple, privacy-first web browser for macOS, written in Rust on top of the
system WebKit engine (`WKWebView`). The interface is native AppKit, so it looks
and behaves like a Mac app: Liquid Glass toolbar, system font, standard
shortcuts.

Status: early. Tabs (on top or in a sidebar, your choice), address field,
back / forward / reload, private windows, English and Turkish interface.
Bookmarks, history, downloads, reader mode and built-in tracker blocking are
planned for v1.

## Tabs

Choose the layout in **View > Tabs on Top** or **View > Tabs in Sidebar**; every
open window switches at once and the choice is remembered. Links opened with
⌘-click or the middle mouse button go to a background tab next to the current
one; links that ask for a new window open as a new tab.

## Languages

The interface follows the macOS language list (Turkish or English, otherwise
English). **wong > Language** fixes a language and applies it immediately.
Strings live in `src/localization/`, one file per language; adding a language
is one new file plus one enum variant, and the compiler lists every string
that still needs translating.

## Privacy

- No telemetry, crash reporting or update checks. The browser makes no network
  requests of its own; only the pages you open do.
- Known hosts are upgraded from `http://` to `https://` before any request
  is sent.
- WebKit's Intelligent Tracking Prevention stays on, which blocks
  third-party cookies.
- Private windows (⇧⌘N) use a fresh in-memory data store each; nothing is
  written to disk and two private windows never share cookies.
- Default search engine is DuckDuckGo.
- The user agent matches Safari, so wong users blend into the largest crowd
  instead of carrying a unique token.

The settings live in [`src/web_view_configuration.rs`](src/web_view_configuration.rs).

## Requirements

- macOS 27 or later
- Rust (stable, edition 2024) and Xcode command line tools

## Build and run

```sh
cargo run                    # opens an empty window
cargo run -- apple.com       # opens the given address or search text
cargo run -- a.com b.org     # one tab per address
cargo test                   # unit tests (address field rules)
cargo clippy -- -D warnings  # lint
cargo fmt                    # format
```

## Keyboard shortcuts

| Shortcut | Action |
|----------|--------|
| ⌘T | New tab |
| ⌘W | Close tab (the window closes with its last tab) |
| ⇧⌘] / ⇧⌘[ | Next / previous tab |
| ⇧⌘L | Show or hide the sidebar |
| ⌘N | New window |
| ⇧⌘N | New private window |
| ⌘L | Focus the address field |
| ⌘R | Reload |
| ⌘[ / ⌘] | Back / forward |
| ⇧⌘W | Close window |

## Project layout

```
src/
  main.rs                    entry point; creates NSApplication
  app_delegate.rs            app lifecycle, new window / private window
  main_menu.rs               menu bar and shortcuts
  browser_window/
    mod.rs                   one window: tabs, address field, web views
    toolbar.rs               toolbar items per tab layout
    tab_views.rs             tab strip (top) and tab list (sidebar)
  tab_list.rs                tab order and selection rules (tested)
  web_view_configuration.rs  privacy settings for every web view
  address_input.rs           typed text -> URL or DuckDuckGo search (tested)
  localization/              interface strings, one file per language (tested)
  settings.rs                preferences in NSUserDefaults
docs/adr/                    architecture decisions
```

## Architecture decisions

- [0001: Native AppKit and WKWebView from Rust](docs/adr/0001-native-appkit-from-rust.md)
- [0002: Tabs in two layouts](docs/adr/0002-tabs-in-two-layouts.md)
- [0003: Localization in Rust](docs/adr/0003-localization-in-rust.md)
