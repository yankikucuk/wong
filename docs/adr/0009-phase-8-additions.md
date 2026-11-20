# 0009: Phase 8 additions and web extensions

Date: 2026-11-13
Status: accepted

The owner chose the phase 8 items (project decision 32): full-screen
video, a login sheet for HTTP authentication, periodic session saving, a
"Not Secure" badge, a search engine choice, autoplay blocking, bookmark
import and export, and web extensions. Notes on how each is built and why:

- **Full-screen video.** WebKit's element full-screen API is off by
  default; `web_view_configuration.rs` turns it on for every web view.
- **HTTP authentication.** Basic and digest challenges open a sheet on
  the tab. WebKit hands the delegate an `NSProxy` wrapper around the
  challenge, which objc2's debug type checks reject, so the real object is
  taken from `forwardingTargetForSelector:` first. Nothing is stored in
  the keychain; credentials last for the session only.
- **Session saving.** Besides quitting, the session is written every 30
  seconds, and only when it changed, so a crash or forced quit loses at
  most half a minute of tabs.
- **Not Secure badge.** Plain `http://` pages (HTTPS upgrade could not
  apply) show a badge in front of the address field; clicking it explains
  why. The page is also checked for a password field, which makes the
  warning stronger.
- **Search engine.** DuckDuckGo stays the default; Startpage, Brave
  Search, Kagi and Ecosia can be chosen in Settings > General.
- **Autoplay.** Videos with sound wait for a click by default. WebKit
  reads the setting only when a web view is created, so a change applies
  to new tabs.
- **Bookmark files.** Import and export use the Netscape bookmark HTML
  format all major browsers share (`library/bookmarks_html.rs`). Imports
  go into a new folder and skip `javascript:` and other non-web
  addresses, so an imported file can never run script.
- **Web extensions.** Built on WebKit's `WKWebExtension` API (macOS 15.4
  and later), the same one Safari uses, so Chrome and Firefox extensions
  in folder or `.zip` form load without conversion. Choices:
  - Extensions are copied into `~/Library/Application Support/wong/
    Extensions/<id>/`, so they never depend on where the original was.
    Symbolic links are skipped while copying.
  - Nothing runs until the user agrees to a dialog listing the
    permissions and sites the extension asks for. Agreeing grants exactly
    those, including the sites its content scripts run on
    (`allRequestedMatchPatterns`); later requests ask again.
  - One controller is attached to standard windows only. Private windows
    have no extensions at all, so an extension can never see private
    browsing.
  - Each extension has a toolbar button; its popup opens anchored to it.
  - Options pages open in a tab from Settings > Extensions > Options…
    or `runtime.openOptionsPage()`. `windows.create` opens a standard
    window; requests for a private one are rejected with an error.
    WebKit only loads an extension's own `webkit-extension://` pages in
    web views made from that extension's configuration, so such tabs are
    built from it (added 2026-11-13, project decision 35).
  - Not supported yet (see `KNOWN-ISSUES.md`): native messaging and
    Safari's `.appex` extensions.

## Later changes (2026-11-20)

- Web extensions were extended in [ADR 0044](0044-extension-glue.md)
  (tab events, pinning, muting, zoom and window calls for MV2 and MV3
  extensions, extension pages with a data store of their own) and
  [ADR 0047](0047-service-worker-as-page.md) (MV3 service workers run as
  background pages where they can). Native messaging is still refused,
  after a one-second delay (`ui::extensions`,
  `NATIVE_MESSAGE_REFUSAL_DELAY`).
