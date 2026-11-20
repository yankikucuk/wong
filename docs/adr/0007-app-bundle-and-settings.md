# 0007: App bundle, distribution and the Settings window

Date: 2026-11-13
Status: accepted

## App bundle

- `scripts/bundle.sh` builds `dist/wong.app` and `dist/wong-<version>.dmg`:
  release binary, `packaging/Info.plist` (version from `Cargo.toml`, build
  number = commit count), `AppIcon.icns` generated from
  `assets/app-icon.png` (since ADR 0052 `assets/wong.icon`), hardened runtime.
- Bundle identifier `com.playerberry.wong` (project decision 21). Settings
  live in that defaults domain and WebKit data under
  `~/Library/WebKit/com.playerberry.wong`; `cargo run` keeps using the
  `wong` domain, so development never touches the installed app's data.
- Info.plist declares http/https and HTML documents, so macOS can offer
  wong as the default browser; `application:openURLs:` opens them as tabs.
- No entitlements: wong is not sandboxed (Developer ID distribution does not
  require it) and WebKit's JIT runs in Apple's web content processes.
  Updated: the hardened runtime needs `packaging/wong.entitlements` for
  the camera, the microphone and location, which sites use only when the
  user allows it (decision 31); wong is still not sandboxed.

## Distribution (project decision 22)

wong is meant for other people, so releases are signed with a
**Developer ID Application** certificate, notarized and stapled. The script
picks the identity from `WONG_SIGNING_IDENTITY` or the keychain and
notarizes when `WONG_NOTARY_PROFILE` names a `notarytool` keychain profile.
Without a Developer ID certificate it signs with Apple Development and
prints that the result runs on this Mac only.

## Settings window (project decision 23)

wong > Settings… (⌘,): General (tab layout, language) and Privacy (history
retention, sites with protection off, remove all website data). Changes
apply immediately to every window. History retention replaces the fixed
30 days of decision 16 (30 days stays the default).

Later (decision 40, 2026-11-13): the window grew one long page as features
arrived, so it now has one pane per category picked from a preference-style
toolbar, like Safari's settings: General, Tabs, Websites, Privacy,
Containers, Extensions (`settings_window/panes.rs`). The window takes the pane's
height (its top edge stays put) and its title; the chosen pane is kept
while wong runs.

Later additions (2026-11-13): General also holds the search engine and
autoplay; Privacy gained the protection switch, location requests and
remembered site permissions; an Extensions section lists installed web
extensions (ADR 0008, ADR 0009).

## Later changes (2026-11-20)

- **Settings window (2026-11-20).** The preference-style toolbar and the
  section list above are history. Since ADR 0040 the panes are listed in
  a floating sidebar in groups (`ui/settings_window/panes.rs`): General;
  Search, Tabs (with its New Tab Page sub-page) and Websites; Privacy,
  Passwords and Containers; Extensions and Shortcuts. Autoplay, location
  and remembered site permissions are in Websites; Extensions is a pane
  of its own.
- **Document types (2026-11-20).** Besides http/https links and HTML,
  `packaging/Info.plist` now declares XHTML, JSON, plain text, PDF, every
  image type and audio and video (decision 48, ADR 0031), so wong can be
  chosen to open those files from the Finder.
- **App icon (2026-11-20).** `scripts/make-app-icon.swift` and the
  `iconutil` step are gone: the icon is the Icon Composer document
  `assets/wong.icon`, compiled by `actool` (ADR 0052).
