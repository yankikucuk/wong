# 0008: Everyday browsing features (phase 7)

Date: 2026-11-13
Status: accepted

The owner chose eight everyday features before distribution (project
decisions 29 and 30). Notes on how each is built and why:

- **Loading and errors.** Progress comes from KVO on `estimatedProgress`
  and `loading` and only touches the progress line and the Reload/Stop
  button, not the whole window. Failed loads show a generated page
  (`error_page.rs`) loaded with the failing address as base URL; it runs no
  scripts. Cancellations, downloads and held loads are not errors.
- **Generated pages.** The reader view and error pages share
  `page_overrides.rs`: mark the tab pending before loading, active on
  commit, cleared by any other commit. This keeps the original address for
  leaving the reader, retrying, saving the session and reopening tabs.
- **Find in page.** `WKWebView.findString` with a floating glass bar. WebKit
  reports only whether something matched, so there is no match count.
- **Zoom.** `pageZoom` in Safari's steps, remembered per site in standard
  windows only; a private window's zoom would reveal visited sites.
- **Print / PDF.** The standard print sheet (WebKit needs the print view
  sized first, or it prints blank pages) and `createPDF` for one
  continuous PDF.
- **Tab order.** The tab title is an `NSButton` subclass that tells a click
  from a drag, so keyboard and VoiceOver "press" still work.
- **Closed tabs and sessions.** Closed tabs are remembered in memory only;
  the session (addresses and selected tab per standard window) is written
  at quit to `session.json` with a write-then-rename, and sanitised on load
  (only web and wong:// addresses, at most 100 tabs per window).
- **Camera and microphone.** WebKit first asks macOS for the app's own
  permission, then wong asks per site, naming it; answers can be
  remembered (never in private windows) and are listed in Settings. The
  bundle declares the usage texts and the hardened-runtime camera and
  audio-input entitlements.
- **Location (corrected 2026-11-13, project decision 31).** The first
  version said WebKit offers location on macOS only through private
  interfaces. That was true of the SDK the Rust bindings were generated
  from; macOS 27 adds a public delegate method
  (`webView:requestGeolocationPermissionForOrigin:initiatedByFrame:decisionHandler:`),
  which wong implements by selector. Location is refused by default;
  Settings > Privacy > Location: Ask turns on per-site questions like the
  camera's. The bundle declares the location usage text and entitlement.
- **File uploads (found 2026-11-13).** WebKit on macOS treats an
  unimplemented `runOpenPanelWithParameters` as Cancel, so file inputs did
  nothing. wong now shows the standard open sheet.
- **New tab page.** `wong://start` with bookmark tiles and recent pages,
  letter badges instead of favicons (no requests; tabs load icons since
  ADR 0011, the new tab page still does not), no history in private
  windows; it counts as an empty tab for the address field, focus,
  sessions and closed tabs.

## Later changes (2026-11-20)

- **Find in page** counts its matches since ADR 0042 ("Find bar"): a
  script in wong's own content world counts them
  (`ui/browser_window/assets/find_matches.js`, `model::find_matches`)
  and the bar shows "3 / 12".
- **Sessions** restore `file://` addresses too (ADR 0031), and the limit
  is now 2,000 tabs per workspace (`model::session::MAXIMUM_TABS_PER_WORKSPACE`;
  ADR 0035, F04), since restored tabs sleep until shown.
- **Location** is set in Settings > Websites since the Settings redesign
  (ADR 0040), not in Privacy.
- **New tab page.** Redesigned in ADR 0041: a clock, a search field and
  six favourites (the first top-level bookmarks), recently visited sites
  off until switched on, and the site's own icon from wong's icon cache
  (`wong://start/api/icon`), still without a request of its own.
