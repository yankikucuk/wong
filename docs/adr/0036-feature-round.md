# 0036: The feature round

Date: 2026-11-15
Status: accepted (project decision 57)

Five features the owner asked for, each with its security default decided
beforehand: where a choice had a safer and a more convenient side, the
safer one was taken. One section per feature: what it does, why the
default is the safer one, what is stored and where, and what was not
tried.

## Plain http: wong's own rule, with "Open Anyway"

**Before.** The packaged app had no rule of its own: macOS refused plain
`http://` sites (App Transport Security) and the tab said so (ADR 0033,
decision 54). A development build, a bare binary without an `Info.plist`,
loaded every http page. The system's rule also has holes a browser should
not have: it does not apply to addresses given as numbers or to names
without a dot, so `http://8.8.8.8/` opened in the packaged app without a
word.

**Now.** wong decides, in the same way in both builds
(`model/https_only.rs`, asked from `decide_navigation`). A navigation of
a tab's own page to plain http is cancelled before a request is sent,
unless the host is allowed. The tab then shows "This site has no secure
connection" with the address, what plain http means, and **Open Anyway**.

Allowed without asking, because no certificate anyone trusts can be had
for them and they do not leave the local network:

| Kind | Hosts |
|------|-------|
| This Mac by name | `localhost`, `*.localhost` |
| Bonjour names | `*.local` |
| IPv4 loopback | `127.0.0.0/8` |
| IPv4 private networks | `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` |
| IPv4 link-local | `169.254.0.0/16` |
| IPv6 loopback | `::1` |
| IPv6 unique local | `fc00::/7` |
| IPv6 link-local | `fe80::/10` |

An IPv4 address written inside an IPv6 one (`::ffff:192.168.1.1`) counts
as the IPv4 address. Not in the list, and so refused until allowed: names
of one word (`http://router/`), carrier-grade NAT addresses
(`100.64.0.0/10`), `0.0.0.0`, IPv4 addresses in unusual spellings
(`0x7f.1`, `2130706433`), and every public address.

**Open Anyway** allows that one host (any port; not its subdomains, not
its parent domain) for the running session and loads the address. The
list is kept in memory only: one for all standard windows, which ends
when wong quits, and one for each private window, which ends with the
window and knows nothing of the others. Nothing is written to disk, so
there is nothing to list in Settings and nothing to forget; quitting is
the way to take an allowance back.

**Why these defaults.**

- *Session only, not remembered.* A remembered exception would be a list
  of the insecure sites a person uses, kept on disk, and it would make an
  attack on the network easier later: once `example.com` is allowed for
  good, anything that can answer for it over http gets shown without a
  question. Asking once per session costs one click.
- *Per host, not per site.* Allowing `old.example` says nothing about
  `shop.old.example`. Measured: `http://neverssl.com/`, once allowed,
  sent the tab on to a subdomain of its own, and that navigation was
  refused and asked about again.
- *The link cannot be used by a page.* "Open Anyway" is a link to
  `wong://action/open-anyway`. The window answers it only when it is a
  click on a link, made in the frame of the same tab, while that tab
  shows wong's own explanation page for an address the rule refuses. A
  website cannot allow itself by navigating there, and a page in another
  tab cannot do it for it. The address carries no host: what is allowed
  is the host of the page that was refused in that tab.
- *Downloads count.* A link that would download over plain http from a
  host that is not allowed is refused in the same way, with the
  explanation in the tab.

**What stays WebKit's.** "Upgrade known hosts to HTTPS" stays on. Plain
http requests *inside* a page (pictures, scripts, frames) are not decided
by this rule; WebKit's mixed-content rules keep them out of secure pages.
On an http page that was let through they load, as on any http page.

**The system rule.** `packaging/Info.plist` now has
`NSAppTransportSecurity` > `NSAllowsArbitraryLoadsInWebContent`, so macOS
no longer refuses what wong lets through. The key covers web content
only; wong's own requests (live folders, GitHub) were https-only by their
own code and stay so.

**The explanation page is not a visit.** The page is HTML wong makes,
loaded with the refused address as its base, so the address field keeps
showing what was asked for. WebKit asks the navigation policy about that
load as well, with the same http address. The window marks the tab when
it loads the page, and the tab's next question, if it is for the same
scheme, host and port, is let through as the generated page; the mark is
used up by that one question and dropped at the next commit.

**The symbol in the address field.** An http page that was let through
shows the warning triangle (decision 56d) as before. The explanation
page does not: its address is the http one, but nothing was loaded from
there, and the triangle says that what is read and typed on the page
travels unencrypted. The same holds for every page wong shows in place
of an http address that failed (`model::connection_warning`,
`PageOrigin`). At first the explanation page showed the triangle too.

**Measured (2026-11-15, development build unless said otherwise).**

- `http://old.example/page?x=1`: the explanation, dark and light; loading
  the same address a second time is refused again.
- `http://127.0.0.1:8799/`: loads at once, with the triangle.
- A second, private window asked for the address just allowed in the
  standard window: refused there.
- With a copy of the development binary in a throwaway bundle carrying
  the new `Info.plist` (its own bundle identifier): `http://neverssl.com/`
  was refused, loaded after Open Anyway, and its move to a subdomain was
  refused.

**Not tried.**

- The real packaged app (`scripts/bundle.sh`), a server redirect from
  https to http, a pop-up window or a ⌘-clicked link to an http address,
  an http download link, and a website navigating to the action address.
  The last one is guarded in code and by review only.
- Whether a host on WebKit's upgrade list, asked for as `http://`, is
  seen by the policy as http (and so refused before WebKit can upgrade
  it) or already as https. Typed addresses without a scheme are not
  affected: they are opened as https.
- "Open Anyway" was pressed by a script in a temporary hook, never with
  the mouse or keyboard.

## Certificate details

**What it does.** wong shows the certificates a server presented, in a
panel of the shared kind (`certificate_panel.rs`):

- for any https page, from **Show Certificate…** in the site information
  panel;
- for a secure connection that failed, from **Show Certificate** on the
  "Can't connect securely" page. That page now also says what is wrong,
  one sentence per reason, and the panel repeats it.

The panel lists the chain, the site's own certificate first; clicking a
certificate shows its name, organisation (when it has one), issuer, first
and last day of validity (as `2026-11-15`, in UTC, the same in both
languages) and the SHA-256 fingerprint of the whole certificate.

**Where the data comes from.** WebKit hands over the trust object of a
connection: `WKWebView.serverTrust` for the shown page and
`NSURLErrorFailingURLPeerTrustErrorKey` in the error of a failed load.
`services/certificates.rs` takes the certificates' bytes out of it and
hashes them with the system's SHA-256. `model/certificate_info.rs` reads
the few fields from the bytes with a small DER reader of its own (tested
against a certificate made with OpenSSL) and names the problems.

**Why the reasons are worked out from the fields.** The system's error
code is coarse: "untrusted" covers a wrong host, a self-signed
certificate and an unknown issuer alike. Asking the system to evaluate
the trust again would give a finer answer, but an evaluation may contact
the network (revocation checks), and wong makes no request of its own.
So the reasons come from the certificate itself and the clock: expired,
not yet valid, made for other hosts (alternative names, `*.` covering
one label, IP addresses compared as addresses; the common name only when
there are no alternative names), issued by the site itself. Only when
none of these applies is the system's word passed on ("the issuer is not
one this Mac trusts"), or "macOS could not verify the certificate". A
revoked certificate, a weak signature or a broken chain is therefore
shown as one of those two general sentences.

**Display only (the safer default).** There is no way to accept a
certificate macOS refused: no button on the page, none in the panel, no
setting. The reader is not a validator, checks no signature and is never
asked whether a connection may proceed; that stays with the system and
WebKit. The "Show Certificate" link on the error page is answered only
as a click on that page in its own tab, like "Open Anyway".

**What is stored.** Nothing on disk. The chain of a failed connection is
kept in memory for the tab while it shows the explanation and dropped at
its next page or when it closes.

**Measured (2026-11-15, development build).** A local https server with
a self-signed certificate for another host: the page listed "for other
sites" and "issued by the site itself", and the panel showed the
certificate with the fingerprint `shasum -a 256` gives for its bytes
(dark and light). `https://example.com/`: the site panel's new row, and
the panel with a chain of four, the second one selected (dark), the
first (light).

**Not tried.** Expired and not-yet-valid certificates and an unknown
issuer on a real connection (unit tested only); a failure that carries
no certificates; a page loaded from the back-forward cache; clicking the
rows by hand (the panels were opened by a temporary hook).

## Per-site settings

**What it does.** The site information panel lists three things that can
be set for the shown site alone, and Settings > Websites lists every such
choice with Forget (`model/site_settings.rs`, `site_settings_views.rs`):

| Setting | Default for every site | A site can be set to |
|---------|------------------------|----------------------|
| Pop-up windows | blocked, unless the page opens one on a click | ask each time, allowed |
| Autoplay with sound | as Settings > Websites says (blocked) | allowed, blocked |
| JavaScript | on | off |

The zoom level per site existed before; it is kept as it was (per site,
not per origin) and is now listed in Settings with the others.

**Why these defaults.** Each default is what wong did before for every
site, and it is the safer side: no window without a click, no sound
without a click, nothing remembered. A site only gets more than that by
the user's own choice in its panel. Choosing the default again removes
the entry, so "Forget" and "back to the default" are one thing, and a
stored value that cannot be read (an unknown word, a choice the setting
does not offer) counts as the default, never as something wider.

**Per origin.** A choice is kept for scheme, host and port, like the
permission answers (ADR 0033): allowing pop-ups on `shop.example` says
nothing about `www.shop.example` or its http twin.

**Private windows.** A private window neither reads nor writes the
stored choices. Reading them would carry marks a site can notice
(scripts off, pop-ups allowed) from normal browsing into a private
session, as with Boosts (ADR 0033); writing them would record which
sites were visited. It starts every site on the defaults and keeps what
is changed in it in memory until it closes.

**How each is applied.**

- *JavaScript* through `WKWebpagePreferences.allowsContentJavaScript`,
  in the navigation policy, for a navigation of the tab's own page. The
  window now implements the policy method that carries the page
  preferences. wong's own scripts run in their own worlds and keep
  working. Changing the switch loads the page again.
- *Pop-up windows.* WebKit's switch for windows a script opens without a
  click (`javaScriptCanOpenWindowsAutomatically`) is off, as before, and
  is turned on for a tab only while it loads a site set to ask or allow
  (set before each page loads). With **allow** such windows open as
  tabs. With **ask**, WebKit reports the window and wong refuses it and
  asks ("Allow <site> to open a pop-up window?", with "Remember my
  decision"); with a yes, wong opens the address itself in a new tab.
  That tab is not the page's window: the asking page gets no handle on
  it, which is the safer of the two ways to open it and the only one
  possible, since WebKit wants its answer at once. WebKit's public
  interface does not say whether a click came before a script's
  `window.open`, so with **ask** every window a script opens is asked
  about; a link made to open in a new window is not. One question at a
  time: further windows are dropped while it is open.
- *Autoplay with sound.* WebKit reads
  `mediaTypesRequiringUserActionForPlayback` once, when a web view is
  made, and offers no public per-page switch. A tab whose committed page
  needs the other rule therefore gets a new web view in its place, made
  with that rule, and its history loads the page again: the path a
  sleeping tab already takes (`tab_sleeping.rs`). The rule stays WebKit's own,
  not a script's. The cost is one extra load when a tab enters or
  leaves a site with its own rule (and, since the same check now covers
  the setting for every site, once per open tab after that setting is
  changed). Not done for a page that answers a submitted form, because
  loading it again could send the form twice; the rule then applies
  from the tab's next page. A tab that is not shown is rebuilt asleep
  and loads when it is shown.

**What is stored and where.** `NSUserDefaults`, key `SiteSettings`: a
dictionary such as `"popups:https://example.com" = "allow"`, readable
with `defaults read`. Only choices that differ from the default are
there. Standard windows only.

**Measured (2026-11-15, development build, a local test page that
writes what happened).** Defaults: `window.open` at load gave null and
`play()` was refused. Site set to allow: the sound played without a
click after the tab was rebuilt, and the window opened as a tab. Site
set to ask: the question appeared and nothing opened. JavaScript off:
no script ran. A private window showed the defaults while the store
said otherwise. The site panel's rows and the list in Settings were
seen in dark and light.

**Not tried.** Every control with the mouse: the menus behind the
values, the switch, Forget, the question's buttons and its "Remember".
Changing a setting while the page is open (the stored values were
written before launch). Two tabs that share preferences because one
opened the other, on different sites. A form result page. Sites in
workspaces that are not shown.

## Custom search engines with keywords

> **Superseded in part (2026-11-18):** keywords were replaced by search
> shortcuts (decision 60d, [ADR 0039](0039-search-shortcuts.md)); stored
> keywords moved into shortcuts once, typed as `!keyword`. Added engines
> stay, as choices for the default engine, with a name and an address.

**What it does.** Settings > General lists the search engines the user
added and has **Add Search Engine…**: a name, an address with `%s`
where the words go, and optionally a keyword. In the address field,
`<keyword> <words>` searches with that engine; anything else goes to the
default engine, which can be a built-in one or an added one. The first
row of the suggestions ("Search for …") names the engine Return will
use and shows the words without the keyword.

**The checks (`model::search_engine::validated`).** An engine is added
only when:

- its address starts with `https://`. A search sends what the user
  typed; over plain http anyone on the network reads it, so there is no
  "add anyway";
- the address contains `%s` exactly once, and after the host. With `%s`
  in the host the typed words would choose which server they are sent
  to;
- the host is a plain name (no user name, no odd characters), and the
  address has no spaces or control characters;
- the name is not empty, not longer than 40 characters and not the name
  of another engine, built-in ones included;
- the keyword, when there is one, is a single word of at most 20
  characters that no other added engine uses.

The words are percent-encoded before they replace `%s` (everything but
letters, digits and `-_.~`), so they cannot add a parameter, leave the
path or bring a second `%s`. The same checks run again on what is read
from the settings: an engine edited by hand into something that does not
pass is dropped, and a default that no longer exists falls back to
DuckDuckGo.

**Nothing is fetched.** wong makes no request to any engine by itself:
no suggestions while typing, no icon, no check that the address answers
when the engine is added. An engine's address is loaded only in a tab,
when the user searches with it.

**Keywords are for added engines only.** The built-in engines have
none. A keyword alone, without words after it, is an ordinary search for
that word, and an address is still an address (`w.example`).

**What is stored and where.** `NSUserDefaults`: `CustomSearchEngines`,
a JSON text with name, address and keyword of each engine, and the
existing `SearchEngine` key, which holds `custom:<name>` when an added
engine is the default. Private windows use the same engines: they are
settings, not traces of browsing.

**Measured (2026-11-15, development build).** With two engines written
to the settings: the list in Settings (dark and light), `w tab
sleeping` in the address palette naming "Wiki" and showing "tab
sleeping" (dark and light), `tab sleeping` naming DuckDuckGo. The
dialog was opened by a temporary hook (dark and light).

**Not tried.** Typing into the dialog, the messages for a refused
engine on screen, Remove, choosing an added engine as the default in
the pop-up, and pressing Return on a keyword search (the address it
builds is unit tested).

## Minimum font size

**What it does.** Settings > Websites > Minimum font size: off (the
default), or any size from 9 to 24 points. Web pages then show no text
smaller than that (`WKPreferences.minimumFontSize`).

**How it is applied.** Every new web view gets the value when its
configuration is made. When the setting changes, the window sets it on
the preferences of every open web view, also in workspaces that are not
shown; WebKit lays the pages out again without a reload. When a page
commits, the value is set again for that web view, and to none when the
page is one of wong's own (`wong://`: the new tab page, history,
bookmarks), which are laid out for their own sizes.

**Defaults and limits.** Off by default: nothing changes for anyone who
does not ask for it. A stored value that is not a whole number from 9 to
24 counts as off (`model::minimum_font_size`), so a damaged setting
cannot blow pages up. The same value holds in private windows: it is a
setting about reading, it is not kept per site and says nothing about
what was visited. A page can measure its own text and so notice a
minimum; that is the price of the feature and one more reason it is off
by default.

**What is stored and where.** `NSUserDefaults`, key `MinimumFontSize`:
`off` or the number of points.

**Measured (2026-11-15, development build).** A local page with text at
6, 9, 16 and 32 pixels: unchanged with the setting off; with 18 points
set three seconds after the page had loaded, the 6 and 9 pixel lines
grew to the size of 18 without a reload. The pop-up in Settings, dark
and light.

**Not tried.** Choosing a size in the pop-up by hand (the setting was
changed by a temporary hook that calls the same code), tabs in
workspaces that are not shown, sleeping tabs after they wake, and how
wong's own pages look while a minimum is set: the new tab page was
opened, but the address palette covered it in the capture.

## Page context menu

**What it does.** A right click on a page shows wong's own items first
and then what is kept of WebKit's menu:

| Clicked | wong's items |
|---------|--------------|
| A link | Open Link in New Tab, Open Link in Background Tab, Open Link in Private Window; Download Linked File, Bookmark Link…, Copy Link, Share… |
| A picture | Open Image in New Tab, Save Image…, Copy Image |
| Selected text | Search with *engine* (the default one, also an added one), Copy |
| The page itself | Back, Forward, Reload; Bookmark This Page…, Save Screenshot…, Share…; View Page Source |

A picture inside a link gets both groups. A click in a text field gets
none of them: WebKit's editing items stay as they are.

**How.** WebKit has no public delegate method for the menu on the Mac.
What a view can do is override `NSView`'s `willOpenMenu:withEvent:`, so
every tab's web view is now a small `WKWebView` subclass
(`page_menu::PageWebView`) that hands the menu to its window before it
opens. WebKit names its items with identifiers
(`WKMenuItemIdentifierCopyLink` and so on); by those wong tells them
apart. What was under the pointer WebKit does not say, so a script in
wong's own content world (`assets/page_menu.js`, in every frame) reports
the link, the picture and the selection at each `contextmenu` event. The
report and WebKit's request for the menu leave the page's process in
that order, so the report is there when the menu opens; it is used for
one menu and only when it is at most two seconds old. Which items the
menu has is decided by a pure function, `model::page_menu::menu_entries`.

**What goes and what stays of WebKit's menu.**

- *Always taken out:* the items that act outside wong. "Open … in New
  Window" (link, picture, frame, media) would go around the tabs;
  "Download Linked File", "Save Image to Downloads" and "Download Video"
  would save without the download question; "Search with …" opens the
  system's search in another app; the Share item shares whatever was
  under the pointer. "Inspect Element", where WebKit offers it,
  stays only on a page that is inspectable (see "Developer tools and
  View Source").
- *Replaced by wong's own, once the click is known:* Open Link, Copy
  Link, Back, Forward, Reload.
- *Kept and renamed:* Copy and Copy Image are WebKit's items, which
  WebKit carries out, with wong's words on them, so the menu reads in
  the interface language.
- *Kept as they are:* everything else, in WebKit's order. That is Look
  Up, Translate, Speech, Services, spelling and grammar, Paste and the
  other editing items, and the controls of a video or sound. These come
  in the system's language.
- *In a private window* the two "Add to Quick Note" items go as well: a
  note would keep the page's address in another app.

**The safer defaults.**

- *Only web addresses are opened.* The open, download and bookmark
  items exist only for a link or picture whose address is `http` or
  `https`. A link to `wong://`, a local file, `javascript:`, `data:`,
  `blob:` or `mailto:` gets Copy Link and nothing else. The address is
  checked again when the item is chosen, and a new tab loads it the way
  a clicked link is loaded: the https-only rule and the blocking rules
  apply, and one of wong's own pages cannot open.
- *The report is not trusted.* It comes from wong's script, on a channel
  the page's scripts cannot post on, but what it carries (addresses,
  link words, the selection) is the page's. Addresses over 8,192
  characters or with control characters count as absent; the words are
  put on one line and cut (120 characters for a bookmark's name, 300 for
  a search).
- *Downloads ask.* Download Linked File and Save Image… go through the
  question every site's first download gets, asked about the site the
  tab shows, and the file is then fetched with that tab's cookies and
  listed with the window's downloads. A plain http address the
  https-only rule refuses is not fetched: it opens in a new tab, which
  explains and offers "Open Anyway".
- *Without a report, nothing is added.* On a PDF, or when the report
  did not arrive, wong does not guess: it only takes out the items that
  act outside it, and WebKit's Open Link, Copy Link, Back, Forward and
  Reload stay.
- *Private windows.* "Open Link in Private Window" opens a new private
  window from a standard one. In a private window it opens a new tab in
  that window, in its own store: another private window would not have
  the session the link may belong to, and nothing leaves the window.
- *A selection is searched with the default engine*, whatever its first
  word is; keywords are for what is typed into the address field.

**What is stored.** Nothing. The last report of each tab is kept in
memory until its menu opens or the tab closes.

**Measured (2026-11-15, development build, a local test page).** A real
context menu was not opened: it needs a click. Instead a temporary hook
dispatched `contextmenu` events from the page's own script and then
built the menu from a made-up WebKit menu carrying WebKit's identifiers.
Seen that way: the reports for a link (with its words), a picture inside
a link, a selection, the page, a text field, a link to `wong://` and a
link inside a frame; the item lists for each, as in the table; Back and
Forward off on a tab without history. Chosen by the hook: Open Link in
Background Tab (the tab appeared in the list), Open Link in Private
Window (a private window opened on the address) and Download Linked
File (the download question appeared).

**Not tried.** The menu itself, opened by a right click, was never seen:
that `willOpenMenu:withEvent:` is called for WebKit's menu, that the
report is there before it, and which items and identifiers this
system's WebKit really offers are from WebKit's source and from other
browsers that do the same, not from a look. Not tried either: choosing
any item with the mouse, Copy and Copy Image under their new names,
Save Image…, Bookmark Link…, Search with an engine, a finished
download, the menu on a PDF, in a link preview, in split view, and on a
page that shows a menu of its own.

**Not done.** A video or sound has no "Open in New Tab" or "Download"
item of wong's own; WebKit's were taken out with the others.

## Camera and microphone in use

**What it does.** While a page holds the camera or the microphone, its
tab shows it: a camera, a microphone, or both side by side, next to the
title in the tab's row, pill or pinned tile, and inside the address
field (before the shield) for the selected tab. The mark is red: with
the warning on an http page that has a password field it is the only
coloured mark of the interface besides site icons, because being
watched or heard must not pass for decoration. Its tooltip and spoken
label say what is in use and what a click does ("Camera in use — Stop
Camera").

A click on the mark stops everything that tab's page holds. The tab's
menu has **Stop Camera** and **Stop Microphone**, each only while that
device is held. Stopping takes the device away from the page
(`WKWebView.setCameraCaptureState` / `setMicrophoneCaptureState` with
"none"): the page's stream ends, and it has to ask again to capture
again, which goes through the permission question or the remembered
answer as before.

A tab whose page holds a device never goes to sleep, and "Put Tab to
Sleep" does nothing for it: sleeping would end a call.

**How.** WebKit keeps the state per web view (`cameraCaptureState`,
`microphoneCaptureState`: none, active, muted) and both are observable.
The window observes them with the title and the address and reads them
when it refreshes, so wong keeps no state of its own that could
disagree with WebKit's. What follows from the two states is a pure,
tested module (`model::media_capture`).

**The safer defaults.**

- *A paused capture counts.* "Muted" means the page still holds the
  device and can go on; the mark stays, and the tab stays awake.
- *An unknown state counts as capturing.* Should WebKit report a number
  wong does not know, the mark shows: showing a capture that is not
  there is the safer mistake.
- *Stop means stop, not pause.* wong never sets "muted" and never
  starts or resumes a capture; the only state it sets is "none".
- *The mark cannot be hidden.* It does not depend on a setting, and it
  stays in the address field while the address is edited.
- *Private windows* show it the same way.

**What is stored.** Nothing.

**Measured (2026-11-15, development build).** Capture cannot be started
without answering macOS's own camera prompt, so the live path was not
seen. With a temporary hook that makes `capture_of` report made-up
states: the marks for camera, microphone and both in sidebar rows,
pinned tiles and the address field (dark and light), and in the pills
and pinned pills of the top layout (dark). The hook also sent "stop"
for both devices to a page that captured nothing: WebKit took the call
without complaint.

**Not tried.** Everything live: that WebKit reports a real capture
through the two observed properties, that the mark appears and goes
with it, that Stop ends a real stream, what a page shows afterwards,
the muted state, a capture inside a frame, a capturing tab left alone
past the sleep time, a capturing tab in a workspace that is not shown
(nothing shows it there), and the tab menu's two items. A click on a
mark was not made.

## Share

**What it does.** **File > Share…** opens the macOS share picker
(`NSSharingServicePicker`) for the page the selected tab shows, pointing
at the top of the page. A page's context menu has **Share…** too: for a
link it shares the link, on the page itself the page, and the picker
points at where the click was. The picker and every service in it
(AirDrop, Mail, Messages, Notes, extensions the user installed) are the
system's; wong only decides what is handed over
(`model::page_share`).

**What is handed over.**

| Shared | Address | Subject for the chosen service | Heading in the picker |
|--------|---------|-------------------------------|-----------------------|
| A page, standard window | the page's | the page's title | the title |
| A page, private window | the page's | none | the address, short |
| A link | the link's | none | the address, short |

**The safer defaults.**

- *Websites only.* Share is offered for `http` and `https` addresses.
  wong's own pages have nothing to share, an empty tab neither, and a
  `file:` address is left out because a service would send the file
  itself. The menu item is switched off and the context menu has no
  Share… where it does not apply.
- *A private window shares the address and nothing else.* The title is
  what the history would have kept of the visit; a private window keeps
  no history, and so the title does not leave it either, neither as a
  subject nor as the picker's heading. A link is shared by its address
  alone in every window: its words are the page's, not the user's.
- *The system does not load the page again.* Handed a bare address, the
  picker fetches the page itself to show a title and a picture above its
  list. Measured: one request for the page with a link-preview user
  agent and three for icons, made by the system outside wong's tabs,
  without the blocking rules and without the private window's store.
  wong therefore hands over the address together with a heading and a
  picture of its own (`NSPreviewRepresentingActivityItem`: the title or
  the short address, and the site icon the window has, else a globe).
  With that the picker made no request.
- *WebKit's own Share item is not shown* in the context menu (see "Page
  context menu"): it shares whatever is under the pointer, the selected
  text or a picture included, and takes no account of private windows.

**What is stored.** Nothing. The picker and its delegate are kept in
memory until the next one replaces them.

**Measured (2026-11-15, development build, a local server that logs
requests).** File > Share… was run by a temporary hook, not from the
menu. The picker appeared at the top of the page with the system's
services, headed by the page's title in a standard window (dark and
light) and by the short address in a private one. The server saw the
second request for the page with a bare address and none with wong's
heading and picture.

**Not tried.** Choosing a service: that it gets the address, that Mail
or Messages take the subject, and that no service loads the page for a
preview of its own once it is chosen (what a service does with an
address is the service's). Share… in the context menu, with its picker
at the click; a page whose site icon wong has; File > Share… from the
menu bar with the mouse.

## Developer tools and View Source

### The Developer switch

**What it does.** Settings > General > Developer has one switch, "Let
Web Inspector look into pages", off by default. While it is on, the web
views of standard windows are inspectable (`WKWebView.isInspectable`):
Safari's Web Inspector can attach to a page from Safari's Develop menu
(the entry for this Mac, then wong), and so can any other tool on this
Mac that speaks WebKit's inspection protocol. Open tabs follow the
switch at once, also those of workspaces that are not shown.
Extension pages follow it too (`WKWebExtensionContext.isInspectable`,
added 2026-11-18 for decision 76): the background or service worker,
the popup and the options page of every loaded extension appear under
wong in the Develop menu while the switch is on.

**No inspector window of wong's own.** WebKit's public interface lets
an app allow inspection; it has no call to open an inspector and no
context menu item for it. Measured: with `isInspectable` on, WebKit's
"developer extras", which put Inspect Element into the page menu, stay
off. Switching them on, or opening the inspector directly, takes
private interfaces, which wong does not use. So there is no "Show Web
Inspector" in the View menu and no "Inspect Element" of wong's in the
page menu: a menu item that cannot do what it says would be worse than
none. The note under the switch says how to get to the inspector from
Safari and that wong has no window of its own for it. Should WebKit
offer its own Inspect Element item on a system set up for it, wong
keeps that item on inspectable pages and takes it out everywhere else.

**The safer defaults.**

- *Off by default,* and the setting is kept only while it is on.
  An inspectable page can be read, scripted and watched by other
  software on the Mac: wanted by someone building a site, a hole for
  everyone else. The note under the switch says so in plain words.
- *Private windows are never inspectable,* whatever the switch says
  (`model::developer_tools`). A private window's pages, cookies and
  requests stay out of other tools' reach.
- *Development builds are no exception.* Until now a development build
  made every web view inspectable; it follows the switch like the
  packaged app.

**What is stored.** `NSUserDefaults`, key `DeveloperTools`: `on`, or
absent.

### View Page Source

**What it does.** **View > View Page Source** (⌥⌘U) and the item of
the same name in a page's context menu open the page's source in a new
tab next to it: the text in the system's monospaced font beside line
numbers, under a quiet bar that names the address and the number of
lines, in the round's colours (a private window's in a private window).
It needs no Developer switch.

**Where the text comes from.** From the document the tab already
shows: a script in a content world of wong's, which the page cannot
see, returns the doctype and the root element as text
(`model::page_source`). No request is made, so the site learns nothing
and a page behind a form or a login shows what the tab has. The price
is that this is the document as it is now, after the page's scripts
changed it, and written out again by WebKit: not byte for byte what the
server sent. A plain text or JSON address shows the small document
WebKit wraps it in.

**How it is shown.** By one of wong's own pages, `wong://source/`,
served like the history page. The source is kept in memory for the tab
that shows it and for no other; the page is made of escaped text and
one style sheet link. Its content security policy is narrower than the
other internal pages': `default-src 'none'; style-src 'self'`. Nothing
in the source runs or loads, whatever it contains.

**The safer defaults.**

- *Read-only, no scripts.* The page has none and its policy allows
  none.
- *Not recorded.* `wong://` pages never enter the history. The source
  tab is not saved with the session and not kept for Reopen Closed Tab
  either: its text is in memory only, so there would be nothing to come
  back to. A tab that slept keeps its source.
- *Only real pages.* Websites and local files. Not wong's own pages,
  not an empty tab, and not a page wong made in a site's place (an
  error explanation, the reader).
- *Bounded.* Beyond 4 MB the text is cut at a line end and the bar
  says so.
- *Private windows* keep the source in memory like everything else;
  it is gone with the tab.

**What is stored.** Nothing on disk.

**Measured (2026-11-15, development build).** The switch in Settings >
General, off (dark) and on (light). With a temporary hook: a web view
was not inspectable with the switch off, was with it on, and was not
in a private window with it on; the developer extras were off in all
three. View Page Source, run by the hook, opened the source tab for a
local test page (dark) and in a private window (light, its colours);
the test server logged the page's one request and no second one.

**Not tried.** Attaching Safari's Web Inspector to a page with the
switch on (it needs Safari's Develop menu and a click), flipping the
switch by hand and its effect on open tabs, the menu items with the
mouse or ⌥⌘U, a very long page, a page whose scripts are switched off
for its site, a local file, a page inside a frame (the tab's main
document is what is shown), and a source tab after sleeping.

## Small fixes after the first five features

- **The warning triangle only where something was loaded.** See "The
  symbol in the address field" above.
- **"Open in Default App" is answered like the other action links.**
  The link on the "can't show this file" page
  (`wong://action/open-in-default-app`) was answered for any navigation
  to that address in a tab showing such a page. It is now answered only
  as a click on a link, made in the frame of the same tab, while that
  tab shows the explanation page: the rule "Open Anyway" and "Show
  Certificate" already had. What it could do was small (open the tab's
  own unsupported file in its app), but a page has no business
  triggering it.
- **Dialog forms are as high as their rows.** The label and control rows
  wong puts into alerts (`library_dialogs::form`) were given 30 points a
  row, which a third field did not fit in; the search engine dialog
  corrected the height itself, the live folder and workspace dialogs did
  not. The form now takes the height its rows ask for.

## Fixes before the last two features

- **Private windows never use stored permission answers.** A private
  window did not store an answer to a camera, microphone, location or
  download question, but it read the ones standard browsing had stored:
  a site allowed there got the camera in a private window without a
  question, and one refused there was refused silently. Either way the
  site could tell what the person had answered outside the private
  window, which links the two. Now the rule is one pure function
  (`model::site_permissions::answer_for_window`, tested): a private
  window gets no stored answer and does not read the list; it asks
  every time. The site information panel of a private window follows
  the same rule and shows "ask each time" with no **Forget**.
  *Not done:* holding an answer for the lifetime of the private window.
  It would be safe (memory only, per window), but asking again is the
  simpler rule and the one the README already promised.
- **"Remember my decision" is the round's switch.** The permission
  questions used the alert's own suppression checkbox, which fills with
  the system accent. They now carry `design::dialog::switch_row` in the
  alert's accessory view, as the Clear History dialog does. A private
  window's question has no such row.

**Seen on screen.** With a temporary hook that made a page start a
download: the question in a standard window with the switch on (dark),
and, with a stored "allow" for that origin, a private window still
asking, without the switch (light). **Not tried:** answering a
question (it takes a click), and the camera, microphone and location
questions, which are the same alert with other words.

## Downloads: pause and resume, and where files go

**Pause and resume.** A running download's row (downloads panel and
library list) has a pause button beside the stop button; a paused one
shows "Paused" with how far it was and a resume button. Which buttons a
row has is a pure rule (`model::download_rules::controls`, tested).

- Pausing is `WKDownload.cancel` with a block that receives resume data.
  With data the download is paused; without it (measured with a local
  server that ignores `Range`) it is listed as failed with "Could not be
  resumed", because a paused row that can never go on would mislead
  (`download_rules::stage_after_pause`).
- Resuming is `WKWebView.resumeDownloadFromResumeData`, in the web view
  the download started in while that tab is open (so the request uses
  the same cookies and data store), else in the shown tab of the window
  that lists it. WebKit asks for the destination again; wong answers
  with the file the download began, and WebKit appends to it. Measured:
  a 4 MB file paused at 20 % and resumed was requested again with
  `Range: bytes=819200-` and came out byte for byte the same, with the
  quarantine attribute.
- **Resume data lives in memory only.** It holds the address and where
  the half file is; written to disk it would be a record of a download,
  which wong does not keep (ADR 0006). So a paused download ends when
  wong quits, and closing a private window stops its paused downloads.
- **Quitting asks once** (`applicationShouldTerminate`) when anything
  is running or paused, saying that those downloads stop. "Quit" stops
  them and removes their unfinished files; "Cancel" keeps wong open.
  Downloads of a private window that was closed while they ran count
  too.
- **Unfinished files are removed.** Measured: WebKit leaves the part it
  received at the destination, also after a plain cancel. That was true
  before this round (the old comment said WebKit removed it): a stopped
  download left a half file that looked whole, and the next download of
  that name became `name (2)`. Now stopping a download, a pause that
  yields no resume data, closing a private window with a paused
  download, and quitting all remove the partial file. A "finished" that
  WebKit still reports for a download the user stopped is ignored.

**Where files go.** Settings > General > Downloads.

- *Save downloads to:* `~/Downloads` unless a folder was chosen. The
  choice is stored as a plain absolute path (`DownloadFolder`; wong is
  not sandboxed, so no security-scoped bookmark is needed) and only
  while it differs from the standard folder. Anything stored that is
  not an absolute path counts as "not chosen". At download time a
  missing folder is created; if that fails the file goes to
  `~/Downloads` and the row says "Saved to Downloads"
  (`download_rules::save_folder`, tested with the file system check
  passed in).
- *Ask where to save each file:* off by default, and the key
  (`AskWhereToSave`) exists only while it is on. When on, a save panel
  opens in the folder above with the sanitised name filled in, before
  WebKit gets a destination. The answer's name is sanitised again and
  made unique like any other, so the rules do not depend on where the
  file goes. A file the user agreed to replace in the panel is moved to
  the Trash first: "never overwrite" holds, and nothing is lost if the
  agreement was a slip. Cancelling the panel cancels the download and
  takes it off the list. The panel is the system's and is not restyled
  (as the other system panels are not); `services::downloads` asks for
  it through a registered function, since a service shows no windows.
- *The site question stays in front* (decision 53b): the folder and the
  save panel come only after the site may download.
- *Quarantine and names* are applied where the file ends up, whichever
  folder that is.
- *Private windows:* same rules. Their list ends with the window, the
  quarantine record leaves out the addresses (as before), and the folder
  AppKit remembers for save panels (`NSNavLastRootDirectory`) is put
  back to what it was when a private window's panel closes, so the next
  panel does not open where a private file went. The panel always opens
  in the folder from Settings in any case.

**Seen on screen** (all with a temporary hook that started, paused,
resumed and stopped downloads from a local slow server, into a throwaway
home): a paused download in the downloads panel (dark); a running
download with its pause and stop buttons in the library list (light); a
failed "could not be resumed" row in the library (light); the question
before quitting (light); the Downloads rows in Settings > General with a
chosen folder (light); "Saved to Downloads" after a folder that cannot
be made (dark); the save panel with the name and folder filled in
(dark). Read back from the hook's log and the disk: the resumed file
whole, a chosen folder created, the fallback, partial files gone after
stop and after "stop all", a name with a leading dot and a colon made
safe after the panel's answer, a cancelled panel leaving no row and no
file.

**Not tried.** Every button with the mouse (pause, resume, stop,
Choose…, Use Downloads, the switch); answering the save panel by hand
(a stand-in answered for it; the system panel could not be confirmed
without input), and so replacing an existing file through it (the move
to the Trash) and whether AppKit's remembered folder really is put back
after a private window's panel; the panel as a sheet (the test window
was not in front, so it opened on its own); "Quit" and "Cancel" in the
question; resuming after the original tab was closed; a download paused
in a container workspace; a server whose file changed between pause and
resume; a very large file.

## Tab preview on hover

**What it does.** Resting the pointer for half a second on a tab's row,
pill or pinned tile, other than a tab that is on screen, shows a card
of the floating family (floating colour, hairline, shadow) beside the
row in the sidebar and under the pill with tabs on top: a picture of the
page, the title (two lines at most) and the host. A tab titled by its
host says it once. Settings > Tabs > "Show tab previews on hover", on by
default; the key (`TabPreviews`) exists only while it is off.

**The rules** are pure (`model::tab_preview`, tested): a preview may
show, and stay, while previews are on, the tab is not shown (selected
or a pane of the shown split), the pointer is on the tab's row and no
mouse button is down.

- *The picture* is `WKWebView.takeSnapshot` with a width of 280 points,
  asked for when the card opens. It works for a tab that is not in the
  window (measured). It fills the card's width; a page taller than
  three quarters of its width shows its top.
- *Never wake a sleeping tab.* A sleeping tab's card has the title and
  the host and no picture.
- *Nothing is kept.* The picture is the contents of one layer in the
  card. There is no cache, no file and nothing shared between windows,
  so a private window's page cannot turn up in anything shared, and the
  picture is gone when the card closes.
- *Reduce Motion:* the card appears at once instead of fading in
  (`tab_preview::fade_seconds`).
- *Why a watch timer.* The tab list is rebuilt from the model on every
  change, and a rebuilt row under a pointer that does not move sends no
  "left" message. While a card is up, the rule is asked again five
  times a second (and when the row reports that the pointer left), so
  the card goes when the pointer leaves, a button is pressed, the tab
  is selected or the setting is switched off.

**Seen on screen** (a temporary hook stood in for the resting pointer:
it started the hover and answered "the pointer is on the row"): the
card with the picture of an awake tab in the sidebar (dark and light)
and under a pill with tabs on top (light); the card of a sleeping tab
without a picture in a private window, in its colours (dark); the
switch in Settings > Tabs (dark).

**Not tried.** A real pointer: the half second, the card going when
the pointer leaves or a button goes down, hovering a pinned tile or a
tab in a folder, and a card near the window's lower edge. Reduce Motion
(the rule is tested; the system setting was not changed). The card
while the tab list is being rebuilt by a loading page.

## Moving tabs between windows

**What it does.** A tab dragged out of the sidebar or the tab strip and
let go outside its window moves: over another browser window of wong
into that window, over anything else (the desktop, another app) into a
new window whose corner is at the drop point. Menu equivalents: the
tab's menu has **Move to New Window** and the Window menu **Move Tab to
New Window** (the shown tab); the latter is a command with a name, so
the shortcut editor and the address field's command list find it. No
default shortcut.

**The rules** are pure (`model::tab_moves`, tested):

| Question | Rule |
|----------|------|
| Which tabs may leave | Any but pinned tabs and Essentials: a pin is a place in its window's grid, an Essential belongs to its workspaces. |
| New window | Always of the tab's kind. Not for the window's only tab (it would be the same window again). |
| Another window | Only of the same kind: standard to standard, private to a window with the same private data store. The window's only tab may go; its window then closes as when its last tab is closed (or shows its next workspace with tabs). |
| What travels | The web view with its page when the page is loaded and the target gives its tabs the same data store; else the address. |
| Where it lands | At the place in the tab list it was dropped on, never among the pinned tabs; at the end when dropped elsewhere on the window or moved by a menu. It is selected and its window comes to the front. |
| Dropped on a wong window without tabs (Settings) | Nothing happens. |

- **The page moves as it is.** The web view is taken out of the old
  controller (`unwire_web_view`: delegates, observers and everything
  the window kept about the tab) and wired to the new one
  (`wire_web_view`). Nothing reloads: measured, text a script had put
  into the page was still there after the move, in a new window, in
  another open window and in a private window. The script message
  handlers already find a web view's window by asking every open
  window, so they follow by themselves. The tab's own name, its sound
  state (so a muted tab can be unmuted in the new window) and the site
  icon the old window had loaded come along.
- **When only the address moves.** A sleeping tab (it is not woken for
  the move; its address is opened in the target), wong's own pages and
  pages wong generated in the tab (the new tab page, the reader, an
  explanation page, a source view), and a tab going to a window whose
  shown workspace uses another container: a web view cannot change its
  data store, and keeping the old container's cookies in a workspace
  of another container would break what containers are for. The
  address is opened in the target and the original tab closed, without
  being added to the closed-tabs list.
- **A new standard window** shows the workspace the tab came from, so
  the store matches and the page itself moves.
- **Private windows.** A private tab's new window is created with the
  data store of the window it came from, so the page stays signed in
  and can move as it is. This is the one case where two private
  windows share a store; windows opened with New Private Window still
  never do. The new window has its own downloads list, its own
  "Open Anyway" hosts and its own per-site choices, like any private
  window. The store lives as long as one of its windows.
- **Folders, splits, selections.** The tab leaves its folder; it leaves
  its split view, which ends when fewer than two panes remain; a
  selection of several tabs is not moved together, only the dragged
  tab.
- **Why not a drag session with a picture of the tab.** Reordering a
  tab was already a mouse-tracking loop on the title button; the drop
  outside the window is decided at the end of the same loop from the
  window under the pointer
  (`NSWindow.windowNumber(at:belowWindowWithWindowNumber:)`), so the
  two cannot disagree. No picture of the tab follows the pointer
  outside the window; the row stays dimmed until the button is let go.

**Seen on screen and read back** (with a temporary hook that called
the move methods; captures in dark): a tab moved to a new window with
its page state, the old window showing its next tab; a tab moved into
another open window at the first place of its list, selected; a private
tab moved to a new private window, both windows reporting the same
store; a sleeping tab moved as an address and loaded in the new window;
a drop at a screen point outside every wong window opening the new
window with its corner there (moved by the system to fit the screen); a
move between a standard and a private window refused in both
directions.

**Not tried.** The drag itself: dragging a tab out of the list, the
drop on another window's tab list at a place between two rows (the
place was given by the hook), the drop on Settings, and a drop on a
window of wong that another app's window covers. The two menu items
with the mouse. Moving a tab that plays sound, one that uses the
camera, one in a folder or a split view, and a tab between workspaces
of different containers (the rules are tested; the paths are the ones
closing and opening a tab use). Web extensions being told of the move
(they hear a tab closing and one opening). Light appearance for the
moved windows (nothing new is drawn by a move).

## Hands-on check (2026-11-15)

Everything above had been looked at through captures only. This pass used
the keyboard, the pointer and the camera on a development build with a
throwaway home.

Tried and working:

- The page context menu opens as wong's own on a real right click, on a
  link, an image and the page. Open Link in New Tab and Open Link in
  Background Tab did what they say.
- A live camera and microphone capture: wong's question, then the marks in
  the tab row and in the address field; a click on the mark ended both
  tracks and the marks went away.
- With the Developer switch on, Safari's Develop menu lists wong's pages
  under this Mac. The inspector itself was not opened.
- The hover preview card, Clear, Reopen Closed Tab, opening and closing the
  library, Command-W closing Settings, and dragging a tab out of the window
  into a window of its own.

Faults found and fixed in this pass:

- **A crash.** Leaving a tab row with the pointer while the list changed
  (for example on Clear) ended the app. The hover notice was sent with
  `performSelector:withObject:` and its result taken as an object, but the
  handlers return nothing, so whatever was left in the return register was
  retained. The notice is now sent directly; the same mistake in the tab
  title button's action was corrected.
- Back and Forward in the page menu looked available when they were not:
  WebKit's menu does not ask its items' targets, so wong sets the state
  itself.
- A tab's title showed as a tooltip on top of its preview card; the tooltip
  now shows only while previews are off.
- Reopening a closed tab from an empty new tab left the floating address
  bar over the page that came back.

Still not tried by hand: the other items of the page menu (private window,
bookmark, save image, search, share, view source), pause and resume buttons
and the save panel, the panels' controls, the Settings cards, closing the
last tab of a workspace, cancelling a download, a cold launch from a link,
and moving a tab into another window by dropping it there.

## A secure connection that brings no certificate (decision 67(b), 2026-11-18)

**What was seen.** On `expired.badssl.com` (and `wrong.host`,
`self-signed`, `untrusted-root`) the "Can't connect securely" page listed
no reason and offered no Show Certificate.

**Why.** No certificate ever reached wong. The network this Mac is on
puts a filter in front of every `*.badssl.com` host: port 443 answers
with a plain `HTTP/1.1 307` (`Via: 1.0 middlebox`) to the provider's
block page instead of a TLS handshake. WebKit reports
`NSURLErrorSecureConnectionFailed` (`-1200`) over the TLS status `-9836`
("bad protocol version"), with no trust object and no certificates in
the error, so there was nothing to read reasons from and nothing to
show. Where a server does send a certificate, capture already worked:
the error then carries both `NSURLErrorFailingURLPeerTrustErrorKey` and
`NSErrorPeerCertificateChainKey` (code `-1202`), the page names the
problems and Show Certificate opens the chain. The page was right not to
offer a certificate; it was wrong to say nothing.

**Now.**

- When a secure connection fails without a certificate, the page gives
  one reason in the card, from the TLS status
  (`model::certificate_info::missing_certificate`, read by
  `services::certificates::tls_status` from the underlying
  `NSOSStatusErrorDomain` error or CFNetwork's stream error code):
  "No certificate arrived: something answered without a secure
  connection, such as a filter on this network or a server with an
  outdated protocol" for `-9836` and `-9847`, else "No certificate
  arrived: the connection ended before the server sent one". Show
  Certificate is still offered only when there is a chain.
- `chain_in_error` also reads the bare certificates
  (`NSErrorPeerCertificateChainKey`) and looks through underlying errors,
  so a chain a later system keeps elsewhere in the error is still found.
- Nothing about the policy changed: the page and the panel only show,
  and no certificate macOS refused can be accepted (decision 57).

**Measured (development build, dark).** The four badssl.com addresses
show the "something answered without a secure connection" reason and no
Show Certificate. `https://expired-rsa-dv.ssl.com/` shows "The site's
certificate expired on 2016-08-02" with Show Certificate, and the panel
lists its chain. Local https servers on `localhost` with throwaway
certificates show "issued by the site itself" (self-signed), "for other
sites, not for localhost" (a certificate for `wrong.host.example`), "the
issuer is not one this Mac trusts" (a local root) and "expired on
2025-04-12" (an expired leaf from that root), each with Show Certificate.
The panel showed the three-certificate chain of `expired-rsa-dv.ssl.com`
(valid 2016-08-01 to 2016-08-02) and the two-certificate local chain,
each with its reason at the top. The panels were opened by a temporary
hook that was never committed; no pointer or key events were sent,
because the person at the Mac had another app in front.

**Not tried.** badssl.com's own certificates from a network without the
filter; a server that really speaks only an outdated protocol (it gives
the same status, so the same sentence).

## Later changes (2026-11-20)

- **Pop-ups after a ⌘-click (2026-11-20).** A `window.open` from a page's
  ⌘-click or middle-click handler now opens behind the shown tab, and a
  script navigation (`location.href = …`) within one second of such a
  click goes to a background tab too (`model::modified_click`,
  `browser_window/modified_clicks.rs`; ADR 0002, "Later changes").
- **No alerts any more.** The forms and switch rows this record puts
  into alerts (`library_dialogs::form`, `design::dialog::switch_row` in
  an alert's accessory view) are shown in wong's own dialog window since
  ADR 0043 (`design::dialog_window`); the permission questions use
  `Dialog::new` (`page_dialogs.rs`).
