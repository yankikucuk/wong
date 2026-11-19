# YouTube ads release check

The check to run by hand before every wong release, for the "YouTube ads"
blocking category (project decision 88,
[ADR 0051](../../docs/adr/0051-youtube-ads.md)). YouTube changes how it
serves ads often, and the category's rules and page script change only
with releases, so each release has to show that they still work.

It is not part of `cargo test` and never runs by itself: the video part
loads real youtube.com pages.

## Run

```sh
scripts/youtube-ads-check/run.sh            # offline check, then the three-video check
scripts/youtube-ads-check/run.sh offline    # offline check only, no network
scripts/youtube-ads-check/run.sh baseline   # also each video without the category
```

Needs Node.js (offline check), the Swift compiler from Xcode (`ytprobe`)
and Python 3 (the verdict). The last line prints the folder with the
results: `runs.jsonl` (one line per run), `network-log.tsv` (every page
loaded, with the time), and `shots/` (the page at the end of each run,
and at the first ad when one played).

## What it checks

1. **Offline** (`offline-check.mjs`): runs
   `src/services/content_blocking/youtube_ads/youtube-ads.js` in a Node.js
   `vm` context with stand-ins for the browser objects it touches. The ad
   fields and ad cards go from every copy of the player data (inline
   variables, `fetch`, `XMLHttpRequest`, `JSON.parse`, partial player
   updates); other endpoints' answers and the requests the page sends
   stay as they were; it sends nothing, reads no cookies or storage and
   defines no global but YouTube's own two bootstrap names; on any other
   host it changes nothing.
2. **Three videos** (`ytprobe.swift`): two music videos and the 25-minute
   video of the research, with the category's two rule lists and its
   script attached as wong attaches them, then a search page. A run
   passes when no ad played, the video played for at least ten seconds,
   no ad card was visible and YouTube showed no warning (`verdict.py`).
   With `baseline`, each music video and the long video also run without
   the category first: if those show no ad either, YouTube served the
   test no ads at that moment and a pass means nothing; run it again
   later.

A failed check means the category must not ship as it is: fix the rules
or the script before the release, or say in the release notes that the
category does not work in this release.

## What it never does

- It never touches wong's data or settings. Each run is its own process
  with a **non-persistent** website data store (no cookies kept, never
  signed in); the rule lists are compiled into a temporary rule list
  store deleted when the run ends.
- It leaves nothing in `~/Library`. The probe is built as `wong-ytprobe`
  and runs with `CFFIXED_USER_HOME` set to the results folder, so what
  the system resolves through the home folder goes there. Anything WebKit
  still creates under the real `~/Library` for that executable name
  (`Caches/`, `WebKit/`, `HTTPStorages/`, `Preferences/`, `Saved
  Application State/`, each `wong-ytprobe…`) is removed when `run.sh`
  ends, and each removal is printed. To clean up by hand after an
  interrupted run: `rm -rf ~/Library/{Caches,WebKit,HTTPStorages}/wong-ytprobe*
  ~/Library/Preferences/wong-ytprobe.plist`, and delete the results
  folder.
- It is silent: a script in an isolated content world mutes every media
  element once a second.
- It loads only the four addresses written in `run.sh`, one after the
  other, each for 30 to 90 seconds; that is all the network it uses
  besides what those pages load themselves.
- It reads the player's own ad decisions in the page world
  (`getPlayerResponse`) for the report; wong itself never does.

## Files

- `run.sh`: builds `wong-ytprobe` into the results folder, runs the
  checks and removes what the probe left in `~/Library`.
- `offline-check.mjs`: the offline check of the page script.
- `ytprobe.swift`: one web view, one page, one JSON line.
- `verdict.py`: reads `runs.jsonl` and says pass or fail.
