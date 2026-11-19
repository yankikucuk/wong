# 0050: Content blocking by category, and a user-started list update

Date: 2026-11-19
Status: built (project decision 87, answers 1B 2A 3C 4B 5B 6B 7B 8A).
Extends [ADR 0004](0004-bundled-content-blocking.md), whose model (bundled
lists, conversion at run time, exact or skip, no unprotected loads, the
per-site switch) holds unchanged, and decision 28 (the switch for all
blocking).

## Context

Until now wong blocked with two lists, EasyList (ads) and EasyPrivacy
(trackers), merged into one network and one element hiding rule list.
People also want cookie notices, social widgets and other annoyances
gone, and Turkish sites carry ads EasyList does not know. Every extra list
costs compile time and can break sites, so it has to be the user's choice,
one switch per kind of content.

Research before the decision (29 lists put through wong's own converter,
compiled by WebKit and timed in page loads) found:

- separate rule lists per category cost no more to compile than one
  merged list (27 s either way for the two default lists), and switching
  a list on or off is only attaching it, which is instant;
- network rules are almost free when pages load; element hiding is what
  costs, and the optional lists add little of it;
- a list that passed WebKit's 150,000-rule limit was cut silently at its
  end, which is where its exceptions are: the first rules to go were the
  ones that keep sites working (a bug, fixed here);
- some popular lists do not fit WebKit's model at all (see "Never
  offered").

Decision 5 says the browser downloads nothing by itself. Lists bundled
with a release are one to four weeks old by the time they are used, so
decision 87/7B allows one exception, started by the user only.

## Decision

### Categories

| Category | Lists | On in a new install |
|---|---|---|
| Ads | EasyList | yes |
| Trackers | EasyPrivacy | yes |
| Cookie notices | EasyList Cookie | no |
| Social widgets | Fanboy's Social Blocking List | no |
| Annoyances | EasyList newsletter notices, notifications, chat widgets and other annoyances | no |
| Turkish sites | AdGuard Turkish (Safari build) | no |

All lists ship in `filter-lists/` and are compiled into the binary;
`src/services/content_blocking/catalog.rs` describes each one once (file,
fixed address, expected title, maintainer, licence, homepage) and
`scripts/update-filter-lists.sh` fetches the same addresses before a
release. Cookie notices are off by default because the banner is hidden,
not answered, and a few sites then stop scrolling.

**Annoyances.** Decision 87/3C takes the EasyList splits uBlock Origin
hosts at `https://ublockorigin.github.io/uAssets/thirdparties/`, with the
file names from uBlock Origin's `assets.json`: `easylist-newsletters.txt`,
`easylist-notifications.txt`, `easylist-chat.txt` and
`easylist-annoyances.txt` ("other annoyances"). Each was converted with
wong's converter and compared, filter by filter, with the Cookie and
Social lists (2026-11-19):

| Split | Filters | Network rules | Element hiding rules | Skipped | Same filters in Cookie / Social |
|---|---|---|---|---|---|
| Newsletter notices | 6,088 | 194 | 3,215 | 9.6% | 1 / 0 |
| Notifications | 1,694 | 497 | 556 | 9.5% | 1 / 0 |
| Chat widgets | 289 | 254 | 16 | 0% | 0 / 0 |
| Other annoyances | 4,043 | 759 | 1,747 | 5.5% | 1 / 3 |

None mostly overlaps Cookie or Social, so none was left out for that
reason. The one split whose subject is outside decision 87 is not
bundled and not named anywhere in wong.

**Turkish** is listed first among the optional categories when the
interface is Turkish (`Category::settings_order`).

**Malicious sites (decision 87/5B) are not offered yet.** The category
model is the extension point: a `Category` variant with its lists, its
texts and a conversion test. KNOWN-ISSUES lists what it needs first.

### Never offered (decision 87/8A)

- **Acceptable Ads**: it allows the ads of companies that pay for it and
  says nothing about tracking.
- **The Adblock Plus anti-circumvention list**: about half of it is
  snippets WebKit cannot run, and it expects hourly updates.
- **AdGuard Base and AdGuard Tracking Protection**: much of their syntax
  does not convert, and Tracking Protection alone passes the 150,000-rule
  limit.
- **uBlock Origin's own lists**: written for uBlock Origin's engine
  (scriptlets, procedural filters); 30 to 60% would be skipped.

### One set of rule lists per category (decision 87/6B)

Each category is converted on its own into one network list and one
element hiding list (`filter_converter`). A category is identified in
WebKit's store by an FNV-1a hash of its list texts and the converter
version; each list's
identifier is `wong.<category>.<hash>.<index>-<total>`, so a set cut
short by a crash is recognised as incomplete and compiled again.

- **Toggling only attaches or detaches.** Turning a category on attaches
  its lists to every tab's content controller; turning it off takes them
  away. Nothing else is compiled again, and only that category's lists
  are added or removed: each content controller remembers the lists it
  has, and lists that stay are not touched, so open pages keep their
  element hiding (security review M3; taking every list off and back on
  stripped it, as ADR 0035 F05 found for navigations). Lists of a
  category that is off stay in WebKit's store, so turning it on later is
  quick.
- **First use compiles in the background.** A category turned on for the
  first time is compiled while the others keep working. New page loads
  wait for it ("no unprotected loads", ADR 0004), and the note names it:
  "Getting “Cookie notices” ready" (`content_blocking::preparing_category`).
- **One job at a time.** Lookups, conversions, compiles and update
  attempts run as one queue, so only one list is ever in WebKit's
  compiler (memory, ADR 0034).
- **Exceptions stay in their category, whole-site ones too.** An
  exception cancels only rules of its own WebKit list, and every
  exception, `@@||site^$document` included, comes from the category's
  own lists. A merged list let an EasyList exception lift an EasyPrivacy
  block; now it does not. In Adblock Plus a whole-site exception of any
  list turns every list off on that site; the first version of this
  record copied them into every category, so an updated optional list
  could have turned Ads and Trackers off (security review H1, fixed).
  The converter copies a category's whole-site exceptions into both of
  its kinds, and refuses those that name a public suffix or look like one
  (`com.tr`, `co.uk`, a single label) and those limited with `domain=`.
  Each list carries the exceptions its own rules need, so this is
  expected to matter rarely; a site it breaks can be switched off with
  the shield.
- **Global and per-site switches on top.** The switch for all blocking
  (decision 28, `ProtectionEnabled`) and the per-site switch
  (`ProtectionDisabledSites`) keep their meaning: off attaches nothing,
  whatever the categories say.
- **Only web pages.** Lists are attached for `http`, `https` and local
  file pages only; wong's own `wong://` pages and extension pages get none,
  so no filter list can hide or block part of a page wong itself shows
  (security review, "wong's own pages").
- **AdGuard syntax.** AdGuard Turkish uses extended CSS (`#$?#`) and
  HTML filtering (`$$`, `##^`) that the converter did not recognise as
  element hiding; read as network filters, its 50 `#$?#` lines became
  block rules. They are skipped now, like the other extended syntaxes.
- **Nothing waits forever.** When the queue runs empty, a category that
  is on but has no lists, no job and no failure (its first update was
  refused, or it was turned on while its update ran) is loaded from its
  current texts, so held pages are always released (security review M1).
- **Failures.** A category that cannot be used (refused, or not compiled)
  is left out and Settings says why; the others keep working. The shield
  then says that some categories could not be used, and the site panel
  lists only the categories that block (security review L3); it says
  protection could not start only when every category that is
  on failed.

### Migration

The new setting `BlockingCategories` holds the codes of the categories
that are on. Nobody has it before this version, and "not stored" means
the defaults, Ads and Trackers: exactly what wong blocked before.
`ProtectionEnabled` and `ProtectionDisabledSites` are read as before. The
first launch compiles Ads and Trackers once more (the identifiers
changed) and removes the old merged lists.

### The rule limit

WebKit refuses a list of more than 150,000 rules. The converter used to
stop adding rules at the limit, which dropped the end of the list: the
exceptions first. Now no rule is ever dropped:

- The converter keeps each kind's rules as runs of acting rules (`block`,
  `css-display-none`) and runs of exceptions (`ignore-previous-rules`)
  (`filter_converter::LayeredRules`).
- If a kind fits, it is one list as before.
- If not, the acting rules are shared out in order over several lists of
  that category, and **every part repeats every exception, at the same
  place relative to the acting rules**. An `ignore-previous-rules` rule
  only cancels earlier rules in its own list, so a part without the
  exceptions would block what they allow. With them, a load is blocked by
  the parts together exactly when the single list would block it: in both
  it is blocked when a matching acting rule has no matching exception
  after it, and each acting rule has the same exceptions after it in its
  part as in the whole list. The page-load exemptions of ADR 0035 (F25)
  are exceptions too, so pages and pop-ups stay as before.
- A category is **refused** with a clear message, instead of being cut,
  when its exceptions alone leave no room in a part, or when it would need
  more than four parts (600,000 rules, four times the largest list
  measured). Settings shows "Could not be used: …" under the category.
- Every bundled category fits one list per kind today; a test says so, so
  a refresh that needs a split is noticed (it costs compile time).

### A user-started update (decision 87/7B; clarifies decision 5)

Settings > Privacy > Filter lists has **Update Lists** (the lists of the
categories in use; all lists when none is on) and **Update All Lists**.
Nothing is ever downloaded unless the user presses one of them: no
schedule, no check at launch, no reminder.

**Requests** go through `own_requests`, wong's own request session:
https only; one fixed address per list, built into wong (`catalog`);
redirects followed only to https on the same host and port (`redirect_allowed`),
because CDNs may move a file within their host but a list must never come
from a server wong did not name; an ephemeral session with no cookie
store, no cache and no credential store, so no cookie, `If-None-Match` or
`If-Modified-Since` is ever sent; the User-Agent is just "wong" and
`Accept-Language` is "en" for everyone. Lists are
fetched one at a time. The request reveals the Mac's IP address and the
time to each list's host; DNS and the TLS handshake reveal the hosts'
names to the network; and which lists are fetched reveals which
categories are on (Update Lists fetches only theirs). Settings says so
in one sentence beside the buttons (security review).

**Safeguards.** A downloaded copy replaces the one in use only after
every check passes (`updater::check_download`, then the category's own
conversion and compile):

1. **Size**: at most three times the bundled copy and never more than
   20 MB; the download is cancelled at the cap.
2. **Header**: UTF-8 text whose first line is `[Adblock Plus` or a `!`
   comment, with a `! Title:` naming the expected list.
3. **Filter count**: within ±50% of the bundled copy's; and at most 20
   whole-site exceptions the bundled copy does not have.
4. **Conversion**: within the rule limit (split or refused, above).
5. **Compile**: WebKit compiles the category with the new copy. The
   compile runs beside the lists in use, which stay attached; pages are
   not held back.

A copy identical to the one in use is reported "Up to date" and not
compiled. Each request may take at most 120 seconds as a whole (and must not
stall for 20), and **Cancel** stops an update while lists download: the
request in flight is cancelled, nothing is tried or recorded, and every
list keeps its copy. Once all lists are in, the checked copies compile
(seconds) and cannot be cancelled (security review L1).

**Storage and rollback.** A copy that compiled but could not be written
to disk is in use until wong quits and Settings says it was not saved
(security review L4). Accepted copies are kept in
`~/Library/Application Support/wong/FilterLists/<list>.txt`, never in the
app bundle, written beside the old copy and renamed over it. That file is
always the last good copy: on any failure it is left as it is (or the
bundled copy stays in use when there is none) and `state.json` records
which list failed and why (`list_store::Refusal`). At launch an updated
copy is used only if its header still names its list and it is newer
than the bundled copy (by `Version`, else by its last-modified date);
an older one, left behind when a release brought newer lists, is
deleted. If a category does not prepare with an updated copy (after a
converter or WebKit change), wong deletes that copy and prepares the
category from the bundled one instead of leaving it unavailable
(security review M2). **Use Bundled
Lists** deletes the updated copies and compiles the categories in use
from the bundled ones, keeping the current lists attached meanwhile.

**Settings shows** each list's name, maintainer, licence, version and
last-modified date from the header of the copy in use, the bundled copy's
date, whether an updated copy is in use, how its last update ended, a
Homepage button, and the time of the last check.

**While protection is off.** Update Lists still converts and compiles
the new copies of the lists it fetched, even with the switch for all
blocking off or a category off: the user asked for the update, and the
compile is the last check before a copy is kept (step 5). The compiled
lists are stored, not attached; turning the category or protection on
later finds them ready. Skipping the compile would keep copies nothing
had checked (security review L6).

**Testing without the real servers.** A debug build started with
`--wong-test-filter-list-base=https://127.0.0.1:<port>/` fetches every
list from that local server; anything that is not https on `127.0.0.1` or
`localhost` is ignored. With `--wong-test-trust-certificate=` (ADR 0048)
wong's own request session accepts the test server's certificate too.
Both are `#[cfg(debug_assertions)]`, absent from release builds.

### Licences

- EasyList, EasyPrivacy, Fanboy's Social list and the EasyList
  annoyance splits: GPL-3.0 or CC BY-SA 3.0 (the easylist.to licence page
  their headers point to). EasyList Cookie's header says CC BY 3.0; for
  it both statements are recorded, in `filter-lists/README.md` and in
  Settings (corrected after security review L7: the first version gave
  every Fanboy-maintained list both).
- AdGuard Turkish: GPL-3.0. The licence text is
  `filter-lists/LICENSES/GPL-3.0.txt`; `scripts/bundle.sh` copies it, with
  `filter-lists/README.md` and the unmodified `adguard-turkish.txt`, into
  `wong.app/Contents/Resources/FilterLists/`, so the list, which is its
  own source, sits next to its licence (security review L8); the binary
  carries the same text.
- Settings > Privacy > Filter lists names every list with its maintainer,
  licence and homepage.

## Consequences

- Turning categories on and off is instant once each was compiled; the
  first use of a category waits for its compile (under a second for every
  optional category, measured below).
- Lists can be at most as fresh as the user wants, without wong ever
  contacting a server by itself.
- WebKit accepts selectors it cannot parse and silently drops the rule
  that carries them, so the converter checks selector shape itself (see
  "Measurements"). A selector that is well formed but unknown to WebKit
  can still cost its batch of up to 100 selectors.
- A category switched on or off reaches a page that is already shown at
  its next load: WebKit gives an open page the new lists' network rules
  at once, but its element hiding only when the page loads again.
- `CONVERTER_VERSION` is 3: everyone compiles Ads and Trackers once more.

## Measurements

See "Measurements (2026-11-19)" at the end, filled in from the release
build.

## Measurements (2026-11-19)

Release build, this Mac.

**Size.** The bundled list text grows from 3.56 MB (EasyList and
EasyPrivacy) to 5.96 MB (all nine lists). The release binary grows from
10.01 MB to 12.59 MB (+2.6 MB); compressed, as in the disk image, from
4.23 MB to 5.01 MB (+0.8 MB). The licence text and README in
`Contents/Resources/FilterLists` add 47 KB.

**Conversion per category** (wong's converter, bundled lists):

| Category | Network rules | Element hiding rules | Filters skipped |
|---|---|---|---|
| Ads | 52,948 | 5,862 | 703 |
| Trackers | 56,664 | 1 | 86 |
| Cookie notices | 2,114 | 7,431 | 110 |
| Social widgets | 659 | 2,747 | 52 |
| Annoyances | 1,698 | 5,034 | 968 |
| Turkish sites | 1,625 | 1,643 | 1,065 |

Converting takes 4 to 42 ms per category (release build).

**First-launch compile** (an empty rule list store):

| Categories on | Compile, one after the other | Total |
|---|---|---|
| Ads + Trackers (default) | 13.8 s + 13.7 s | 27.5 s |
| All six | 14.1 + 13.9 + 0.9 + 0.3 + 0.6 + 0.4 s | 30.2 s |

A later launch finds every list in WebKit's store: 167 ms for the first
category, under 10 ms for the others. Turning an optional category on for
the first time took 0.3 to 0.9 s; turning one off and on again compiled
nothing.

**What the update requests carry** (logged by the local test server): the
path, `Host`, `Accept: */*`, `Accept-Encoding`, `Connection`,
`User-Agent: wong` and `Accept-Language: en`. No cookie, no
`If-None-Match`, no `If-Modified-Since`. The system added the interface
languages as `Accept-Language` until the updater set a fixed value. A
redirect to another host (`127.0.0.1` to `localhost`) was not followed
and was reported as the 302 it was.

**Broken selectors.** WebKit compiled a hiding rule whose selector list
it could not parse and then hid nothing with that rule: a test copy with
one `##div[[` line made the other selectors of its batch stop working.
EasyList had 39 such lines (style rules written for other blockers, such
as `body {padding-top:0;}`). The converter now skips selectors that are
not well formed (unclosed brackets or quotes, braces, a dangling
combinator), so the "WebKit compiles the result" check is a last guard
rather than the one that catches these.

## Later changes

- **"YouTube ads" (decision 88, [ADR 0051](0051-youtube-ads.md)).** A
  seventh category, off by default. It is the first that is not made of
  filter lists: it brings two rule lists wong wrote in WebKit's own JSON
  (`Category::own_rule_lists`, compiled as they are, without the
  converter) and a page script on www.youtube.com and m.youtube.com,
  attached by `configure_for_page` together with the lists. It has no
  list address: "Update Lists" skips it; with it the only category on,
  "Update Lists" is off and fetches nothing (only "Update All Lists"
  fetches then), and Settings > Filter lists says it is updated with
  wong. The
  "Categories" table above lists the filter-list categories only.
