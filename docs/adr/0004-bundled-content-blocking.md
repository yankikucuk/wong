# 0004: Bundled tracker and ad blocking

Date: 2026-11-13
Status: accepted

## Context

Blocking trackers and ads is part of the privacy baseline (project decision
5). The browser must make no network requests of its own, and pages must
never load unprotected.

## Decision

- **Lists:** EasyList (ads) and EasyPrivacy (trackers), bundled in
  `filter-lists/` and compiled into the binary. Updated by
  `scripts/update-filter-lists.sh` before a release, never by the browser.
- **Engine:** WebKit content rule lists (`WKContentRuleList`). WebKit
  applies them in the web content process before a request is sent, which
  is faster and more private than inspecting requests in wong.
- **Conversion at run time.** `filter_converter` turns Adblock Plus syntax
  into WebKit JSON on the first launch after the lists or the converter
  change, then WebKit compiles and caches the result. Later launches only
  look the cached lists up (identifier = hash of list text + converter
  version). This keeps generated files out of the repository.
- **Two lists:** network rules and element hiding, because WebKit caps one
  list at 150 000 rules. Exceptions only cancel earlier rules in the same
  list, so each list ends with its own exceptions, and whole-page exceptions
  (`$document`) are copied into both.
- **Exact or skip.** Filters WebKit cannot express exactly are skipped
  rather than approximated; a missed ad is better than a broken site.
- **No unprotected loads.** The window opens at once, but page loads wait
  until the lists are ready (`HELD_LOADS` in the window controller) and the
  shield says "starting". Cached lists are ready in milliseconds; a fresh
  compile of the ~114 000 rules takes up to about 40 seconds once after the
  lists change (measured 2026-11-13, release build). Updated 2026-11-13:
  the first version kept the window closed during the compile, which left
  people looking at nothing. While a tab waits, a native note ("Getting
  protection ready") covers it and the tab is named after the waiting site;
  it is a view, not a page, so it never enters the tab's history.
- **Per-site switch.** The shield in the toolbar turns protection off for a
  site (stored in `ProtectionDisabledSites`). Before every main-frame
  navigation the tab's content controller gets the lists attached or
  removed for the destination site.

## Precompiled lists in the app (2026-11-13)

Compiling ~114 000 rules takes about 40 seconds, and every new user and
every list update would pay it on first launch. `scripts/bundle.sh` now
runs `wong --compile-content-rules` while packaging and places the result
in `wong.app/Contents/Resources/ContentRuleLists` before signing, so the
signature covers it. At launch wong looks there first (read only), then in
its own store, and compiles into its own store only when neither has a
usable copy.

Compiled lists depend on the WebKit version. After a macOS update that
makes them unreadable, WebKit reports the lookup as failed and wong
compiles that list once into its own store (verified by corrupting a copy
of the bundled list: the page opened after the one-time compile, the
undamaged list still came from the bundle).

Cost: the app grows by about 70 MB (the DMG compresses it). `cargo run`
builds have no bundle, so development still compiles once into the `wong`
store.

## Consequences

- WebKit does not report what a rule list blocked, so the shield shows the
  state (on, off for this site, starting, unavailable), not a count.
- List freshness follows the release cadence.
- EasyList's licence (CC BY-SA 3.0 or GPLv3) requires attribution; see
  `filter-lists/README.md`.
