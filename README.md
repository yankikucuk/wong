# wong

A simple, privacy-first web browser for macOS, written in Rust on top of the
system WebKit engine (`WKWebView`). The interface is native AppKit, so it looks
and behaves like a Mac app: Liquid Glass toolbar, system font, standard
shortcuts.

Status: early. One page per window, address field, back / forward / reload,
private windows. Tabs, bookmarks, history, downloads, reader mode and built-in
tracker blocking are planned for v1.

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
cargo test                   # unit tests (address field rules)
cargo clippy -- -D warnings  # lint
cargo fmt                    # format
```

## Keyboard shortcuts

| Shortcut | Action |
|----------|--------|
| ⌘N | New window |
| ⇧⌘N | New private window |
| ⌘L | Focus the address field |
| ⌘R | Reload |
| ⌘[ / ⌘] | Back / forward |
| ⌘W | Close window |

## Project layout

```
src/
  main.rs                    entry point; creates NSApplication
  app_delegate.rs            app lifecycle, new window / private window
  main_menu.rs               menu bar and shortcuts
  browser_window.rs          one window: toolbar, address field, web view
  web_view_configuration.rs  privacy settings for every web view
  address_input.rs           typed text -> URL or DuckDuckGo search (tested)
docs/adr/                    architecture decisions
```

## Architecture decisions

- [0001: Native AppKit and WKWebView from Rust](docs/adr/0001-native-appkit-from-rust.md)
