# 0051: A "YouTube ads" category with its own rules and page script

Date: 2026-11-19
Status: built (project decision 88 and its note).
Extends [ADR 0050](0050-blocking-categories.md) (categories, toggling by
attaching, the per-site and global switches, no lists on `wong://`) and
[ADR 0004](0004-bundled-content-blocking.md) (bundled rules, configured
before each main-frame navigation).

## Context

People asked for YouTube's ads to be blockable, as a choice in Settings.
YouTube is not like other sites:

- it serves video ads from its own hosts (`www.youtube.com`,
  `*.googlevideo.com`), the same ones that serve the videos, so blocking
  ad hosts does not stop them;
- the player decides when to stop for an ad from fields in its own data,
  the "player response": `adPlacements`, `playerAds` and `adSlots`. Feeds,
  search results and the watch-page sidebar carry ad cards as
  `adSlotRenderer` and similar items in the same kind of data.

wong's research of 2026-11-19 (WKWebView, signed out, fresh data store
per run, three videos, a search page and the home page; 47 runs) found:

| Attached | Pre-roll ad | Video played |
|---|---|---|
| nothing | in 8 of 8 video runs | yes (one run stalled behind a long ad) |
| rule lists only | in 2 of 3 runs | not always (one run stalled behind the ad) |
| rule lists and script | in 0 of 24 runs | yes, from about the third second |

Rules alone fail because a rule can only block a request or hide an
element. Blocking the ad's own request (it comes from the same hosts as
the video) leaves the player waiting for an ad it was told to play;
hiding the player's ad layer leaves it playing underneath. What must
change is the data the player reads, and only a script can change that.

## Decision

### The category

"YouTube ads" (`Category::YouTubeAds`, code `youtube`; "YouTube
reklamları") is a seventh category in Settings > Privacy, **off by
default** and off for everyone whose choice was stored before it
existed (a stored value lists the categories that are on). It has:

- **two rule lists of its own**, in WebKit's JSON format, written for
  wong and bundled in the binary
  (`src/services/content_blocking/youtube_ads/`):
  - `network-rules.json`: blocks YouTube's ad and ad-beacon paths
    (`/pagead/`, `/api/stats/ads`, `/ptracking`, `/get_midroll_`) and
    Google's ad hosts (DoubleClick, googlesyndication, googleadservices,
    `www.google.com/pagead/`). **Every rule
    carries `if-top-url` for `www.youtube.com` and `m.youtube.com`**, so the
    list cannot block anything on any other site (a test says so);
  - `hiding-rules.json`: hides ad cards and slots (`ytd-ad-slot-renderer`,
    promoted results, the masthead, companion and overlay ads, and the
    `m.youtube.com` equivalents), limited with `if-domain` to exactly
    `www.youtube.com` and `m.youtube.com` (review L3: `*youtube.com`
    reached every subdomain);
- **a page script**, `youtube-ads.js`.

The lists are not Adblock Plus text, so they are not converted: the
catalog gives the category `own_rule_lists`, and the compile step hands
them to WebKit as they are. Otherwise they are a category like the
others: compiled once and cached in WebKit's store (identified by a hash
of their text), attached and detached by the switch without compiling
any other category, and taken off with the global or per-site switch. A
test checks that their patterns keep to WebKit's regular expression
subset (no `|`, no `{n}`, no `\d`), and the app's first compile of them
took 80 ms.

There is **no list address**. The lists and the script change only with
app releases (decision 88: "updates of the script come only with app
releases"). "Update Lists" skips the category. When it is the only
category on, "Update Lists" has nothing to fetch: the button is off and
a line says why ("YouTube ads, the only category on, has no list to
fetch"), and only "Update All Lists" fetches every list (review L6; the
first version fetched every list then, as with nothing on). Settings >
Filter lists shows the category as "Written for wong · updated with
wong, not by Update Lists".

### How the script works

The script removes the ad fields and ad cards from **every copy** of the
player's data before the player reads it, and changes nothing else:

1. **Inline bootstrap data.** The watch page assigns
   `var ytInitialPlayerResponse = {...}` and `var ytInitialData = {...}`
   in a classic script. Such a `var` assigns to an existing property of
   `window`, so the script defines those two properties with a setter at
   document start; the setter cleans the object as it arrives.
2. **`fetch`.** In-app navigation fetches `/youtubei/v1/player`, `next`,
   `browse`, `search`, `get_watch`, `navigation/resolve_url` and the
   Shorts sequence endpoints. For those paths only, the answer is read
   from a clone, cleaned and returned as a new `Response` with the same
   status, headers, `url` and `redirected`. Any other answer is returned
   untouched and never read.
3. **`XMLHttpRequest`.** `open` notes the address and forgets any body
   cleaned for an earlier request of the same object (a page may reuse
   one; review M1); the `response` and `responseText` getters return the
   cleaned body for the same paths.
4. **`JSON.parse`.** The last line, for data parsed from strings the page
   already holds; only strings that mention an ad field are walked.

Cleaning deletes `adPlacements`, `playerAds` and `adSlots` from player
data and drops array items that are ad cards. The walk is iterative and
bounded (depth 40, 200,000 nodes); any error returns the value as it
was (fails open: ads may come back, the page should not break). The
wrapped functions are proxies, so their `name`, `length` and
`toString()` look native.

**The v2 stall.** The second prototype cleaned only objects shaped like a
full player response. YouTube also sends partial player updates holding
only `adPlacements`, `playerAds` and `playerConfig`; left in place, they
made the player wait for an ad that never came, and the long video
stalled in three of five runs, which is worse than an ad. Since v3 any
object holding `adPlacements` or `playerAds` is cleaned (0 stalls in the
following runs). A lone `adSlots` elsewhere is left alone, since that
generic name may mean something else. The offline check
(`scripts/youtube-ads-check/offline-check.mjs`) fails on the v2 logic.

**Where it is attached.** As a `WKUserScript` at document start,
`forMainFrameOnly: true`, in the page content world, only when all of
these hold (`youtube_ads::script_applies`, tested as a table):

- the category is on and its rule lists are loaded (not refused by
  WebKit, not still compiling; review L9: the script alone is not what
  was tested, and a category that "could not be used" must not half
  work),
- the switch for all blocking is on,
- the per-site switch is not off for the destination,
- the destination is an `https` page whose host is `www.youtube.com` or
  `m.youtube.com`, in any case but exactly (bare `youtube.com` redirects
  to `www`, and the redirect is decided again; `www.youtube.com.` with a
  trailing dot is not YouTube for the script's `location.hostname` test
  or the rules' `if-top-url`, so it gets nothing; review L7).

It is attached and removed by the same per-navigation step that attaches
the rule lists (`content_blocking::configure_for_page`, ADR 0004), after
them, so it follows every navigation and every switch.

**Open YouTube tabs are reloaded when a switch changes the script
(review L1).** A user script runs only when a document starts. Turning
the category or the switch for all blocking on attaches the lists to an
open YouTube page at once, but the script only to its next document; in
between the page runs as "rules only", the state in which the research
saw a video stall behind a blocked ad. So `configure_for_page` reports
whether it attached or removed the script, and after a switch (and when
the category's lists become ready) every open top-level page on
www.youtube.com or m.youtube.com whose script state changed is reloaded,
after its lists are in place. Turning the category off reloads such a
page too, so it does not keep a script the user turned off. The
per-site switch already reloads its tab. The alternative, a note saying
"reload YouTube", was not chosen: the stall is what the user would see
first. Private windows and
containers decide the same way: nothing in the condition depends on the
window or the data store. `wong://` pages, extension pages and local
files never get it, and neither do the pages wong generates on a site's
address: an error page or the reader view, loaded as HTML with the
YouTube address as its base, is recognised as wong's own load (the same
test the history uses) and gets the lists but no script (review L2). The script checks the host again itself and returns
at once anywhere else, so even a wrong attachment would do nothing.

**Keeping every other script.** `WKUserContentController` can remove all
user scripts but not one. So when the script must go, wong reads the
controller's `userScripts`, calls `removeAllUserScripts`, reads
`userScripts` again, and adds back every earlier script that is no
longer there, the same objects in their order. That covers wong's own
scripts (tab sound, Boosts and Zaps, page scroll, the page menu, JSON,
and the ADR 0048 password script in its isolated `wong-passwords` world).

**Web extensions' content scripts (review M2).** WebKit lists them in
`userScripts` too, but `removeAllUserScripts` does not take them away
(seen 2026-11-19 with a test extension whose content script marks every
page: before the removal the list held wong's six scripts, the
extension's and this one; right after it, only the extension's). The
first version added every earlier script back, so the extension's
script was then in the list twice and a debug assertion stopped the
test build. Adding back only what the removal took keeps each script
exactly once. Debug builds assert that every earlier script is there
exactly once, and log each script (source length and frames) and what
survived the removal. The GUI check with the test extension saw its
marker on a local page after a YouTube page with the category on, on a
YouTube page after the category was turned off (the tab reloaded, see
below), and on a YouTube video after it was turned on again, with no
ad. This relies on WebKit's present behaviour; if a later WebKit does
remove extension scripts, the code adds them back like wong's own, and
the debug assertion still holds.

Without an extension, the GUI check saw 6 scripts in a standard tab and
5 in a private one, 7 and 6 with the YouTube script, and back to 6 and 5
after it was removed, over several toggles. Find, link hints and the
other features that run their scripts on demand do not use user scripts
and are not affected.

### The rules the script keeps

- It posts to no message handler. wong registers every handler in its
  own content worlds, so none is even visible from the page world.
- It sends no request of its own and reads no cookies or storage.
- It never edits a request the page sends: request arguments go to the
  original `fetch` and `open` unchanged, and the address is read before
  the request goes out (a resource that cannot be turned into text is
  simply not cleaned; decision 88 note: no request-side edits of player
  requests). `responseText` of a JSON request is passed to the original
  getter, which throws as it would without the script (review L7).
- It leaves no global of its own. The only properties it defines on
  `window` are YouTube's own two bootstrap names; it replaces `fetch` and
  `JSON.parse` and three members of `XMLHttpRequest.prototype` with
  wrappers. The offline check compares the global names before and after.
- It does nothing on any other host, and there is no debug switch: the
  shipped text has no counters and no `DEBUG`.

### Why the page world is acceptable here

wong runs its own scripts in named content worlds so that pages cannot
see or disturb them. This script has to be in the page world: the
`fetch`, `XMLHttpRequest` and `JSON.parse` the player calls, and the
bootstrap variables it reads, exist only there. That is acceptable
because the script has nothing to protect: it holds no secret, has no
channel to wong (no message handler, no reply, nothing it reads from
wong), and its only effect is to delete fields from YouTube's own data
on YouTube's own pages. The worst a hostile page could do is tamper with
the wrappers, which can at most bring the ads back on that page; it
gains no access to wong or to other sites. The script runs only in the
main frame of two YouTube hosts, so third-party frames and other sites
never meet it.

**No exception for `ad_status.js`.** The prototype let
`static.doubleclick.net/instream/ad_status.js` load, a file YouTube's
page fetches to probe for blockers. An `ignore-previous-rules` rule only
cancels rules of its own list, and EasyList (the Ads category, on by
default) blocks `||static.doubleclick.net^` with no exception for
YouTube, so with Ads on the file stays blocked whatever this list says.
The exception was removed rather than copied into Ads: exceptions never
cross categories (ADR 0050, security review H1). The GUI check ran with
Ads on (the file blocked) and saw no warning; if YouTube starts warning
because the probe fails, that is the place to look (review L4).

## Risks, in plain words

- **It breaks.** YouTube changes its player often. A change can bring ads
  back (the likely case, since the script fails open) or, as the v2
  stall showed, stop videos from playing. Settings says so under the
  switch: "YouTube changes how ads are served often; if videos stop
  playing, turn this off. It only works on youtube.com." This is why the
  category is off by default.
- **Server-side ad insertion (SSAI).** If YouTube stitches the ad into
  the video stream itself, there is no field to remove and no request to
  block; this approach then stops working entirely. It was not seen on
  2026-11-19.
- **Detection.** YouTube can tell that its player data was changed or
  that ad beacons never arrive, and has shown signed-in users a warning
  that ad blockers are not allowed, sometimes followed by playback limits.
  No warning appeared in the research or in the GUI check (always signed
  out). Signed-in accounts may be treated differently.
- **YouTube's terms.** YouTube's terms of service do not allow watching
  while blocking its ads. Turning this on is the user's choice and the
  user's responsibility, as with any ad blocker; wong offers the switch,
  keeps it off by default, and does not hide what it does. The honest
  alternative YouTube offers is its paid subscription.
- **Mid-rolls** were not observed in the research runs (none came in the
  observed windows with or without the category), so their removal is
  expected from the same fields but not proven.

## Release checklist

Before each release, run the three-video check by hand:

```sh
scripts/youtube-ads-check/run.sh baseline
```

It runs the offline check of the script, then two music videos and the
25-minute video of the research (and a search page) with the category's
lists and script, each in a fresh non-persistent web view, signed out
and muted. It passes when no ad played, every video played, no ad card
showed and YouTube showed no warning. If the baseline runs show no ad
either, YouTube served the test no ads at that moment: run it again
later. A failure means the rules or the script must be fixed before the
release, or the release notes must say the category does not work in it.
See [`scripts/youtube-ads-check/README.md`](../../scripts/youtube-ads-check/README.md).
It is never part of `cargo test`.

## Deliberately not done

- **No request-side edits.** Changing the player's outgoing requests (for
  example to ask for a client that gets no ads) would work around more
  of YouTube's checks, but it sends YouTube something the page did not
  send, which is a line wong does not cross (decision 88 note).
- **No "stopped working" watcher.** wong does not watch whether videos
  still play or ads still show, and does not turn the category off by
  itself; that would mean observing what the user watches. The note in
  Settings asks the user to turn it off instead.
- **No self-hosted list.** The rules and the script are not fetched from
  a wong server between releases (decision 5: nothing is downloaded by
  itself; decision 88: updates come with releases). Breakage therefore
  lasts until the next release.
- **No other YouTube hosts.** YouTube Music, YouTube Studio and YouTube
  embeds on other sites are not covered: the script's host list and the
  rules' `if-top-url` name only `www.youtube.com` and `m.youtube.com`.
- **No copied scriptlets.** The script is wong's own, written from
  wong's reading of YouTube's public page data. No filter-list scriptlet
  code (uBlock Origin, AdGuard, GPL or otherwise) is used, and the
  research's `risky-rules.json` (blocking `ad_break`, `log_event` and
  stats endpoints) is not shipped.

## Consequences

- A user who turns the category on gets YouTube without pre-rolls or ad
  cards for as long as YouTube's player keeps its current shape, and an
  honest warning that it can stop working.
- Turning it on compiles 23 rules once (80 ms); turning it off and on
  again compiles nothing.
- Every main-frame navigation reads the controller's user scripts once
  (a short array); removing the script re-adds 5 or 6 others.
- Each release costs the three-video check (about five minutes of real
  YouTube traffic from the release machine).
