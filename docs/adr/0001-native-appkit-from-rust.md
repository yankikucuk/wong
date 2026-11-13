# 0001: Native AppKit and WKWebView from Rust

Date: 2026-11-13
Status: accepted

## Context

wong is a macOS browser written in Rust that renders pages with the system
WebKit. It must feel native and premium, and its privacy settings must be
fully under our control.

Options considered:

1. **`wry` + `tao`** (the Tauri web view stack). Quick to start and
   cross-platform, but it hides most of `WKWebViewConfiguration`
   (data stores, content rule lists, download and UI delegates) and its
   windows are generic rather than idiomatic AppKit.
2. **Browser chrome drawn in HTML** inside a web view. Flexible styling, but
   never quite native (focus, menus, accessibility, Liquid Glass) and it puts
   browser UI and page content in the same engine.
3. **Direct AppKit + WebKit through the `objc2` bindings.** More code, but
   every WebKit API is reachable and the UI is real AppKit: `NSToolbar`,
   `NSWindow`, SF Symbols, system materials.

## Decision

Option 3. The app uses `objc2`, `objc2-foundation`, `objc2-app-kit` and
`objc2-web-kit`. Objective-C classes the app needs (application delegate,
window controller) are declared in Rust with `define_class!`.

Logic that does not need AppKit (address parsing, later bookmark and history
storage) stays in plain Rust modules so it can be unit tested without a
running application.

## Consequences

- macOS only, by design.
- Calls into AppKit and WebKit are `unsafe` in the bindings; each use is kept
  small and close to the code that needs it.
- Delegates are weak references in AppKit, so the app keeps its own strong
  references (see `OPEN_WINDOWS` in `src/ui/browser_window/mod.rs`).
