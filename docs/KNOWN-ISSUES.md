# Known issues

Things found but not fixed yet, and what was built but not yet tried by
hand. Each entry says how and when it was found. Entries are grouped by
the round that found them; an entry that is later fixed moves to
[Resolved](#resolved) at the end, with the date and what fixed it.

Last checked against the code: 2026-11-20 (main at 9c85782).

- **"Show in Finder" loses files that were moved.** The downloads menu
  remembers where a file was saved. If something moves it afterwards (for
  example a folder organiser sorting ~/Downloads), revealing it does
  nothing. Found 2026-11-13 during the accessibility test round; kept as is
  (decided 2026-11-13: the owner's Mac moves downloads by file type).
- **Bookmark drag and drop is untested.** Moving bookmarks by dragging on
  `wong://bookmarks` is covered by the library and route tests, but the
  HTML drag itself has not been exercised; accessibility tooling cannot
  drive it.
- **Camera/microphone and location "Ask" not tried end to end.** The decision logic
  and storage are unit tested, but the full flow needs a person: WebKit
  first shows macOS's own camera prompt for the app, which the automated
  test could not answer on the owner's behalf. To try it, open the packaged
  app (not `cargo run`, which makes macOS ask on behalf of Terminal), visit
  a page that calls `getUserMedia`, answer macOS's prompt, then wong's.
  For location, first set Settings > Privacy > Location to Ask. Verified
  automatically: location is refused without any prompt by default.
- **Some extension features are missing.** Native messaging (talking to a
  helper app) and Safari's `.appex` extensions are not supported yet.
  (Options pages and new windows were added later on 2026-11-13.)
  Found 2026-11-13 while building web extensions; left for later.
  Since 2026-11-18 every native message is refused after one second
  instead of at once (`ui::extensions`, `NATIVE_MESSAGE_REFUSAL_DELAY`):
  extensions that poll their helper app in a loop no longer spin.
- **Bitwarden cannot copy to the clipboard.** Extension pages carry the
  Safari user agent (2026-11-18), so Bitwarden's Chrome and Firefox builds
  run their Safari code path. Its background starts and its popup opens
  (checked with the official 2026.10.2 builds; signing in and autofill
  were not tried). That path copies and reads the clipboard and opens its popup from a
  page through Bitwarden's Mac app, over native messaging, which wong
  refuses. Its copy buttons should therefore do nothing (read from its
  code, not tried). A fix would be
  a small built-in answer to those Bitwarden messages; not decided.
- **Muting a tab does not reach every sound.** WebKit has no public mute
  for a web view, so wong mutes the page's `<audio>` and `<video>`
  elements from a script (ADR 0010). Sound made with the Web Audio API,
  by audio elements never added to the page, or inside shadow roots is not
  muted and does not show the speaker. Found 2026-11-13 while building
  pinned tabs and mute; would need a public WebKit API.
- **No picture-in-picture for videos.** WebKit on macOS refuses it in
  third-party apps (`NotSupportedError`), and the switch that allows it
  (`allowsPictureInPictureMediaPlayback`) is public on iOS only; on the Mac
  it is a private preference, which wong does not use (ADR 0010). Found
  2026-11-13 with a local test page; revisit when a macOS SDK makes the
  setting public.
- **"Make wong the Default Browser" not pressed yet.** The state shown in
  Settings and the rules behind the button are unit tested, but the button
  was never pressed during development because it would change the
  owner's default browser. To try it, open the packaged wong.app, press it
  in Settings > General and confirm macOS's question. Added 2026-11-13.
- **Extensions only see the shown workspace's tabs.** Tabs waiting in other
  workspaces are not reported to web extensions until their workspace is
  shown. Found 2026-11-13 while building workspaces (ADR 0012).
- **Whole-page screenshots stop at 14,400 points.** They are drawn from the
  page's one-page PDF, and a PDF page cannot be taller. Very long pages are
  cut there; the visible-area screenshot is not affected. Found 2026-11-13
  while building screenshots (decision 39).
- **Folders cannot be dragged as a whole.** Tabs can be reordered inside a
  folder and around it, but moving a folder means moving its tabs. Folders
  also show only in the sidebar layout. Found 2026-11-13 while building
  folders (ADR 0016).
- **A local page can only reach files in its own folder.** wong grants
  read access to the opened file's folder (ADR 0031), so pictures or
  style sheets in a parent folder (`../style.css`) do not load, and links
  to files elsewhere do not open from the page. Open them with File >
  Open File… instead. Noted 2026-11-13 (decision 48).
- **AVI and MKV do not play.** macOS has no decoders for them (DivX and
  Xvid, the Matroska container); the tab offers the file's default app.
  Playing them would need a bundled decoder library such as FFmpeg, which
  is the owner's call (ADR 0031). The "Open in Default App" button was not
  pressed in testing because it launches another app on the owner's Mac.
  Noted 2026-11-13 (decision 48).
- **A sleeping local file tab loses its back and forward history.** When
  it wakes it loads the file afresh, because a restored history does not
  grant read access again. Noted 2026-11-13 (decision 48).
- **Toolbar and menu symbols are sized by AppKit.** They keep
  `NSImage::imageWithSystemSymbolName` without a point size, because
  toolbars and menus scale their images themselves; only symbols in
  wong's own views use `symbol_size` (ADR 0030). Noted 2026-11-13.

### From the Quiet Graphite round (decision 55, ADR 0034)

- **The rebuilt sidebar was only looked at, not used.** Steps S2 and S3
  were built while the owner was using the Mac, so nothing was clicked or
  typed. Seen in window captures, dark and light: the header, the address
  field, the pinned grid with the active tile, the tab and bookmark rows,
  the footer, Compact density and the top layout. Not yet tried by hand:
  **Clear** (button and Window > Clear Tabs) and Reopen Closed Tab after
  it, the workspace marks' menus, rows and tiles under the pointer, the
  icon rail, the floating sidebar of compact mode, the library and
  downloads buttons, and the address field's accent outline and caret
  while typing. Which tabs Clear closes is unit tested
  (`model::tab_list`). Noted 2026-11-15.
- **The one-panel address palette was only looked at, not used.** Step
  S4 was checked in window captures (dark and light) with text put into
  the field by a temporary hook, not by typing. Not yet tried by hand:
  typing letter by letter, ↑ ↓, Enter, ⌘Enter, Esc, a click on a row
  (the rows are in the browser window now, not in a separate panel, so
  the click must leave the keyboard in the field), a click on the dimmed
  page, a list too long for the room under the input row, and the list
  under the sidebar's field edited in place. Noted 2026-11-15.
- **Private windows and the icon cache were only looked at.** Step S5
  was checked in window captures (dark and light); private windows were
  opened by a temporary hook, not from the menu. Not yet tried by hand:
  File > New Private Window and ⇧⌘N, typing in a private window,
  Customise's switches on the new tab page, and the three ways of
  clearing website data (Settings > Privacy, Clear History, the site
  panel) removing the cached icons. Seen: icons written for bookmarked
  sites and open tabs, and removed at the next launch once no tab used
  the site. Not observed: removal within 30 seconds of closing a tab
  while wong runs, and at a normal quit. Noted 2026-11-15.
- **A bookmark deleted from a menu or dialog keeps its icon for a
  while.** The icon cache is pruned at launch, when the session is
  saved after tabs changed, when the library changes through
  `wong://bookmarks` or Clear History, and at quit. Other ways of
  deleting a bookmark do not prune at once; the file goes with the next
  of those events. Noted 2026-11-15.

### From the code audit of 2026-11-15 (ADR 0035)

Confirmed by reading and left as they are:

- **With tabs on top, closing the address bar replaces the toolbar
  (F16).** `close_address_palette` calls `apply_layout`, which makes a
  new `NSToolbar` and refreshes twice. The fix belongs to the toolbar
  and the address field, which step S8 of the Quiet Graphite round lays
  out again; it was left for that step.
- **The JSON viewer builds every node at once (F30).** A document of
  several megabytes stalls the page when it opens and at each key in
  the filter field; integers above 2^53 are shown rounded in the tree.
  Left because the viewer was being reworked at the same time.
- **Tab rows and menu items carry the tab's index (F24).** A tab closed
  by its page, or opened in the background, while a tab's menu is open
  shifts the indices, and the menu's command then hits a neighbour.
  Rare. Carrying the tab itself instead touches every row and menu.
- **`alert()` in a loop blocks its window (F24).** Each call opens a
  sheet and there is no "stop this page from opening more dialogs".
  Needs a decision on the wording and a new control.
- **Dropping a bookmark on a later sibling lands after it (F24).** The
  bookmarks page's comment says "before"; which one is wanted has not
  been decided, and the drag itself is still untried (see above).
  Fixing it in `bookmarks.js` (send position − 1 when the row moves
  down within its own folder) is one line once the owner picks
  "before".
- **Extensions refresh every window once per loaded extension at
  launch (F24).** Small; left.
- **Launching with addresses replaces the saved session (F24).**
  `wong https://…` opens only those addresses, and the next autosave
  writes over the saved windows. Documented behaviour; whether the
  session should be restored next to the addresses is the owner's call.
- **History search does not fold letters outside ASCII.** The history
  page and the library's History section search with SQLite's `LIKE`,
  so "çiçek" does not find "Çiçek". The address field's suggestions do
  (F11); the search was not part of the audit and was left.
- **A window closed with its close button is not offered again as a
  whole.** The tabs of all its workspaces go to Reopen Closed Tab (the
  last 100), and it is the saved session while no other window is
  open, but there is no "Reopen Closed Window". Clicking the Dock icon
  with no window open still opens an empty window.

Fixed in that round but not seen in the running app (no launch was
possible while the owner used the Mac); each is unit tested where the
logic is pure, and the ones marked (W) were also run against WebKit in a
web view without a window:

- closing a workspace's last tab switches to the next workspace with
  tabs; a window showing an empty workspace is saved and restored with
  its other workspaces; the last closed window is restored after a quit
  (F02);
- restoring local file tabs, and more than 100 tabs (F04);
- plain block filters leave pages and pop-ups alone, `$document` and
  `$popup` filters block them (F25, W: compiled the bundled lists and
  loaded test addresses);
- blocking rules follow the page that really loads (F05); muted tabs
  and sound reports in workspaces that are not shown (F06); the two
  second re-check, the goodbye message and the once-a-minute question
  for sound that ended unnoticed (F14);
- cancelling a download ends it; a private window's downloads end with
  it; two downloads decided back to back (F26 to F28);
- the open link of a cold launch with protection off, and the order of
  its window among restored ones (F12);
- icons above 512 pixels are refused and the small copy looks right in
  rows and tiles (F13); a second try for an icon that got no answer,
  icons written again after clearing website data (F23);
- tabs of waiting workspaces go to sleep and wake (F07); a restored
  workspace opens asleep (F08); Clear and Close Other Tabs in one step
  (F09);
- bookmark rows and workspace marks that are rebuilt only on change,
  among them after switching appearance, language, density and the
  icon rail (F15); titles written after a second and background title
  changes shown after 0.3 seconds (F17);
- the History and Bookmarks menus stay current although they are no
  longer rebuilt on every request (F10);
- the history page read in parts (F22, W); the zap selector (F29, W);
- the error mark tied to its navigation (F18, W: the navigation
  `loadHTMLString` returns is the one given to `didCommit`); the
  "This page stopped working" page (W: with a process ended on
  purpose, the callback still has the page's address and the page
  loaded from it shows).
- **Sites never opened since the icon cache exists show a globe.** A
  bookmark's icon is stored the first time its site is loaded in a
  standard window. Noted 2026-11-15.
- **Clear brings back at most 100 tabs.** Reopen Closed Tab keeps the
  last 100 closed tabs (in memory only); a workspace with more loses the
  oldest when cleared, and so does a closed window whose workspaces
  held more. Noted 2026-11-15.

- **The panels were only looked at, not used.** Step S6 rebuilt the site
  information panel, the Boost editor, the workspace theme panel and the
  downloads list as panels inside the window. They were opened by a
  temporary hook and seen in window captures (dark and light). Not yet
  tried by hand: opening each from its menu command or button, the site
  panel's switch, Forget and Reset, the action rows (Boost this site…,
  Remove cookies and data…, Reset, Export…, No theme, Show Downloads
  folder, Clear list), the sliders and pop-up buttons, the colour wells
  with the system colour panel, typing CSS and leaving the field,
  stopping a running download, clicking a finished one, a click beside
  a panel, Esc, and the panel closing when another tab is shown. Which
  lines the site panel shows is unit tested (`model::site_status`).
  Noted 2026-11-15.
- **The library as a sidebar mode was only looked at, not used.** Seen
  in window captures (dark and light) with the library opened by a
  temporary hook: the three sections, the picker in the address field's
  place, the header and footer unchanged. Not yet tried by hand: the
  footer's library button and ⌥⌘L in both directions, Esc (with and
  without text in the search field), clicking a segment, a history or
  bookmark row, a finished download, searching the history, and opening
  the address palette while the library is open. Where the day headings
  go is unit tested (`model::library_list`). Noted 2026-11-15.
- **A panel does not shrink in a short window.** A panel taller than
  the page card runs past its bottom edge; the site panel is about 470
  points high. Noted 2026-11-15.
- **The insecure-page symbol was only looked at.** The warning triangle
  inside the address field (decision 56d) was seen in window captures
  (dark and light, both layouts, in the palette). Not yet tried by hand:
  clicking it (the explanation sheet), its tooltip, and VoiceOver
  reading "Not Secure". Noted 2026-11-15.

- **The restyled JSON viewer and Settings were only looked at.** Step S7
  was seen in window captures (dark and light); Settings and private
  windows were opened by a temporary hook. Not yet tried by hand: in the
  viewer the Formatted / Raw picker, the filter and ⌘F, copying a key's
  path; in Settings the layout and density cards, the switches, the
  chips beside list entries, recording, adding and resetting a shortcut,
  the search and the filter in the wider Shortcuts pane, and the window
  changing width between panes. What the cards' previews consist of is
  unit tested (`model::option_preview`). Noted 2026-11-15.

- **The top layout's pills were only looked at.** Step S8 was seen in
  window captures (dark and light, four and twelve tabs, a private
  window opened by a temporary hook). Not yet tried by hand: selecting,
  closing and dragging a pill, pills under the pointer, pinned tabs and
  a tab playing sound in the strip, Compact density. Noted 2026-11-15.

### From the sweep (decision 56c, ADR 0034 "Sweep")

- **The swept surfaces were only looked at, not used.** The find bar,
  the tab switcher, link previews, the rename field, the drop hint,
  folders, the icon rail and the floating sidebar, link hints, the zap
  hint, three dialogs, the welcome window and Settings' pane picker
  were opened by a temporary hook and seen in window captures (dark
  and light, the floating sidebar in dark only). Not yet tried by
  hand: typing in the find bar and the rename field, ⌃Tab with the
  keys, ⌥-click and the preview's three buttons, dragging a tab over
  the page, picking a pane in Settings, the welcome window's buttons
  with mouse, Return and Esc, the switches in Clear History, and Tab
  through the option cards with full keyboard access. Noted
  2026-11-15.
- **Not seen at all after the sweep:** the media card, the waiting
  note, the split view's focus outline, the download animation, the
  zap outline under the pointer, the library's search field, the
  reader page, a favourite tile with a plated icon on the new tab
  page, live folder entries, and the dialogs other than add bookmark,
  clear history and login. Their colours and sizes come from the
  tokens by construction; how they look was not checked. Noted
  2026-11-15.
- **Alerts keep the system accent on their default button,** and
  pop-up buttons keep the system focus ring. Both are drawn by AppKit
  (ADR 0034 says why they stay). Noted 2026-11-15. The alerts part was
  resolved 2026-11-18: wong's own dialogs replaced them (ADR 0043); the
  pop-ups in dialog forms keep the system focus ring.
- **The floating sidebar's shadow does not follow a change of
  appearance while it is out.** Its strength is set when the sidebar
  comes out. Noted 2026-11-15.
- **A plated icon is judged once per picture.** The rule looks at the
  icon drawn at 32 pixels; an icon that is dark only in its small
  sizes, or a mid-grey one (luminance 0.2 to 0.3), gets no plate and
  can still be faint on a dark surface. Noted 2026-11-15.
- **Toolbar back, forward and reload follow the page with the
  sidebar's timing.** Their items have views, which AppKit does not
  validate; they are refreshed when the loading state or the shown tab
  changes, as the sidebar's buttons are. Noted 2026-11-15.

### From the decision 46 audits (2026-11-13), not done yet

The other privacy and security findings were closed on 2026-11-15 (ADR
0033).

Privacy and security:

- **Password fields inside shadow roots are not seen.** The "password on
  an insecure page" warning watches the page's own document, also for
  fields added later (ADR 0033), but not inside components' shadow roots.
- **Local addresses over plain http are untried in the real packaged
  app.** Since ADR 0036 wong's own rule decides plain http, the same in
  every build, and lets local addresses (`192.168.…`, `.local`) through;
  a loopback address was seen to open in the development build, and a
  public http site in a throwaway bundle with the new `Info.plist`. The
  app built by `scripts/bundle.sh` itself was not run.

Performance:

- **The tab rows are rebuilt from scratch on every refresh.** Merging
  updates, ignoring hidden workspaces and building tab menus only when
  they open removed most of the cost. Since ADR 0035 the bookmark rows
  and the workspace header and marks are rebuilt only when what they
  show changed, and a background tab's title change waits 0.3 seconds
  for others. The tab rows themselves are still made anew each time:
  the rename field, a drag in progress and the rows' pointer state all
  rely on it, and changing that without seeing the window was judged
  too easy to get wrong. Keeping rows and updating only the ones that
  changed would remove the rest.
- **The first suggestion after a visit reads the visits table once.**
  Suggestions are matched in memory since ADR 0035; the list of visited
  pages is read again (one grouped query) after any visit was written,
  not per key press. With a very large history that one read is still
  the whole table; a summary table kept current on each visit would
  remove it.
- **Measured, not worth changing:** converting the bundled filter lists
  takes about 0.1 s in a release build (WebKit's own compile is the long
  part), and hashing them at launch takes a few milliseconds, once per
  launch.
- **The first launch after the filter lists change still needs about
  590 MB for a while.** WebKit compiles the blocking rules inside
  wong's process, and its compiler takes about 380 MB by itself for
  half a minute. wong's own share of that launch went from 246 MB to
  15 MB (ADR 0034, "Memory while the blocking rules compile"); the
  rest is outside wong's control. Measured 2026-11-15 with a release
  build.

### From the feature round (decision 57, ADR 0036)

- **"Open Anyway" was pressed by a script only.** The plain http
  explanation page was seen in window captures (dark and light, a
  private window) and its button was pressed by a temporary hook. Not
  yet tried by hand: the button with mouse and keyboard, a server
  redirect from https to http, a pop-up or a ⌘-clicked link to an http
  address, and an http download link. Which hosts open without asking
  is unit tested (`model::https_only`). Noted 2026-11-15.
- **Going back to a refused http page cuts the forward list.** The
  explanation is loaded as a new page each time, also when Back or
  Forward lands on the refused address. Noted 2026-11-15.
- **A known-https host asked for as `http://` may be refused instead of
  upgraded.** wong's rule looks at the address as asked. Whether WebKit
  has already rewritten it for hosts on its upgrade list at that point
  was not measured. Addresses typed without a scheme open as https and
  are not affected. Noted 2026-11-15.
- **Names of one word are asked about.** `http://router/` is not in the
  list of local hosts, so it shows the explanation once per session.
  Noted 2026-11-15.
- **The certificate panel was only looked at.** Seen in window captures
  (dark and light): a refused self-signed certificate and the chain of a
  public https site; the panels were opened by a temporary hook. Not
  yet tried by hand: Show Certificate… in the site panel and on the
  error page with the mouse, choosing a certificate in the chain,
  selecting and copying the fingerprint. Expired, not-yet-valid and
  unknown-issuer certificates were not met on a real connection; what
  they are called is unit tested (`model::certificate_info`). Noted
  2026-11-15.
- **A refused certificate's finer reasons are not shown.** A revoked
  certificate, a weak signature or a broken chain reads "the issuer is
  not one this Mac trusts" or "macOS could not verify the certificate":
  wong does not evaluate the trust again, because that may contact the
  network (ADR 0036). Noted 2026-11-15.
- **A long chain makes a tall panel.** The certificate panel is about
  600 points high with four certificates and, like every panel, does
  not shrink in a short window. Noted 2026-11-15.
- **Per-site settings were only looked at.** The rows in the site
  panel, the list in Settings > Websites and the pop-up question were
  seen in window captures; what each setting does was seen on a local
  test page with the choices written to the settings beforehand. Not
  yet tried by hand: the menus behind "Pop-up windows" and "Autoplay
  with sound", the JavaScript switch, Forget in Settings, the
  question's buttons and "Remember my decision", and changing a
  setting while its page is open. Noted 2026-11-15.
- **"Ask" for pop-up windows asks about every window a script opens.**
  WebKit does not tell wong whether a click came first. Links that open
  in a new tab are not asked about. A window opened after a yes is a
  tab of its own; a page that expects to talk to its pop-up (some
  sign-in flows) needs "Allowed". Noted 2026-11-15.
- **A site's own autoplay rule costs a second load.** A tab that
  enters or leaves a site with its own rule gets a new web view and
  loads the page again; a background tab in that case waits asleep
  until it is shown. A page that answers a submitted form keeps the
  tab's rule until the next page. Noted 2026-11-15.
- **A pop-up shares its opener's window switch.** WebKit gives a
  window a page opened its opener's preferences. The switch is set
  again before each page loads in either tab, so it can be the other
  tab's value only between two loads, and then only for two tabs on
  different sites. Noted 2026-11-15.
- **Adding a search engine was only looked at.** The list in Settings >
  General and the dialog were seen in window captures (dark and light),
  and the dialog was opened and closed with Escape by hand (2026-11-18).
  Not yet tried by hand: adding an engine, Remove, and an added engine
  as the default. The checks are unit tested (`model::search_engine`).
  Keywords are gone: search shortcuts replaced them (ADR 0039). Noted
  2026-11-15, updated 2026-11-18.
- **An added engine cannot be edited.** To change one, remove it and
  add it again. Noted 2026-11-15.
- **The minimum font size was changed by a hook, not by hand.** Seen in
  window captures: a test page before and after the size was set while
  it was open, and the pop-up in Settings > Websites (dark and light).
  Not yet tried by hand: the pop-up itself. Not seen: wong's own pages
  with a minimum set (they are meant to keep their sizes), and the
  reader and error pages, which follow the minimum. Noted 2026-11-15.
- **A tab and the pop-up it opened share one minimum font size.**
  WebKit gives a window a page opened its opener's preferences, so
  when one of the two shows a `wong://` page the other loses the
  minimum until its next page. Noted 2026-11-15.
- **The guard on "Open in Default App" was not tried.** The link is now
  answered only as a click on the explanation page in its own tab, like
  "Open Anyway" (ADR 0036). That a page navigating to the action address
  gets nothing is by code and review; the button itself was not pressed,
  because it launches another app. The dialog forms sized from their
  rows were seen for two rows (Add Bookmark) and three (Add a search
  engine), opened by a temporary hook; the live folder, workspace and
  container dialogs use the same form and were not opened. Noted
  2026-11-15.
- **The page context menu was never opened.** A context menu needs a
  right click, which the automated checks do not make. What the script
  reports and which items wong builds were seen with a temporary hook
  on a made-up WebKit menu (ADR 0036); the real menu, WebKit's real
  items, and every item chosen by hand are untried. If the report of a
  click does not reach wong in time, the menu has WebKit's items minus
  those that act outside wong, in the system's language. Noted
  2026-11-15.
- **The system's items in the page menu are in the system's language.**
  Look Up, Translate, Speech and the like are WebKit's and are not
  renamed, so with wong set to another language than macOS the menu
  mixes two. Noted 2026-11-15.
- **No menu items for video and sound.** WebKit's "Open Video in New
  Window" and "Download Video" are taken out (they go around the tabs
  and the download question) and wong has no items of its own for them
  yet; the playback controls stay. Noted 2026-11-15.
- **The camera and microphone marks were never seen live.** Starting a
  capture needs macOS's own camera prompt answered by a person. The
  marks on tabs and in the address field were seen with made-up states
  from a temporary hook (dark and light, both layouts); what they show
  is unit tested (`model::media_capture`). Not tried: a real capture
  appearing and going, Stop ending one, the tab menu's Stop Camera and
  Stop Microphone, and a capturing tab staying awake. To try it: the
  packaged app, a page that calls `getUserMedia`, both prompts
  answered. Noted 2026-11-15.
- **A capturing tab in a workspace that is not shown is not marked.**
  The workspace switcher shows nothing about its tabs. The tab stays
  awake and keeps capturing; its mark shows when the workspace is shown
  again. Noted 2026-11-15.
- **Share was opened, never used.** The share picker was shown by a
  temporary hook (dark and light, a private window) and seen to make no
  request of its own with wong's heading and picture. Not tried:
  choosing a service, the subject arriving in Mail or Messages, Share…
  in the context menu, and the menu item with the mouse. A service the
  user picks may still load the address to make a preview of its own;
  that is outside wong. Noted 2026-11-15.
- **No inspector window; the Developer switch was not tried with
  Safari.** WebKit's public interface lets wong allow inspection but
  not open an inspector, so pages are inspected from Safari's Develop
  menu (ADR 0036). That a web view is inspectable with the switch on
  and never in a private window was read back from WebKit by a
  temporary hook; attaching Safari's Web Inspector, and the switch
  flipped by hand, are untried. Noted 2026-11-15.
- **View Page Source shows the document as it is now.** The text is
  written out from the loaded page, after its scripts ran, not the
  bytes the server sent; a plain text or JSON address shows WebKit's
  wrapper document. A page inside a frame is not offered on its own.
  The source tab is gone after a restart (it says so when reloaded
  without its source). Seen with a temporary hook (dark, and light in a
  private window); the menu items and ⌥⌘U were not tried by hand.
  Noted 2026-11-15.
- **Paused downloads end when wong quits.** What resumes a download is
  kept in memory only, so that nothing about downloads is written to
  disk; quitting asks first and then stops them. Noted 2026-11-15.
- **Pause, resume and the save panel were driven by a hook, not by
  hand.** Pausing, resuming, stopping and the fallback folder were seen
  and read back from disk with a temporary hook. Not tried by hand: the
  buttons themselves, the folder picker in Settings, the quit question's
  buttons, and the save panel's answer. Replacing an existing file
  through the panel (it should go to the Trash) and the save panel not
  remembering a private window's folder are written but unverified.
  Noted 2026-11-15.
- **The save panel still asks "Replace?" in the system's words.** wong
  then moves the old file to the Trash instead of overwriting it; if
  that fails the download gets a numbered name beside it. Noted
  2026-11-15.
- **Tab previews and moving a tab were shown by a hook, never with a
  pointer.** The preview card (sidebar and tabs on top, dark and light,
  a private window, a sleeping tab) and the moves (new window, another
  window, private, a sleeping tab, a refused move) were run through a
  temporary hook. Hovering and dragging by hand, the tab menu's Move to
  New Window and Window > Move Tab to New Window are untried. Noted
  2026-11-15.
- **A dragged tab shows nothing under the pointer outside its window.**
  The row stays dimmed until the button is let go; there is no picture
  of the tab that follows the pointer and no mark on the window it
  would land in. Noted 2026-11-15.
- **A tab dragged out of a private window shares that window's cookies
  in its new window.** Meant so (the page stays signed in and does not
  reload), and the only case of two private windows sharing data; the
  new window does not share the old one's downloads list or its
  "Open Anyway" hosts. Noted 2026-11-15.
- **Several selected tabs do not move together** to another window;
  only the dragged one does. Pinned tabs and Essentials do not move at
  all. Noted 2026-11-15.
- **A reader view, an explanation page or a source view does not move
  as it is.** The tab's address is opened in the other window instead.
  Noted 2026-11-15.

### From the container proxies (decision 60, ADR 0037)

- **A proxy change does not reach connections already open.** WebKit
  gives new connections of a store the new setting at once but keeps
  reusing the ones it holds: a site loaded before the change went on
  directly until its connection had been idle for about three minutes.
  Public API cannot close them; Settings offers **Restart wong** after
  a change to a store in use. Measured 2026-11-18.
- **CONNECT to an IPv6 address has no brackets.** Network.framework
  sent `CONNECT 200::1:80`; RFC 9110 wants `[200::1]:80`. A strict
  proxy may refuse Yggdrasil addresses given as numbers; names under
  `.ygg` are not affected. Seen 2026-11-18.
- **Local DNS with SOCKS5 not ruled out.** Every SOCKS5 request carried
  the host name (remote resolution), but whether macOS also asked its
  own DNS in parallel could not be observed without admin rights.
  Noted 2026-11-18.
- **Loopback never goes through a proxy.** `127.0.0.1` pages connected
  directly in a container with a proxy (Network.framework's own rule).
  Noted 2026-11-18.
- **Not tried:** a proxy behind TLS (wong only makes cleartext
  `CONNECT` proxies), an HTTP proxy that asks for a password (the SOCKS5
  password was tried), a container's Keychain password removed by
  deleting the container (the shared store's was removed by choosing
  "None"), Glance, pop-ups and site routing in a proxied container, and
  the packaged app (the checks ran on the debug build). Noted 2026-11-18.

### From the icons round (decision 60 b, ADR 0038)

- **Workspace icons show only in their dialog.** The switcher, heading
  and menus show marks and names (ADR 0034), so a chosen icon is not
  seen elsewhere. Asked of the owner. Noted 2026-11-18.
- **Not tried:** VoiceOver reading the icon grid (the roles and labels
  were set but not listened to), Full Keyboard Access with Tab through
  the dialog's pop-ups, and the packaged app. Noted 2026-11-18.

### From search shortcuts and the private-window proxy (decisions 60d, 61; ADR 0039, ADR 0037)

- **`w rust` no longer searches with a keyword.** Keywords of custom
  engines became search shortcuts typed with `!` (`!w rust`); the bare
  form is gone on purpose (one rule, and a plain first word cannot
  hijack a search). The owner confirmed this (decision 63/1); a unit
  test holds it. Noted 2026-11-18.
- **Import merges; the confirmation was not seen.** Importing search
  shortcuts now merges the file into the set (same id: updated; same
  trigger where both apply: replaced; otherwise added; nothing deleted;
  ADR 0039 "Import merges"). Unit tested; the English and Turkish
  confirmation alert was not opened in the app. Noted 2026-11-18.
- **A removed private-window proxy is now forgotten.** When the chosen
  source loses its proxy (set to None or its container deleted), the
  setting is cleared to No proxy and stored; a proxy added back later is
  not used until picked again (decision 63/2, ADR 0037). Unit tested;
  not tried in the app. Noted 2026-11-18.
- **Not tried:** VoiceOver on the shortcut list and the scope switches,
  Full Keyboard Access through the shortcut dialog, the shared store's
  proxy or an HTTP CONNECT proxy as the private-window source, deleting
  the source container (the same path as choosing None, which was
  tried), and the packaged app. Noted 2026-11-18.
- **Redesign R1, not tried (2026-11-18).** Seen on screen in both
  languages and appearances: every pane, the New Tab Page sub-page, back
  and forward, a density change and back, a switch on and off, recording a
  shortcut and Esc, the new tab page with the clock on and with favourites
  off. Not tried: VoiceOver and Full Keyboard Access through the new
  sidebar, the choice tiles and the recorders; the ⓧ that clears a
  shortcut; a pane taller than the window keeping its scroll position
  after a change (no pane outgrew the window on this screen); the
  menus further down the Shortcuts list (only its top was looked at);
  the clock in 12-hour format (this Mac uses 24 hours; the rule is unit
  tested); the light appearance of a real light system (light was forced
  on wong alone, as before). The alerts Settings opened and the welcome
  tour's option cards were replaced in R3a (ADR 0043).
- **The traffic lights are placed by an empty toolbar.** The Settings
  window has an empty unified toolbar so the title bar is as tall as
  LookAway's and the traffic lights line up with the back and forward
  capsule. Clicks on the capsule reach it (tried); if a future macOS
  draws something in an empty toolbar, this is where to look.

### From the pages redesign (decisions 64 and 65, ADR 0041)

- **No reader settings exist yet.** The reader draws only with
  `--reader-…` properties, so a font, size or paper setting can override
  them without touching the page design; nothing sets them today.
  Noted 2026-11-18.
- **badssl.com cannot be tested from this network.** Behind the network
  filter described under "The certificate page showed no reasons in the
  test" ([Resolved](#resolved)), the four badssl.com cases all show the
  "no certificate arrived" reason; their own certificate reasons can only
  be seen from another network. Noted 2026-11-18.
- **Light captures were forced.** Light screenshots were taken with
  `NSRequiresAquaSystemAppearance` set for wong alone while the system
  was dark. Noted 2026-11-18.
- **Not tried:** a private window's source and JSON pages (the indigo
  tint is in the sheet, not seen), Increase Contrast, the offline,
  timeout, blocked, unsupported-file and stopped pages (same template
  as the ones captured), renaming and dragging bookmarks, VoiceOver on
  the pages, and the packaged app. Noted 2026-11-18.

### From the new tab page redesign (decision 65/5, ADR 0041)

- **Settings does not follow the page's Customise card while it is
  open.** Both write the same settings, and the page reads them again
  whenever it is looked at, so a Settings change reaches an open page.
  The other way, the Settings window shows its switches as they were
  when the pane was built until it is shown again (the pane belongs to
  the Settings window, outside this step). Noted 2026-11-18.
- **Updates are pulled, not pushed.** An open new tab page asks for its
  data again when it becomes visible, when its window gets focus, when
  the pointer comes back to it and at each new minute; there is no
  notice from the app to the page. A change made while the pointer stays
  over the page shows at the next minute. Noted 2026-11-18.
- **The search hints name shortcuts for every window only.** The page
  does not know its window's workspace, so a search shortcut limited to
  some containers is never shown as a hint, even in a workspace where it
  works. Noted 2026-11-18.
- **Six favourites.** The page shows the first six top-level bookmarks
  (was eight), as in the approved mock-up; the rest stay in the sidebar
  and the bookmarks page. Noted 2026-11-18.
- **Not tried:** the 12-hour clock (this Mac uses 24 hours; the format
  comes from the same rule as before), Increase Contrast, VoiceOver,
  Return on a favourite reached with Tab (Tab focus itself was seen), a
  removed or changed address field shortcut on screen (unit tested), a
  site icon that fails to load, and dark Turkish / light English
  combinations (dark English and light Turkish were captured). Noted
  2026-11-18.

### From wong's own dialogs (decision 65/4A, ADR 0043)

- **Seen and driven on screen (2026-11-18).** New and edit workspace
  (icon grid, Tab into the grid, arrow keys, Return), delete workspace,
  new container, the proxy (opened from Settings > Containers, type picked
  from the pop-up with Return, fields typed, saved), "Restart wong" (in
  English and Turkish, Escape = Later), search engine, search shortcut,
  folder name, new live folder, Clear History, quit with downloads, Add
  Bookmark (a sheet; Return added the bookmark), a site's download
  permission (a sheet; Escape = Don't Allow), a page's `prompt()` (typed
  text came back), the insecure-page note, the bookmark import result
  and the welcome tour's three pages. Return and Escape were tried in
  English and Turkish; dark and light (light forced on wong alone, as
  before). Most dialogs were opened by a temporary launch hook that is
  not in the code; the proxy, restart, import, permission, page dialogs,
  insecure note and welcome were reached through wong's own menus and
  pages.
- **Not tried:** VoiceOver on the dialogs (roles and labels are set,
  not listened to), Full Keyboard Access Tab onto the buttons and
  pop-ups, ⌘. (unit tested only), an input method composing in a dialog
  field, the extension consent and access dialogs (no extension was
  installed), the login sheet, a page's `alert()` and `confirm()` (the
  same path as `prompt()`), the share import and export messages, the
  search shortcut import summary, Restore Defaults, Apply Preset, and the
  packaged app. Noted 2026-11-18.
- **Pop-ups in dialog forms are the redesign's borderless pop-up**
  (decision 67a, ADR 0043 "Later"). Superseded the note that they were
  the system's bordered ones. Seen in dark and light, English and
  Turkish; menus opened and items chosen from inside wong by a temporary
  hook. Not tried: choosing with the pointer or the keyboard (no
  system-wide events while the owner may be at the Mac), Full Keyboard
  Access Tab onto a pop-up, VoiceOver reading the new spoken labels, and
  the focus ring on a borderless pop-up (wong was never the active app
  during the captures). Noted 2026-11-18.
- **A dialog pop-up's width follows its menu.** The pop-up is sized for
  the item it shows and refreshed when its menu closes or an item is
  chosen in code; a selection changed some other way (none exists today)
  would keep the old width until the next layout. Noted 2026-11-18.
- **A dialog cannot be moved while it is a sheet.** App-modal dialogs
  can be dragged by their card; a sheet stays where AppKit puts it, as an
  alert's did. Noted 2026-11-18.

### From the transient surfaces (decisions 65/3A and 66, ADR 0042)

- **Extension popups keep the system popover.** `NSPopover` has no
  public API for its fill or corner radius, so the frame around an
  extension's popup is the system's, following the window's appearance.
  Seen with the official Bitwarden extension. Noted 2026-11-18.
- **Seen on screen, in dark and light, English and Turkish:** the ⌘L
  palette with typing, the selection moved down, a search shortcut
  (`!w rust`), Search Tabs, the find bar, the site panel, the
  certificate panel, Boost, the theme panel, the library and the
  downloads panel (empty). Captures in the redesign's scratch folder
  (`r2/shots`). They were opened by a temporary launch hook, never
  committed, so the owner's keyboard was not used. Noted 2026-11-18.
- **Seen only in the first (indigo) version, dark and English:** a real
  download with its progress numeral, ⌘↩ opening a new tab, the ⌃Tab
  switcher, the tab preview and Glance's buttons. The code paths did not
  change with decision 66, only colours; they were not captured again
  because they need keyboard or pointer input while the owner was using
  the Mac. Noted 2026-11-18.
- **Not tried:** a private window's surfaces (they share the standard
  look by design), VoiceOver over the capsule segments and keycaps,
  Increase Contrast, the suggestion list under a field edited in place
  (it shares the palette's rows) and the packaged app. Noted 2026-11-18.
- **Light captures were forced.** The light screenshots set wong's own
  appearance through the temporary hook while the system was dark.
  Noted 2026-11-18.

### From the neutral dark greys (decision 67c, ADR 0040 and 0041)

- **Seen on screen, dark and English (2026-11-18):** Settings (General
  and Tabs), the ⌘L palette, the site panel, a dialog (folder name), the
  new tab page, history and the "Can't find this site" error page,
  beside the browser window's own chrome. Opened by a temporary launch
  hook that never activated the app, captured by window id, never
  committed; no click or key was sent. Sampled pixels keep the chrome's
  faint cool lean (blue at most four above red, as in the sidebar),
  where the old Settings ground leaned ten. The Tabs choice tiles keep
  their orchid-to-indigo wallpaper and the new tab page its faint glow,
  as answered.
- **Captured colours are not the token values.** Screenshots carry the
  display's colour profile, so every grey reads a few steps lighter than
  its sRGB token (the window ground #1F2022 samples as #292B2D, the
  chrome's #1B1C1E as #242528); compare captures with each other, not
  with the hex values.
- **Not tried:** light mode (its values did not change), Increase
  Contrast (its two dark values changed with the rest), a private
  window's pages, the reader, JSON and source pages (same sheet as the
  pages captured), and the packaged app. Noted 2026-11-18.

### From the find bar (decision 67(d), ADR 0042 "Find bar")

- **The counter reads only the page's own document.** Matches inside
  frames, shadow trees and form fields are found and highlighted by
  WebKit but not counted. When WebKit selects one of them the counter
  says "12 matches" (the position unknown) or, if the document itself
  has none, "Found" / "Bulundu". Noted 2026-11-18.
- **The count imitates WebKit's matching, it does not ask it.** Case,
  accents, curly quotes and white space were checked against WebKit on
  macOS 27 (see the ADR); other foldings WebKit may do (kana, ligatures,
  some scripts) can make the count differ by a few while the arrows
  still move through WebKit's own matches. Noted 2026-11-18.
- **No whole-word option.** `WKFindConfiguration` has no such switch.
  Noted 2026-11-18.
- **Seen on screen**, in dark and light, English and Turkish, on a local
  test page by a temporary launch hook (never committed, no keyboard or
  pointer input): 3 / 12 after two Next, 12 / 12 after Previous from the
  start (wrapping), "No matches" / "Eşleşme yok" with the arrows dimmed,
  "Aa" on (case-sensitive "Domain" 2 / 2), and the bar gone after Done.
  The hook's log matched the counts expected from the page. Captures in
  the redesign's scratch folder (`find/shots`). Noted 2026-11-18.
- **Not tried:** the animation frame by frame (a capture 80 ms after
  opening was too late to catch it), Reduce Motion switched on, clicks
  on the capsules and real typing (the hook drove the same methods),
  VoiceOver, a very large page, and the packaged app. Noted 2026-11-18.

### From the neutral light greys (ADR 0040 and 0041)

- **Seen on screen, light and English (2026-11-18):** Settings (General
  and Tabs), the ⌘L palette, the site panel, a dialog (folder name), the
  new tab page, history and the "Can't find this site" error page, beside
  the browser window's own chrome. The light appearance was forced for
  wong alone by a temporary launch hook (the system was dark), which also
  opened each surface without activating the app; captured by window id,
  never committed, no click or key sent. Sampled pixels: the chrome's
  sidebar #F0F1F1 (blue one above red); the Settings window, its cards,
  the site panel, the dialog, history and the error page are pure greys
  (#FFFFFF, #F9F9F9); the separators #EBEBED, the selected sidebar row
  #EAEBEC, the sidebar rim #E7E8E9 and history's letter circles #9FA0A1
  lean blue by at most two, as the chrome does. The Tabs choice tiles
  keep their orchid-to-indigo wallpaper, as answered.
- **Native secondary text stays below 4.5:1 on a card.** `palette::
  TEXT_SECONDARY` (#868788, LookAway's #86868B made neutral) is 3.36:1 on
  the #F7F7F7 card and 3.60:1 on white, as it was before. It is used for
  short labels, help text and group headers in Settings and transient
  surfaces; the pages use #6e6f70 (4.70:1). Making the windows' value
  AA as well would be a contrast change, not a hue change, and was left
  for a decision. Noted 2026-11-18.
- **The new tab page was captured with the floating address palette
  open** over it (an empty new tab opens it), so its ground reads dimmed
  by the scrim (#DADADA, a pure grey). Noted 2026-11-18.
- **Not tried:** Increase Contrast (its two light values changed), a
  private window, the reader, JSON and source pages (same sheet as the
  pages captured), Turkish, and the packaged app. Noted 2026-11-18.

### From the extension glue (decisions 68, 69/1 and 78; ADR 0044, ADR 0047)

- **Some extension tab calls are WebKit's to add.** `tabs.move` needs a
  private WebKit delegate method, `tabs.highlight` does not exist in
  WebKit's API, and WebKit's `pageAction` has `enable`/`disable` but not
  Chrome's `show`/`hide`/`show_matches` (ADR 0044). Found 2026-11-18 by
  the MV2 glue run; left to WebKit.
- **A tab's own action state ends when it navigates.** WebKit drops the
  badge, title and enabled state an extension set for one tab when that
  tab loads a new page, so the toolbar button falls back to the
  extension's default there. Seen 2026-11-18 in the MV2 glue run.
- **A sleeping or rebuilt tab looks new to extensions.** Putting a tab to
  sleep, or rebuilding it for a site's autoplay rule, gives it a new web
  view; extensions see the old tab close and a new one open (new id)
  instead of `didReplaceTab:withTab:`. Found 2026-11-18; not fixed in the
  glue round.
- **Extension shortcuts on adapted keyboard layouts.** wong never offers
  a key a menu item uses to an extension command, but macOS adapts some
  built-in shortcuts to the layout (⌘, reads ⌘Ö on a Turkish keyboard),
  and the adapted key is not what the menu item stores. An extension
  command bound to exactly that adapted key would run instead of the
  menu command. Noted 2026-11-18 (ADR 0044).
- **Extension badges use wong's accent.** WebKit does not expose the
  colour an extension sets with `setBadgeBackgroundColor`, so every
  badge is the accent capsule. Noted 2026-11-18.
- **An MV3 extension nobody interacts with can still lose its
  background.** The same rule applies inside the extension pages' store:
  once that store holds interaction older than about an hour (from any
  extension's popup or options page), WebKit deletes the script-written
  data of every extension origin without unexpired interaction, and a
  Manifest V3 service worker goes with it until the next launch. Opening
  an extension's popup and using it records interaction for its fixed
  origin, so extensions in use are kept; a background-only MV3 extension
  next to one with a popup, or one left untouched for WebKit's window,
  is not. Reproduced 2026-11-18 by seeding the store with old
  interaction (ADR 0044). Public API has no way to turn tracking
  prevention off for a store or exempt an origin.
- **A WebSocket in an MV3 service worker hangs the extension.** WebKit
  runs an extension's service worker on its WebContent process's main
  thread, and `new WebSocket(...)` there waits for a main-thread task
  that can never run (`WorkerThreadableWebSocketChannel`). The process
  stops for good: no background, no popup, no inspector. Bitwarden's
  Chrome build does this as soon as an account is signed in (its SignalR
  notifications), so its popup opens empty or not at all; signed out it
  works. Reproduced 2026-11-18 with a six-line extension in a fresh home
  (ADR 0044, "A WebSocket in an MV3 service worker hangs its process").
  WebKit's to fix; Bitwarden's Firefox (MV2) build is not affected.
  Since decision 78 wong runs a service-worker-only MV3 background as a
  page instead (ADR 0047), which removes the hang for extensions that
  qualify; see the next entries for those that do not.
- **Bitwarden's Chrome (MV3) build still hangs when signed in.** The
  service-worker-as-page workaround (ADR 0047) refuses it: its
  `background.js` loads its WASM SDK chunk with webpack's
  `importScripts(...)` chunk loader at start-up, and a page has no
  `importScripts`. A copy forced into a page anyway spun in its popup
  (2026-11-19). Its Firefox (MV2) build runs its background as a page and
  works. Nothing short of a WebKit fix (WebKit commit 60e7492cd3b7 on
  main may be it) or a different Bitwarden build helps.
- **An extension whose background runs as a page is not a service
  worker.** Behaviour that differs: the page has `window` and `document`,
  `self.registration` and `clients` are missing (the scan keeps
  extensions that use them on their worker), and WebKit unloads a
  non-persistent background page on its own idle rules rather than a
  service worker's. The scan reads the worker's text and its static
  module imports only; code fetched or evaluated later is not checked.
  Settings > Extensions > Background as a page turns it off per
  extension (ADR 0047).
- **`chrome.scripting.ExecutionWorld` is missing in WebKit.** Bitwarden's
  MV3 build reads `chrome.scripting.ExecutionWorld.ISOLATED` when it
  injects its autofill scripts, which throws an unhandled rejection
  (`browser-script-injector.service.ts`). Seen in its background log
  2026-11-18; autofill in the Chrome build was not tried. WebKit's to add.
- **The extension button's right click was only tried through
  accessibility.** Opening the button's menu with accessibility's "show
  menu" and choosing its item reached the extension
  (`contextMenus.onClicked`); a right click synthesised with a mouse
  event at the button's centre did not open the menu in that run, and
  the reason was not found. Noted 2026-11-18; worth a real right click.
- **Removing an extension: page website data not exercised.** The test
  extension stores nothing in its pages' own website data, so only the
  removal of its extension storage (`storage.local`, `storage.sync`)
  and of its files was seen working. Noted 2026-11-18.

### From the password manager, phase 1 (decision 80, ADR 0048)

- **No Touch ID on the Keychain item itself.** An item that asks for
  Touch ID on every read needs the data protection keychain, which needs
  a provisioning profile with a keychain access group; this Mac has only
  an iOS team profile, and a binary claiming the entitlement without one
  is killed at launch (measured 2026-11-19). The lock is wong's own
  (LocalAuthentication before every reveal, copy or fill). Other
  programs of the user can read wong's items after macOS's own "allow
  access" prompt, and list their metadata (sites, user names) without
  one. To fix: a macOS provisioning profile (ADR 0048, "Can the item
  carry Touch ID itself?").
- **A rebuilt debug binary cannot read the items an earlier one saved.**
  The login keychain trusts the program that made an item by its code
  signature, and an unsigned debug build's changes with every build;
  debug builds have the Keychain's prompts switched off, so the read
  just fails. Release builds signed by `scripts/bundle.sh` keep their
  signature's identity across builds. Deleting still works.
- **⌘\\ on keyboards without a backslash key.** macOS would move the
  shortcut to another key (on Turkish Q (PC) it chose ⌘,, which is
  Settings), so wong keeps ⌘\\ as it is; where it cannot be typed,
  Settings > Shortcuts gives Fill Password another one. Found
  2026-11-19 on the owner's Turkish layout.
- **The keystroke itself was not pressed in the GUI check.** Key events
  posted to the test build's process (`CGEventPostToPid`) typed text
  but triggered no menu shortcut at all (⌘F neither), and session-wide
  keys were not allowed; Edit > Fill Password, the command ⌘\\ is bound
  to, was chosen through accessibility instead, and the menu's shortcut
  was read back as ⌘\\. The owner pressed the real ⌘\\ on build 250
  with a Turkish Q layout (where it is typed ⌘⌥ plus the ? key) and it
  filled (2026-11-19).
- **The field menu in a window that is not in front.** Edit > Fill
  Password chosen while wong is in the background opens the menu only
  sometimes (macOS closes pop-up menus of inactive apps). In front it
  opens every time. (A page moving the focus never opens it since the
  security review, M1.)
- **Fields out of view are not filled.** A fill needs the field's middle
  inside the viewport (security review M3); ⌘\\ on a page whose login
  form is scrolled away fills nothing until it is scrolled into view.
- **A damaged item is marked only once it was read.** The binding check
  (M5) runs when a password is read, so Settings marks an item whose
  attributes were changed outside wong only after a fill, copy or reveal
  of it was refused.
- **What a shown password replaces.** While a password is shown in
  Settings > Passwords, its row's second line shows the password instead
  of the user name and container.
- **Copies wong cannot wipe.** wong overwrites the passwords it holds
  when it is done with them, but not the copies AppKit (text fields) and
  WebKit (the page's values) make (ADR 0048, threat model).
- **Import was tested with unit tests only.** The open panel, the
  container choice and the Move to Trash button were not driven in the
  GUI check. (Phase 2 imported a Chrome, a Firefox and a Safari fixture
  in the app, but the panel's choice came from the debug-only
  `--wong-test-panel-answer`; see below.)
- **Registrable domains.** "Also subdomains" covers hosts under the
  saved host, never its parent or siblings (no public suffix list); a
  login saved on `accounts.example.com` does not fill `example.com`.

### From the password manager, phase 2 (decision 81, ADR 0048 "Phase 2")

- **Auto-fill after a link from another site.** A login page reached by
  a link, a form or a script of another site is never auto-filled (wong
  cannot tell the user's click from a script there), and the tab stays
  tainted (reloads, back and forward, the site's own links) until wong
  loads an address itself (the address field, a bookmark, the home page,
  a restored tab); the field menu still fills it. Pop-ups and links
  opened in a new tab start tainted too, even from a page of the same
  site. Seen in the GUI check 2026-11-19 (link, then reload: skipped;
  typed: filled).
- **What clears the taint is wong's own load of any address,** also one
  the tab already showed: restoring a session, or moving a tab into a
  container workspace (which reloads its address on wong's behalf),
  makes a tainted address clean again. Both need the user's action.
- **WebKit names the page on screen as the source of wong's own loads.**
  Measured 2026-11-19: a typed address's navigation action had a
  `sourceFrame` with the previous page's origin. wong notes its own
  loads in `load_on_wongs_behalf` only; any other load (extension pages'
  own loads, the reader, links opened in new tabs) counts as from
  elsewhere, which only ever prevents an auto-fill.
- **The bundled release binary cannot run outside its bundle.** Its
  signature seals the bundle's Info.plist, so a copy under another name
  is killed at launch; the review check of launch switches ran such a
  copy re-signed ad hoc (the same compiled code), since the bundle
  itself would use the owner's defaults and WebKit data.
- **The system's open and save panels were not driven.** They draw in
  a process of their own (`openAndSavePanelService`) that key events
  posted to wong do not reach and that accessibility could not select
  in. The GUI check answered them with the debug-only
  `--wong-test-panel-answer`; the panels themselves (the export starting
  in Downloads, the name `wong-passwords.csv`) were only seen.
- **Format 3 and older builds.** A phase 1 build lists items written by
  phase 2 as unreadable (format 3), until phase 2 is installed again.
- **Weak is a hint.** The estimate is simple (classes, runs, repeats and
  a 3,000-entry list); a password built from a dictionary word not on
  the list, such as a name with a year, can pass. Nothing is checked
  against breach lists (no network, by decision).
- **The save bar's option row sits close to the bar's edges.** The bar
  grew for the "Auto-fill on this site" line, but its top and bottom
  insets look tighter than the one-line bar's. Cosmetic; noted in the
  GUI check.
- **Pattern check without a fallback password.** When a field's own
  `pattern` refuses the generated password, nothing is filled and a
  dialog says so; the user types one or changes the generator.
- **A spreadsheet can run an export's formulas.** Values are written
  unchanged, so a password starting with `=` reads as a formula if the
  file is opened in a spreadsheet; the warning says not to open it
  there.

### From the password manager, phase 3 (decisions 82 and 83, ADR 0049)

- **Passkeys are not supported.** WebAuthn needs Apple's web-browser
  public-key-credential entitlement, which wong does not have (requested
  by the account holder, decision 82 1C). A field marked
  `autocomplete="webauthn"` says so in its menu; a page that asks for a
  passkey without such a field gets WebKit's error, which wong cannot
  see or explain. wong is not a system-wide password provider (2A), and
  Apple's credential exchange between password managers waits for one.
- **Codes and passwords together.** Whoever unlocks wong reaches both
  factors of a login with a code. "Ask every time" (the default) asks
  again for every code. The copy right after a password fill asks nothing
  more when that fill prompted; after a fill through an open unlock
  window it asks once for the code (decision 84).
- **Code fields wong does not recognise.** Only `one-time-code` fields
  and single fields named like a code (ADR 0049 lists the words) get the
  code menu; six one-digit boxes, or a field named just `code`, do not.
  Settings > Passwords > Copy Code works for those.
- **A wrong Mac clock makes wrong codes.** Codes follow the wall clock,
  as the site does.
- **Older builds and code items.** A phase 1 or 2 build lists code items
  as unreadable until phase 3 is installed again.
- **⌘\ in the GUI check.** A raw ⌘\ key event posted to the test build
  by pid did not reach the menu's key equivalent; the same command,
  pressed as Edit > Fill Password, opened the code menu. The real key
  works (owner, phase 1).
- **One QR code at a time.** A Google Authenticator export of several QR
  codes is imported one code picture or link at a time; the mapping
  dialog says which one of how many it is.
- **The Google mapping knows few two-part suffixes.** Without a public
  suffix list, only a short built-in list (`co.uk`, `com.tr`, `com.au`
  and the like) is known; under any other two-part suffix a code is not
  proposed firmly and the user picks its login.
- **Tab snapshots are taken at one pixel per point.** A very small QR
  code drawn in a page may then be too coarse to read; a picture file or
  the clipboard reads it at full size. Once, the first tab read after
  launch found no QR code where later reads did.
- **Pictures over 8,192 pixels a side are refused**, and the clipboard's
  picture is read before its size can be checked (the pasteboard has no
  size query).
- **Orphan codes stay until removed.** A code whose login was deleted
  outside this version of wong is listed in Settings with Remove; wong
  never removes it on its own.
- **A cancelled code prompt after a fill** leaves the password filled
  and skips only the copy; the page bar says "Code not copied".

### From the 2026-11-19 audit

Found during the whole-codebase audit (decision 85) and deliberately left
as they are, because a fix would change behaviour or needs a decision.

- **Download previews are read from disk again and again.** While a
  download runs, the downloads panel and the library's Downloads section
  are refreshed about twice a second, and each refresh reads every
  finished picture's file again (`downloads_panel::download_preview`). A
  small thumbnail cache that keeps each picture's proportions would fix
  it.
- **The media card is rebuilt on every tab list refresh.**
  `refresh_media_card` removes the card and builds a new one each time
  the window's tab list is refreshed, even when nothing it shows
  changed.
- **A shared site icon is resized in place.** Row views call `setSize`
  on the cached site icon itself (`tab_views::row_icon`, the media
  card), so a later user of the same `NSImage` gets it at row size.
  Cosmetic.
- **The Shortcuts search rebuilds the whole Settings window.** Every
  keystroke in Settings > Shortcuts' search field rebuilds the window
  and puts the focus back into the new field.
- **Shortcut Export… and Import….** Export… says nothing when the file
  cannot be written, and Import… reads a file of any size.
- **An extension's popup opens at the front window's button.** The
  popup is anchored to the extension's button in the front standard
  window, whichever window the action came from.
- **A hidden Settings window is rebuilt on password changes.** Every
  password change and every lock rebuilds the Settings window once it
  was created, also while it is closed.
- **The Boost sliders save on every report.** A slider reports many
  times a second while dragged, and each report writes the site styles
  to the settings.
- **The whole-page screenshot is encoded on the main thread.** The PNG
  of Save Screenshot of Whole Page… is made on the main thread, which
  can pause the window for a very long page.
- **HTTP login dialogs and registrable domains.** `is_same_site` in
  `page_requests.rs` counts a host and any host under it as one site,
  with no public suffix list: a page on `github.io` accepts a login
  request from any `*.github.io` host, and the other way round.
- **Downloads are addressed by their place in the list.** The buttons
  and menus of a download carry its index, so a record removed between
  showing a menu and clicking it can make the click act on another
  download.
- **Deleting single visits leaves them in the write-ahead log.**
  `delete_visit` and `delete_visits_before` do not checkpoint SQLite's
  WAL, unlike Clear History… (`delete_visits_since`), so removed rows
  can linger in `library.sqlite3-wal` until SQLite checkpoints on its
  own.
- **GitHub sign-in with a failed user request.** `finish_sign_in`
  stores an empty login name when `GET /user` fails. The code is
  dormant while `CLIENT_ID` is empty.
- **The reader does nothing for a page without an address.**
  `reader::show` returns without a word when the web view has no URL.
- **The zip listing's end record.** `zip_listing::find_end_record`
  does not check that the archive comment's length reaches the end of
  the file. A hardening note; no exploit was traced.
- **Password and code menus:**
  - Two "Code copied" notes within 5 seconds: the first note's timer
    hides the second one early.
  - If the passwords lock while the code menu is open under "Same as
    passwords", a code shown in the menu stays until its period ends.
  - `read_code_key` marks the code as damaged also when it is the
    login's own binding check that failed.
  - Saving a code with Replace deletes the old code before storing the
    new one, so a failed write leaves the login with no code.
  - The save offer's expiry check and the Settings reveal timer
    (`performSelector:afterDelay:`) keep their controller alive until
    they fire.
  - The form script's `lastSent` keeps the last captured user name and
    password in the page's content process, for its repeat check.

### Performance measurements of 2026-11-19

Measured on an Apple M5 Pro (24 GB, macOS 27.0.1) with the release
build of main 6d03845 (`scripts/bundle.sh`), run as a copy with its own
name, bundle identifier and data, and a temporary timing trace that is
not in the repository. Pages came from a local server: heavy pages with
1,500 articles, 12 pictures, a 400 KB script, 3,000 style rules and a
frame each. Every figure is the median of 5 runs, with the range.
Memory is the physical footprint of wong plus every process WebKit
started for it (web content, networking, GPU and small helpers).

"Cold" here means wong and its WebKit processes had quit and 15 seconds
had passed; the system's file cache could not be emptied (that needs
`sudo purge`), so system frameworks were already in memory. "Hot" is a
relaunch straight after quitting.

| Start (ms from launch) | Window ordered front | Window on screen | Start page loaded |
|---|---|---|---|
| First launch, empty data | 282 (267-433) | 379 (365-534) | 567 (557-613) |
| Cold, lists compiled | 287 (255-293) | 366 (325-390) | 427 (391-488) |
| Hot | 260 (245-263) | 337 (320-337) | 394 (377-396) |
| New window (⌘N) while running | 66 (43-75) | | 160 (156-223) |
| Restoring 50 sleeping tabs | 222 (218-227) | 480 (470-489) | 864 (837-878), first tab |

- **First launch:** the blocking lists were ready after 28.1 s
  (27.2-28.6) and wong's own process peaked at 643 MB (616-644) while
  WebKit compiled them (before the icon change below). With the lists cached they are ready in
  0.34 s (0.23-0.38), alongside the window.
- **Where a launch goes:** about 45 ms until `main`, 38 ms for AppKit's
  `NSApplication`, 53 ms to build the window, 5 ms for the first tab;
  the library, the menus, the lists' hash and the extensions took
  1-7 ms each. Setting the app icon from the bundled PNG took another
  64 ms and kept 32 MB of decoded pictures; it is skipped in the app
  bundle since 2026-11-19 (window ordered front 267 -> 226 ms, on screen
  347 -> 304 ms, start page 418 -> 367 ms; wong's process at rest
  78 -> 44 MB).

| Memory (MB) | Protection on | Protection off |
|---|---|---|
| At rest, start page | 171 (164-174) | 159 (147-164) |
| 10 heavy tabs | 919 (897-1002) | 793 (790-820) |
| 20 heavy tabs | 1654 (1615-1793) | 1460 (1411-1534) |
| Back to 1 tab, after 30 s | 189 (171-193) | 173 (160-177) |
| Back to 1 tab, after 60 s | 178 (166-193) | 171 (164-177) |
| 20 tabs restored asleep, 1 shown | 353 (266-383) | 223 (223-319) |

These figures are from before the two changes of 2026-11-19 below, so
wong's own process counts about 33 MB more than it does now. Each heavy
tab has a web content process of its own (about 70 MB here); with
protection on each such process is about 10 MB larger, because it holds
the compiled blocking rules. After closing back to one tab the web
content processes go, but wong's own process stays about 15 MB above
where it started. WebKit's GPU process alone varied between about 15
and 115 MB from run to run, which explains most of the spread.

Found and fixed then:

- **Closed tabs kept their content controller.** WebKit kept every
  closed, slept or previewed tab's `WKUserContentController` alive, with
  its scripts, while wong's message handlers were registered on it
  (`release_web_view` now removes them). Opening and closing 40 tabs:
  41 controllers left -> 1, heap growth 5.8 -> 1.9 MB, wong's process
  61.8 -> 57.4 MB.

Still open:

- **The tab list costs about 0.9 ms per tab on each refresh.** A refresh
  took 2-3 ms with one tab, about 20 ms with 21 and 45 ms (39-51) with 51.
  Selecting a sleeping tab among 51 kept the main thread busy for about
  300 ms in all (85 ms to show it, then about five refreshes while its
  page loaded); the page was ready after 374 ms. A sample showed 98% of
  that time rebuilding the rows: making buttons with
  `buttonWithImage:target:action:` (its `sizeToFit` alone was a third),
  making the placeholder symbol again for every row, and `NSBox`es.
  Keeping the rows when nothing they show changed (as the workspace
  header already does), or caching the placeholder symbol, would cut
  it; see "The tab rows themselves are still made anew each time" above.
- **A sleeping tab still has a web view.** It gives back its web content
  process, but an empty `WKWebView` with its configuration and scripts
  stays; with its row that is about 0.7 MB of wong's own process per
  tab (50 sleeping tabs: 44 -> 78 MB), and restoring 50 tabs made 50 web views before the
  window could draw (on screen after 480 ms instead of about 300 ms).
  Making the web view when the tab wakes would remove both.
- **One `WKBackForwardListItem` per closed tab stays in WebKit.** Its
  only holder is WebKit itself; about 160 bytes each.
- **The first launch converts the lists on the main thread.** The 65 ms
  conversion runs before the first window is built, so the start page
  arrives about 140 ms later on that one launch.
- Not measured: typing in the address field (it needs key presses, and
  the test sent none), and Safari for comparison.

### From content blocking by category (decision 87, ADR 0050)

- **Malicious sites are not a category yet (decision 87/5B).** The
  catalog takes a new `Category` with its lists, but the malware and
  phishing lists need more first: (1) the converter does not understand
  `$all` (60 to 87% of those lists would be skipped today); (2) blocking
  a page itself must stop the navigation and say why, which needs a
  "dangerous site blocked" page with a way back (and, per decision, maybe
  a way on); (3) the data goes stale within 12 hours, so the category is
  useless without updates, and decision 87/7B allows only updates the
  user starts; how to keep it fresh without automatic downloads is an
  open question for the owner.
- **Exceptions no longer cross categories.** With one merged list an
  EasyList exception (`@@||cdn.example/ads.js`) also lifted a matching
  EasyPrivacy block. Each category is its own WebKit list now, and an
  exception only reaches rules in its own category, whole-site
  `$document` exceptions included (security review H1). No breakage was
  seen; a site that breaks can be switched off with the shield.
- **Public suffixes are recognised by shape.** A whole-site exception is
  refused when its site is one label or looks like `com.tr` (two labels,
  the first of two or three letters, the last a country code). wong has
  no public suffix list; a real site of that shape (`bbc.co`) loses its
  whole-site exception, which errs towards blocking.
- **A selector WebKit cannot use costs its batch.** WebKit compiles a
  hiding rule with a selector it cannot parse and then hides nothing with
  that rule (up to 100 selectors). The converter now skips selectors that
  are not well formed, which caught 39 lines of EasyList, but it is no
  CSS parser: a well-formed selector WebKit does not support would still
  cost its batch. Found 2026-11-19 with a test copy of EasyList Cookie.
- **Switching a category reaches an open page at its next load.** The
  lists are attached to every tab at once, but WebKit applies a newly
  attached list's element hiding to a page only when it loads again
  (seen in the GUI check: the cookie banner went away after Reload).
- **Compile failures of an update were not seen in the GUI check.** The
  rollback for a copy WebKit refuses (its compiled parts removed, the
  previous copy kept) is in the code, but no test copy made WebKit refuse:
  it compiled even broken selectors. The checks before it (size, header,
  filter count, redirect, server error) were each seen to refuse a copy
  and keep the previous one.
- **The cookie notice category hides, it does not answer.** A few sites
  lock scrolling until their notice is answered; with the notice hidden
  the page then does not scroll. This is why the category is off by
  default.
- **The rule-limit refusal is only tested in unit tests.** Through the
  update button a category cannot reach it: the filter-count check
  (±50% of the bundled copy) refuses a copy long before its rules would
  pass four WebKit lists.
- **Requests carry the system's default headers.** A list update sends
  the User-Agent "wong", a fixed `Accept-Language: en` and no cookies or
  validators; the system's networking stack still adds `Accept: */*`,
  `Accept-Encoding` and `Connection` by itself (ADR 0050,
  "Measurements"). They are the same on every Mac.

### From the YouTube ads category (decision 88, ADR 0051)

- **It will break, and stays broken until a release.** YouTube changes
  its player often; the rules and the script change only with wong
  releases (no self-hosted list, by decision). Expect ads to come back,
  or in the worst case videos to stall, until the next release. The
  Settings note says to turn the category off then. Run
  `scripts/youtube-ads-check/run.sh baseline` before every release.
- **Server-side ad insertion would defeat it.** If YouTube stitches ads
  into the video stream, there is nothing to remove; not seen on
  2026-11-19.
- **Mid-roll removal is not proven.** No mid-roll came in any observed
  run, with or without the category.
- **Only signed out was tested.** Signed-in accounts may get YouTube's
  "ad blockers are not allowed" warning or playback limits; none was seen
  signed out.
- **YouTube's blocker probe is blocked by Ads.** EasyList blocks
  `static.doubleclick.net`, including the `ad_status.js` file YouTube
  fetches to see whether a blocker runs; exceptions do not cross
  categories, so the YouTube list cannot let it through. No warning was
  seen with it blocked; it is the first suspect if one appears.
- **Only www.youtube.com and m.youtube.com.** YouTube Music, Studio and
  YouTube players embedded in other sites keep their ads.
- **Switching reloads open YouTube tabs.** The script acts only on a new
  document, and a YouTube page left with the new lists but the old
  script state runs as "rules only", which can stall its video. So when
  the category or the switch for all blocking changes (or the category's
  lists become ready), every open top-level YouTube page whose script
  state changed is reloaded, also in workspaces that are not shown. A
  video playing there restarts from where YouTube resumes it.
- **The password fill was not re-tried in the GUI check.** After toggling,
  the check proved that every other user script (tab sound, Boosts and
  Zaps, page scroll, page menu, JSON, passwords) was still on the
  controller, by count and by object identity (a debug assertion); it did
  not fill a login on the local https test page, to keep away from the
  Keychain.
- **Extension scripts rely on WebKit's present behaviour.** WebKit's
  `removeAllUserScripts` leaves web extensions' content scripts in
  place, although `userScripts` lists them; wong therefore re-adds only
  the scripts that the removal really took (review M2). This is not
  documented by Apple and was seen on 2026-11-19 with a test extension;
  a debug assertion catches a script that goes missing or appears twice.

### From the ⌘-click fix (2026-11-20)

- **A ⌘-click that is not on a link can still send the next page to a
  background tab.** wong cannot see what a page's script does with a
  click, so it remembers any ⌘-click or middle-click on a page for one
  second (`model::modified_click::ANSWER_TIME`); a top-level `GET`
  navigation that the page's script starts in that second, or a
  `window.open`, opens in a background tab. A page that answers a
  ⌘-click on a button by loading another page in the same tab therefore
  loads it behind instead. A form the script submits (`POST`) and frames
  are not affected. Noted 2026-11-20 from the code; not tried in the
  app.

## Resolved

Entries that were fixed or answered after they were written, with what
fixed them. Newest last within each round.

### From the code audit of 2026-11-15 (ADR 0035)

- **A sleeping tab's set-up is done twice (F24).** `make_tab_in_store`
  installed the audio, style and scroll scripts on a content controller
  that `make_tab` replaced at once. Fixed 2026-11-19 (fde48b5, "install
  a new tab's page scripts once, in one place"): a tab put to sleep now
  gets its web view from `make_tab_in_store` alone
  (`tab_sleeping.rs`), which installs every page script once
  (`tab_lifecycle.rs`, `install_page_scripts`).

### From the sweep (decision 56c, ADR 0034 "Sweep")

- **Settings' pane picker is tight.** Seven words shared 504 points;
  "Containers" and "Extensions" nearly touched in English. Noted
  2026-11-15. Resolved 2026-11-18 by the Settings redesign (ADR 0040):
  the panes are listed in a sidebar 208 points wide
  (`settings_window/layout.rs`), and every pane was checked in English
  and Turkish with nothing cut.

### From the container proxies (decision 60, ADR 0037)

- **Private windows and proxies.** Answered by decision 61; Settings >
  Containers > Private windows picks the proxy they use (ADR 0037, last
  section). Updated 2026-11-18.

### From search shortcuts and the private-window proxy (decisions 60d, 61; ADR 0039, ADR 0037)

- **The Settings picker is tight in Turkish.** Resolved 2026-11-18 by
  the redesign (ADR 0040): the panes are listed in a sidebar, and every
  pane was checked in English and Turkish, dark and light, with nothing
  cut.
- **Light captures of alerts look grey.** The light screenshots were
  taken by forcing the light appearance on wong alone
  (`NSRequiresAquaSystemAppearance` in its defaults) while the system was
  dark; the system alert then drew a grey material. Noted 2026-11-18.
  Resolved 2026-11-18: the dialogs are wong's own and draw their card in
  the light tokens (ADR 0043).

### From the pages redesign (decisions 64 and 65, ADR 0041)

- **The new tab page is not redesigned yet.** Done 2026-11-18 (see
  "From the new tab page redesign" above); `style.css` is gone.
- **The certificate page showed no reasons in the test.** Explained and
  fixed 2026-11-18 (decision 67(b), ADR 0036 "A secure connection that
  brings no certificate"). On this Mac's network a filter answers port
  443 for every `*.badssl.com` host with a plain HTTP redirect, so no TLS
  handshake happens and there is no certificate to read or show (the
  error is `-1200` over `-9836`, with no trust object). The page now says
  so ("No certificate arrived: something answered without a secure
  connection …") and still offers no Show Certificate. Reasons and the
  panel for real certificates were checked with
  `expired-rsa-dv.ssl.com` and local servers with self-signed,
  wrong-host, untrusted-root and expired certificates.

### From the extension glue (ADR 0044)

- **Bitwarden's Chrome (MV3) popup kept spinning.** Fixed 2026-11-18.
  WebKit's tracking prevention deleted the website data of the
  extension's own origin, service worker registration included, because
  extension pages shared the tabs' data store, whose browsing had
  recorded user interaction, and an extension's background never gets
  any. The background died at launch, so the popup's port to it
  disconnected at once and the popup waited forever. Extension pages now
  have a data store of their own and a fixed origin per extension (ADR
  0044, "Extension pages get their own data store").
