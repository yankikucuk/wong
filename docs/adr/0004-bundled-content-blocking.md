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
  removed for the destination site; since ADR 0035 (F05) only when what
  it has differs from what the site needs.

## Precompiled lists in the app: tried and reverted (2026-11-13)

Shipping the compiled lists inside `wong.app` made even the first launch
instant, but grew the app by about 70 MB (76 MB app, 31 MB DMG). The owner
decided that is too much for this benefit, so the change (fa334c8) was
reverted: the one-time compile on first launch stays, covered by the
"Getting protection ready" note.

## Switching protection off (2026-11-13, project decision 28)

Settings > Privacy > "Block trackers and ads" turns protection off and on
for every site; the shield menu offers "Turn On Protection" while it is
off. It is on by default. While off, the lists are not compiled or
attached at all, so a launch with protection off has no compile wait and
pages are never held back. Turning it on loads the cached lists, or
compiles them once with the usual note. The change applies to each tab's
next page load.

## Consequences

- WebKit does not report what a rule list blocked, so the shield shows the
  state (on, off for this site, starting, unavailable), not a count.
- List freshness follows the release cadence.
- EasyList's licence (CC BY-SA 3.0 or GPLv3) requires attribution; see
  `filter-lists/README.md`.

## Later changes

- **2026-11-19, project decision 87 ([ADR 0050](0050-blocking-categories.md)).**
  Blocking is chosen by category (ads, trackers, cookie notices, social
  widgets, annoyances, Turkish sites), each with its own network and
  element hiding lists; ads and trackers stay on by default, which is
  what this record describes. "Two lists" above now means two per
  category; a category too long for one list is split (every part
  carrying every exception) or refused, never cut. The switch for all
  blocking and the per-site switch keep their settings and meaning.
- **Decision 5 clarified (decision 87/7B).** "Updated by
  `scripts/update-filter-lists.sh` before a release, never by the browser"
  gains one exception: the user's own "Update Lists" button in Settings >
  Privacy may fetch newer copies from each list's fixed https address,
  checked and kept in Application Support. Nothing is ever downloaded
  automatically; "List freshness follows the release cadence" holds
  unless the user presses the button.
- **2026-11-20, where the switches are now.** The shield is no longer a
  toolbar item: it moved into the address field in ADR 0029 (decision
  43), with the same menu. The Settings switch quoted above as "Block
  trackers and ads" is now "Block unwanted content", the first row of
  the Content blocking card in Settings > Privacy
  (`ui/settings_window/blocking_rows.rs`); it still stores
  `ProtectionEnabled`. `HELD_LOADS` is in `src/ui/browser_window/mod.rs`.
