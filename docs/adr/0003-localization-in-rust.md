# 0003: Localization in Rust

Date: 2026-11-13
Status: accepted

## Context

The interface ships in Turkish and English, with more languages later
(project decision 11). Apple's usual route is `.strings` / String Catalog
files inside an `.app` bundle, but wong also runs as a bare binary during
development, and the menu should switch language without a restart.

## Decision

Strings are Rust: an enum `Text` lists every string, and each language is a
file with one exhaustive `match` (`src/localization/english.rs`,
`turkish.rs`). The active language comes from the user's choice
(wong > Language) or the macOS language list, and switching it rebuilds the
menu bar and every window's toolbar and tab views.

## Consequences

- A missing translation is a compile error.
- Adding a language: one file, one `Language` variant, its code and native
  name.
- Strings WebKit or AppKit draw themselves (context menus inside pages,
  standard panels) follow the macOS language, not wong's setting.
