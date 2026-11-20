# wong

<img src="assets/app-icon.png" alt="wong icon" width="128">

A simple, privacy-first web browser for macOS, written in Rust on top of the
system WebKit engine (`WKWebView`). The interface is native AppKit, so it looks
and behaves like a Mac app: Liquid Glass toolbar, system font, standard
shortcuts.

Status: feature complete for daily use, not yet distributed. Tabs (on top
or in a sidebar, your choice), address field, back / forward / reload,
private windows, workspaces, containers, English and Turkish interface,
built-in content blocking by category, history and bookmarks, downloads,
a reader view, a password manager with two-step verification codes and
web extensions.

New here? [Project layout](#project-layout) says where everything lives,
[Build and run](#build-and-run) and [Testing](#testing) how to work on
it, and [Architecture decisions](#architecture-decisions) why it is
built the way it is. The sections in between describe each feature as
the user meets it.

## Local files, JSON, images and media

**File > Open File…** (⌘O), Finder's Open With, dropping on the Dock icon,
`wong notes.html` in a terminal, or typing a path (`/…`, `~/…`) or a
`file://` address opens local files in tabs. A local web page loads its
pictures and style sheets from its own folder, never from elsewhere on
the disk.

JSON pages and files are shown as a readable tree in the system's
monospaced font: keys in the accent colour, punctuation quieter than the
data, a thin line down every level of indentation. A bar above the tree
has the Formatted / Raw picker, the number of keys (or items) at the top
level and the filter field; ⌘F puts the cursor in it. Clicking a key
copies its path. The viewer follows light and dark appearance and a
private window's colours, and it also works on hosts whose content
security policy forbids inline styles. Settings > Websites > JSON turns
it off.

Images (PNG, JPEG, HEIC, JPEG XL, AVIF, GIF, TIFF, BMP, SVG) show, and
audio and video in MP4, MOV, M4A, MP3, FLAC, WAV, Ogg and WebM play, both
as files and inside pages. AVI and MKV need decoders macOS does not have;
for those the tab says so and offers to open the file in its default app.
See [ADR 0031](docs/adr/0031-local-files-json-and-media.md).

## Downloads

Files are saved to `~/Downloads` and never overwrite an existing file. Each
one is marked with the macOS quarantine attribute, so Gatekeeper checks
downloaded apps before they open. The downloads button (in the sidebar's
footer, or in the toolbar with tabs on top) opens a panel with this
session's most recent downloads: click a finished one to see it in Finder,
pause a running one or stop it with its ×, open the Downloads folder or
clear the list. The list is not kept after quitting. If `~/Downloads` does
not exist, wong creates it when a file is saved or the folder is opened.

**Pause and resume.** A running download has a pause button in the panel
and in the library's list; a paused one says how far it was and has a
resume button. What WebKit needs to go on is kept in memory only, so a
paused download does not survive quitting: wong asks once before it quits
with running or paused downloads, and stops them when you agree. When a
server cannot continue a transfer, the download is listed as failed
("Could not be resumed") instead of paused. A stopped download's
unfinished file is removed.

**Where files go.** Settings > General > Downloads has "Save downloads
to" with **Choose…** (and **Use Downloads** to go back). A chosen folder
that is missing is created; if it cannot be, the file goes to
`~/Downloads` and its row says so. **Ask where to save each file** (off
by default) shows a save panel before each download starts, with the
file's name already made safe; a file you agree to replace there is moved
to the Trash, not overwritten. Wherever a file goes it keeps the
quarantine attribute and a safe, unused name. Private windows follow the
same rules and nothing about where their files went is kept: not in the
list after the window closes, not in the quarantine record, and not as
the folder the save panel opens in next time.

The first time a site starts a download, wong asks whether that site may
download, with "Remember my decision" already switched on, so a page cannot fill
the folder on its own. Remembered answers are listed in Settings > Websites
and in the site information panel, and can be forgotten there. Private
windows ask every time, whatever was answered in a standard window.

## Reader view

**View > Show Reader** (⇧⌘R) or the page button next to the address field
shows the article alone, in the system serif, light or dark like macOS. It
uses Mozilla's Readability (Apache-2.0, `src/services/reader/vendor/`), run where the
page's own scripts cannot reach it; the reader page itself runs no scripts.
The reading column takes its colours from wong's page design through its
own `--reader-…` properties, so a reader setting always wins over the
page design ([ADR 0041](docs/adr/0041-wong-pages-redesign.md)).

## wong's pages

Every page wong draws in a tab (history, bookmarks, View Source, the
error and "Open Anyway" pages, the reader, the JSON viewer and the new
tab page) shares one
style sheet, `src/services/internal_pages/assets/wong-pages.css`, in the
look of the redesign (decisions 64, 65 and 67c): neutral grey dark
surfaces or white in light mode, grouped cards with rows, filled buttons
with one primary, keycap hints, and a small orchid-to-gold icon tile.
They follow the system's light or dark appearance and Increase Contrast,
and load nothing from the network. See
[ADR 0041](docs/adr/0041-wong-pages-redesign.md). The sheet holds no
colour of its own; its colour tokens come from the theme files (see
[Changing colours](#changing-colours)).

## History and bookmarks

Everything stays on this Mac, in
`~/Library/Application Support/wong/library.sqlite3`. Private windows are
never recorded, and history older than the chosen period (30 days by
default) is removed at launch, once a day while wong runs, and as soon as
the period is changed in Settings.

- **History** menu: recent pages, Show All History (⌘Y), Clear History….
  Clear History… removes, for the last hour, today, today and yesterday,
  the last week or all time, any of: history, cookies and website data,
  cached files and the downloads list. Cookies are not ticked by default,
  so clearing history does not sign you out of sites.
- **Bookmarks** menu: Add Bookmark… (⌘D), Show All Bookmarks (⌥⌘B),
  Import Bookmarks… and Export Bookmarks…, and the bookmark tree. Import and
  export use the HTML bookmark file every browser reads and writes; imports
  go into their own folder, and `javascript:` bookmarklets are skipped.
- **Address field:** shows just the site (`example.com`) while you are not
  editing; clicking it or ⌘L shows the full address, selected.
- **Address field suggestions:** typing lists what Return will do, open
  tabs to switch to, matching bookmarks and history, and commands, each
  group under a small label; ↑ ↓ pick a row, Enter opens it, Esc closes
  the list. Addresses that start with what you typed come first, then
  bookmarks, then pages you visit often. Rows show the site's icon when
  the window has it, and their keys as small key labels.
- **Search engines:** Settings > General > Add Search Engine… adds an
  engine of your own: a name and an address with `%s` where the words
  go. The address must be `https://` and contain `%s` exactly once,
  after the site's name. An added engine can be chosen as the default.
- **Search shortcuts ("bangs"):** `!w rust` or `rust !w` searches
  Wikipedia for "rust"; the shortcut is matched as a whole word, in any
  case, at the start or the end. Typed alone (`!w`) it opens the site's
  front page. The first row of the list says what Return will do
  ("Search Wikipedia for “rust”"), and ⌘↩ opens it in a new tab. Built
  in: `!w` Wikipedia and `!wt` Wiktionary (Turkish editions in a
  Turkish interface), `!yt` YouTube, `!ddg` DuckDuckGo, `!k` Kagi, `!g`
  Google, `!gh` GitHub, `!maps` OpenStreetMap, `!r` Reddit, `!so` Stack
  Overflow, `!mdn` MDN. Settings > Search adds, edits, switches off,
  deletes, restores, exports and imports them, and can limit one to some
  containers: it then works only in workspaces that use them. Private
  windows use only the shortcuts for every container. A `!word` that is
  no shortcut is searched as typed, so DuckDuckGo's own bangs still
  work. Keywords of engines added earlier became shortcuts once (`w
  rust` is now `!w rust`). See [ADR 0039](docs/adr/0039-search-shortcuts.md).
- **Commands from the address field:** typing part of a menu command's
  name ("split", "zoom in", "yeni klasor") lists the matching commands,
  with their shortcuts, above the page suggestions; choosing one runs it
  as the menu would. Words match from their start, case and Turkish
  letters aside; input that looks like an address lists no commands.
- **Sidebar:** in the sidebar layout, top-level bookmarks and folders are
  listed under the tabs, each bookmark with its site's icon once the site
  was open (the icon is kept on disk for bookmarks); a folder opens as a
  menu.
- `wong://history` and `wong://bookmarks` are wong's own pages for searching
  history and organising bookmarks (rename, delete, folders, drag to move).
  A bookmark's row shows its site's icon when wong keeps one; a history
  row always shows a neutral letter, because a visit is no reason to keep
  an icon. Websites cannot open them or read their data.
- A site icon that is a dark mark on a clear ground (GitHub's) stands on
  a light plate in dark appearance, so it can be seen; in light
  appearance it is shown as the site made it.

## New tab page

New tabs show `wong://start`: a clock in large rounded numerals (the
24-hour or 12-hour format your Mac uses, updated each minute), a search
field that focuses the address field and, under it, your top-level
bookmarks as one row of favourite tiles. Settings > Tabs > New Tab Page
switches the clock, the favourites and recent sites on or off; the search
field always stays, so with everything off it is all the page holds. A tile shows the site's own icon when wong keeps one (see **Site
icons** below; the page reads it from wong itself and contacts no site),
else the site's initial. **Customise** in the corner has the same three
switches (clock, favourites, **Recently visited**: one small chip per
site, off by default); they are the Settings switches, so a change in
either place shows in the other. An empty page says how it fills up and
offers Import Bookmarks…. The search field sits where the address palette
opens.

The page is drawn on wong's shared page design (ADR 0041): the clock in
SF Pro Rounded bold, the search field as a card with the address field's
shortcut as a keycap (the one you set, `⌘L` by default; none when you
removed it) and the first three search shortcuts that work in every
window (`!w !yt !ddg` by default) as hints, and six favourite tiles. A
change in Settings shows on an open new tab page as soon as you look at
it again: when its tab or window comes to the front or the pointer comes
back to it. Links and switches are reached with Tab.

## Private windows

**File > New Private Window** opens a window that keeps nothing: no
history, no session, and cookies and site data only until it closes. It
is drawn in its own ink-tinted colours (window, page card, address
palette) and carries a small **Private** label in the middle of the
sidebar's footer, or in the toolbar when tabs are on top. Its new tab page says what a
private window keeps, in the window's indigo tint, and shows the clock,
search field and favourites as set, never recent sites. A private window never
adds to the site icon cache. A tab dragged out of a private window gets
a private window that shares its cookies (see **Tabs**); no other two
private windows share anything. Private windows connect directly unless
Settings > Containers > Private windows picks one of the proxies set
there (see **Workspaces**, "Proxies per container"), and they use only
the search shortcuts that apply to every container.

## Loading and errors

A thin accent line shows page loading progress and the Reload button turns
into Stop (⌘.). When a page cannot be opened (no internet, unknown site,
timeout, insecure connection, an address on the blocking lists), the tab
explains why in one sentence, lists what to check, and offers Try Again
(with the Reload shortcut as a keycap) instead of staying blank. When a
secure connection fails, the page says what is wrong with the site's
certificate (expired, made for another site, issued by the site itself,
an issuer this Mac does not trust) and **Show Certificate** lists what
the server sent. There is no way to open such a page anyway. A plain
`http://` page that wong did not open is explained in the same place,
with Open Anyway (see **Insecure pages**).

## Window and layout

Pages sit on a rounded card a few points in from the window edges, its
corners following the window's; a faint shade along its top shows when
the page is scrolled. Tabs
are in the sidebar by default; **View > Tabs on Top** switches to a tab
strip under a toolbar, shown only once there are two tabs, as in Safari.
There the page is the same card, and the tabs are pills at the strip's
leading end: the site's icon (or a globe), then the title, in the same
colours as the sidebar's rows. They are 200 points wide while there is
room and shrink together when there is not. A sleeping tab keeps its icon
and title, dimmed. A private window says "Private" in a capsule after the
navigation buttons; with the sidebar it says so in the middle of the
footer, where a standard window has its workspace switcher.
In the sidebar layout there is no toolbar. The sidebar has, from top to
bottom:

- a header row that never moves: the window buttons, then back, forward
  and reload (back and forward are shown faintly while there is nowhere to
  go), and the reader button at the far end, only for pages that read like
  articles;
- the address field, with the tracker shield inside it;
- the pinned tabs as a grid of tiles, four to a row;
- the workspace's name with **Clear** at its end, the workspace's tabs,
  and New Tab as the last row;
- the bookmarks, under a thin line;
- a footer of one line: the library button (and extensions) on the left,
  the workspaces in the middle, the downloads button on the right.

Drag the sidebar's right edge to resize it.

**Clear** (also **Window > Clear Tabs**) closes the unpinned tabs of the
shown workspace at once, without asking. Pinned tabs and Essentials stay,
and ⇧⌘T (Reopen Closed Tab) brings the closed tabs back one by one, up to
the last hundred. Private windows have no Clear, because their closed tabs
are never remembered.

- **Focus mode:** **View > Focus Mode** (⇧⌘F) leaves only the page: no
  sidebar, toolbar, tab strip or window buttons, and the page runs to the
  window's edges. The sidebar does not jump out when the pointer brushes
  the left edge; rest the pointer there for a moment, or press ⇧⌘L. ⇧⌘F
  again brings everything back.
- **Compact mode:** **View > Show or Hide Sidebar** (⇧⌘L) hides the
  sidebar and the page fills the window. Move the pointer to the left edge
  and the sidebar slides in over the page; move away and it slides out.
- **Address palette:** ⌘L and new tabs open the address field large in
  the middle of the page, in one opaque panel that also holds the
  suggestions and the key hints; Enter opens the page, Esc closes it.
  Clicking the address field edits it in place, with the same list in a
  panel under the field.
- **Site icons:** tabs show the site's icon. wong loads it once per site
  and window from the site that is open (no icon services, no cookies).
  Icons of sites you have bookmarked or have open in a tab are also kept
  in `~/Library/Application Support/wong/site-icons/`, so bookmarks,
  favourites and tabs restored asleep show their icon after a restart.
  Only the picture is stored (redrawn at 64 pixels at most and saved as
  PNG, under a name that is a hash of the site's host). Nothing is kept
  for sites you only visited or for private windows; an icon is removed
  once no bookmark and no open tab is on its site, and all of them when
  you clear website data. The cache makes no request of its own.

Everything that appears for a moment over the window (the ⌘L address
palette and its suggestions, the site, Boost, theme, downloads and
certificate panels, the find bar, the ⌃Tab switcher, the tab preview,
Glance's buttons and the library) is drawn in the Settings window's
colours in LookAway's shapes: a surface 24 points round with a thin
rim, inner cards 14 points round, capsule buttons and segments, and key
hints in keycaps (the palette's footer: ↑↓ select, ↩ open, ⌘↩ new tab,
esc close). The downloads panel shows the running download's progress
as a big rounded number. The blue accent marks only what is switched on
and the field being typed in ([ADR 0042](docs/adr/0042-transient-surfaces.md)).

## Workspaces

Workspaces keep tabs apart by purpose. The marks in the middle of the
sidebar's footer switch between them: a short bar for the shown workspace,
a dot for each of the others (their names are the tooltips). Right-click a
mark to add a workspace (name and icon), and the bar to edit or delete the
shown one. The New / Edit Workspace dialog shows sixty icons as a grid, ten
to a row: click one, or Tab to the grid and move with the arrow keys
([ADR 0038](docs/adr/0038-icons-for-workspaces-and-containers.md)). The Window menu has the same commands
and ⌃⌘] / ⌃⌘[ for the next and previous workspace. A tab's menu moves it to
another workspace. Each window shows one workspace at a time; the others'
tabs wait and are saved with the session. Private windows have no
workspaces. A workspace can have a colour (New / Edit Workspace),
which tints the window while it is shown. Swipe sideways with two
fingers over the sidebar to move to the next or previous workspace.

**Window > Workspace Theme…** gives the shown workspace a gradient instead
of a single colour, like Zen's theme picker: pick one of the ready-made
gradients or up to three colours of your own, and set how strongly it
shows. "No theme" goes back to the plain colour. The panel sits over the
page's corner; a click beside it or Esc closes it. The workspace's
colour is also the window's one accent: the address field's outline and
caret while you type, the outline of the pinned tile you are on, the
shown workspace's bar in the footer, the split view's focus line and the
loading line. Selected tabs stay neutral. Without a colour the accent is a
quiet blue.

**Site routing:** a tab's menu has **Always Open This Site In**: pick a
workspace, and pages of that site opened from the address field or another
app go there (switching to it). Settings > General lists the routes.

**Containers** keep cookies and site data apart, as in Zen: give a
workspace a container (Personal, Work, Banking, Shopping or your own) in
**Window > Edit Workspace**, and its tabs get their own cookie jar, so you
can be logged in to the same site differently in two workspaces. Settings >
Containers adds, edits (name, colour, icon) and deletes containers; a
deleted container's data is removed the next time wong starts. A container
has an icon from the same grid as workspaces, drawn in its colour wherever
the container is shown: the workspace dialog, the sidebar heading and
Settings. Containers saved before icons show a dot in their colour until
they are edited (the four defaults get their icons at once).

**Proxies per container:** in Settings > Containers, **Proxy…** beside a
container sends that container's traffic through an HTTP (`CONNECT`) or
SOCKS5 proxy, with an optional user name, password and excluded domains;
the row "No container (shared)" does the same for workspaces without a
container. Other containers are not affected. **Private windows:**
under the list, a pop-up picks which of these proxies private windows
open with (none by default); they follow it when it changes, and when it
is removed they open without one and the pane says so. The
password is kept in the macOS Keychain, the rest with the containers.
When the proxy cannot be reached, pages fail instead of going around it.
WebKit keeps using connections that were open before a change, so wong
offers to restart after one. See [ADR 0037](docs/adr/0037-container-proxies.md).

## Glance

⌥-click a link to preview it over the current page without opening a tab.
Beside the preview: Close, **Open as Tab** (keeps the page) and **Open in
Split View**. Click the dimmed page or press Esc to close it. (In Safari
⌥-click downloads a link; wong follows Zen here.)

## Split view

Right-click a tab and choose **Open in Split View** to show it next to the
current tab; up to four tabs fit (four as a 2×2 grid). Click a pane to work
in it; it is outlined, and the address field follows it. **View > Close
Split View** shows one tab again. Each workspace keeps its split view, and
it comes back with the session.

You can also drag a tab from the list onto the page: the right half lights
up, and dropping the tab there opens it beside the current one.

⌘-click tabs to select several (⇧-click selects a range from the current
tab). A selected tab's menu then offers **Split N Tabs** (two to four),
**Close N Tabs** and Move to Workspace for all of them; a plain click ends
the selection.

## Tabs

When a download starts, its symbol flies from the page to the downloads
button (not with Reduce Motion on).

**View > Show Library** (⌥⌘L), or the library button at the left end of
the sidebar's footer, turns the sidebar into the library: the header row
stays, and a picker with three segments takes the address field's place.
**Downloads** lists this session's downloads (a finished picture shows a
small preview; click a finished one to see it in Finder), **History** the
recent pages under day headings with a search field, **Bookmarks** the
bookmark tree. Rows look like tab rows and lead with the site's icon when
wong has it; a site that is only in the history never gets its icon
stored for that. Pages open in a new tab. The library button, ⌥⌘L or Esc
bring the tabs back.

**Window > New Live Folder…** adds a live folder to the shown workspace:
the latest entries of a news feed (RSS or Atom) or the open issues or pull
requests of a public GitHub repository, at the top of the sidebar. Click
an entry to open it in a new tab; click the folder's header to open or
close it, and right-click it to refresh, rename or remove it. wong fetches
these addresses itself, over HTTPS only, without cookies, every 30 minutes
and on Refresh; the entries are kept in memory only. Settings > Privacy
lists every address and can remove it. To see private repositories, sign
in to GitHub in Settings > Privacy: wong shows a code to enter on
GitHub, may then read only issues, pull requests and repository names in
the repositories you choose, and keeps the token in the Keychain, sending
it only to api.github.com.

When a tab you are not looking at plays sound, a card at the bottom of the
sidebar shows it with play/pause; its title takes you to the tab and its ×
stops the sound.

Tabs you have not looked at for a while (30 minutes by default; Settings >
General > Sleep tabs) go to sleep: they give back their memory, look dimmed
and load again, history included, when selected. Pinned tabs, tabs
playing sound and tabs using the camera or the microphone stay awake; a
tab's menu can also put it to sleep at once.

**Essentials** are pinned tabs every workspace shares: choose Add to
Essentials in a tab's menu and the tab stays at the front of the pinned
grid whichever workspace you switch to (its tile has a thin outline). A
pinned tab remembers the page it was pinned on; when it has
wandered off, its menu offers **Back to Pinned Page**.

In the sidebar, tabs can be kept in folders: a tab's menu has **Add to
Folder** (a new folder or an existing one) and **Remove from Folder**, and
with several tabs selected **New Folder with N Tabs**. Click a folder's
header to open or close it (a closed folder still shows the tab you are
on); right-click it to rename it, remove it (its tabs stay) or close its
tabs. Folders are kept with the session.

**Sharing setups:** Window > Export Workspace…, a folder's Export
Folder…, View > Export Split View… and the Boost editor's Export… save a
small `.wong` file with just the addresses, names and looks. File >
Import… reads one, says what it holds and asks before opening anything; a
workspace arrives as a new workspace with its tabs and folders. Only web
addresses are imported, never cookies or history. A Boost's own CSS is
never shared: exports leave it out and imports drop it, because on
someone else's site it could read what they type.

**View > Site Information…** (also in the shield's menu) shows what wong
does and keeps for the shown site in one panel. Its header has the site's
icon and name, whether the connection is secure, and one switch: content
blocking for this site. Under it is a short list: trackers and ads, the
blocking categories in use, cookies from other sites, camera and microphone, location and
downloads, each with where it stands (blocked, allowed, ask each time).
A remembered answer has **Forget** beside it. Then come the site's own
settings (pop-up windows, autoplay with sound, JavaScript; see **Per-site
settings**), and a changed zoom level is listed with **Reset**. Then come the site's Boost and hidden elements,
**Show Certificate…** for an https page (the certificates the server
presented, the site's own first: name, organisation, issuer, validity
and SHA-256 fingerprint of each; it only shows), and **Remove cookies
and data…**, which clears the site from the tab's
own cookie jar (a container's, in a container workspace) and reloads the
page. The panel counts nothing. If a site looks broken, turn the switch
off for it.

**View > Boost Site…** changes how the shown site looks, in a panel over
the page's corner: font, brightness, contrast, saturation, inverted
colours and your own CSS. Changes apply at once and are kept for
that site. **View > Zap Elements…** hides parts of a site: the element
under the pointer is outlined, a click hides it (now and on later visits),
and Esc ends picking; **View > Show Hidden Elements** brings them back.
Settings > Websites lists boosted and zapped sites. Private windows offer
neither, so they never store which sites you visited, and show every site
as it is: a saved Boost or Zap is not applied there, because a site can
notice it.

**Tab previews:** rest the pointer on a tab that is not the one on screen
and, after half a second, a small card shows the page's title, its site
and a picture of the page. The picture is taken at that moment and
dropped when the card closes; nothing is cached, so a private window's
pages are never pictured anywhere else. A sleeping tab is not woken: its
card has the title and the site only. Settings > Tabs turns previews
off. With Reduce Motion on the card appears without a fade.

**Moving a tab to another window:** drag a tab out of the sidebar or the
tab strip and let go over the desktop (or another app) and it opens in a
new window where you dropped it; let go over another wong window and it
moves there, at the place in the tab list you dropped it on (at the end
when dropped elsewhere on that window). Without dragging: **Move to New
Window** in the tab's menu and **Window > Move Tab to New Window**. The
page moves as it is, without reloading: its history, what you typed and
what it plays come along. A sleeping tab, one of wong's own pages and a
tab going to a workspace with another container move as an address,
which is opened in the other window. Pinned tabs and Essentials stay in
their window; a tab leaves its folder and its split view behind (a split
view of two ends). A standard tab never enters a private window and a
private tab never leaves its own: its new window shares the private
window's cookies and is the only window that does. The window's only tab
can be dropped on another window (its window then closes) but gets no
new window of its own.

Drag a tab to reorder it. Double-click a tab's title (or choose Rename Tab
in its menu) to give it your own name; an empty name goes back to the page
title, and names are kept with the session. ⇧⌘T reopens recently closed tabs (kept in memory
only). wong saves the open windows and their tab addresses to
`~/Library/Application Support/wong/session.json` when it quits, and every
30 seconds while it runs if something changed, so a crash loses at most
half a minute. They open again at the next launch, local file tabs
included; private windows are never saved. When the last window was closed
before quitting, that window comes back. A session file that cannot be
read is not overwritten: it is kept next to the new one as
`session.json.unreadable-<time>`. Closing the last tab of a workspace
shows the window's next workspace that still has tabs; the window closes
only when none has. Choose the layout in **View > Tabs on Top** or **View > Tabs in Sidebar**; every
open window switches at once and the choice is remembered. Links opened with
⌘-click or the middle mouse button go to a background tab next to the current
one; links that ask for a new window open as a new tab. This also holds
for links a page follows in its own script (`location.href = …` or
`window.open(…)` in answer to the click), which WebKit reports without
the modifier: a script navigation from the clicked page within a second
of a ⌘-click or middle-click opens in a background tab, as in Chrome and
Firefox (`model::modified_click`).

**Pinned tabs:** right-click a tab (or use the Window menu) and choose
Pin Tab. Pinned tabs stay at the start of the tab list and are compact:
the site's icon (or initial) in the top strip, tiles four to a row above
the tab list in the sidebar, where the tile of the tab you are on is
outlined in the accent colour. ⌘W does
not close a pinned tab; it shows the next unpinned tab instead (like
Safari). Close Tab in the tab's menu still closes it.

**Muting a tab:** a speaker appears on tabs that play sound; click it, or
choose Mute Tab in the tab's menu or the Window menu. Muted tabs show a
crossed-out speaker. Pinned and muted tabs come back with the session.

## Languages

The interface follows the macOS language list (Turkish or English, otherwise
English). **wong > Language** fixes a language and applies it immediately.
Strings live in `src/localization/`, one file per language; adding a language
is one new file plus one enum variant, and the compiler lists every string
that still needs translating. The names of the workspace and container icons
are a table of their own (`icon_names.rs`), checked by a test instead.

## Privacy

- No telemetry, crash reporting or update checks. The browser makes no network
  requests of its own; only the pages you open do, and extensions you
  install yourself. Two additions: a page's own icon, loaded once from
  that same site inside the page (see Window and layout), and live
  folders you add yourself (see Tabs), which wong fetches every 30 minutes
  without cookies; Settings > Privacy lists every such address.
- **Temporary crash journal, local only.** When wong crashes it writes a
  text file to `~/Library/Logs/wong/` (Help > Show Crash Logs): the
  error and where in the code it happened, a backtrace, the version and
  macOS version, and the last 50 steps before it (tabs and windows
  opened, closed or selected, ⌘L, pages loading or failing, dialogs,
  downloads, Settings panes, extension buttons), with sites by host name
  only: never full addresses, never search words ("search" instead),
  never page content, and "private window" instead of any host in
  private windows. At most 20 files are kept. Nothing is sent anywhere,
  so "no crash reporting" still holds. It is temporary: deleting
  `src/services/crash_journal.rs` and the one-line calls to it removes it
  ([ADR 0046](docs/adr/0046-temporary-crash-journal.md)).
- Content is blocked by category, each with its own bundled lists,
  applied by WebKit before a request leaves the page: **Ads** (EasyList)
  and **Trackers** (EasyPrivacy) are on by default; **Cookie notices**
  (EasyList Cookie), **Social widgets** (Fanboy Social), **Annoyances**
  (four EasyList annoyance lists), **Turkish sites** (AdGuard Turkish)
  and **YouTube ads** (wong's own rules and page script, below) are
  switches in Settings > Privacy. The shield inside the address field
  shows the state and turns protection off for one site when a site
  misbehaves; one switch in Settings turns all blocking off. The lists ship
  with the app (see [`filter-lists/README.md`](filter-lists/README.md) for
  sources and licences) and are downloaded only when you press **Update
  Lists** in Settings > Privacy: from each list's own fixed https address,
  without cookies, checked for size, header, filter count and that WebKit
  compiles them, and kept beside the bundled copies, which **Use Bundled
  Lists** brings back. Each list's server then sees your IP address and
  the time, the network sees the servers' names (DNS and TLS), and which
  lists are fetched shows which categories are on; nothing is ever
  fetched by itself
  ([ADR 0050](docs/adr/0050-blocking-categories.md)).
- **YouTube ads** (off by default) removes pre-rolls and ad cards on
  www.youtube.com and m.youtube.com. Rules alone cannot do it there, so
  besides two rule lists written for wong it adds a small script to
  YouTube's pages that deletes the ad decisions from the player's data
  before the player reads them; it talks to nothing, sends nothing and
  changes nothing on any other site. YouTube changes how it serves ads
  often, so it can stop working or stop videos from playing until the
  next wong release: turn it off then. Its rules and script change only
  with app releases, never through **Update Lists**; each release is
  checked with `scripts/youtube-ads-check/run.sh`. Blocking YouTube's
  ads is against YouTube's terms; the switch is your choice
  ([ADR 0051](docs/adr/0051-youtube-ads.md)).
- Hosts on WebKit's list of sites known to support HTTPS are upgraded from
  `http://` to `https://` before any request is sent. Other `http://`
  pages are not opened: wong cancels them before anything is sent and the
  tab says the site has no secure connection, with **Open Anyway** (see
  **Insecure pages**). Only this Mac and its local network open over
  plain http without asking.
- The user agent carries the version of the Safari installed on this Mac
  (read from disk at launch), so wong keeps looking like the Safari most
  people have.
- A site's first download asks "Allow downloads from this site?"; the
  answer is remembered for that site (never in private windows).
- WebKit's Intelligent Tracking Prevention stays on, which blocks
  third-party cookies.
- Private windows (⇧⌘N) use a fresh in-memory data store each; no history,
  session, cookies or site data is written to disk and two private windows
  never share cookies. Files you download are saved as usual, listed only
  in private windows, and their quarantine data leaves out where they came
  from.
- Clearing history also forgets recently closed tabs, and deleted history
  is overwritten in the database rather than left in free space.
- Local files are never turned into a search: a typed path or a file
  opened from Finder always opens as a file, and a local page may read
  only its own folder.
- Default search engine is DuckDuckGo; Settings > General offers
  Startpage, Brave Search, Kagi and Ecosia, and takes engines of your
  own (see **History and bookmarks**, "Search engines"). wong asks an
  engine or a search shortcut's site for nothing by itself: no
  suggestions while you type, no icons. A site is contacted only when
  you search with it.
- The user agent matches Safari, so wong users blend into the largest crowd
  instead of carrying a unique token.

The settings live in [`src/services/web_view_configuration.rs`](src/services/web_view_configuration.rs)
and [`src/services/content_blocking/`](src/services/content_blocking/).

The first launch after the lists change takes up to about 40 seconds while
WebKit compiles them: the window opens at once, a "Getting protection
ready" note covers the tab, and pages load as soon as protection is ready,
never before. After that, launches are instant. Turning a category on for
the first time compiles only that category (under a second for each
optional one) and the note names it; turning categories on and off later
is instant. With protection turned off nothing is compiled.

## Video and sound

Videos that would start with sound wait for a click (muted previews still
play); Settings > Websites can allow them. The setting applies to new
tabs, and to an open tab from its next page. A single site can be set
apart, to allow or to block, in its site information panel (see **Per-site
settings**). Videos and pages can go full screen.

## Per-site settings

**View > Site Information…** lists, under the permissions, what can be
set for the shown site alone:

- **Pop-up windows:** *Blocked* (the default: a page may open a window
  only on a click), *Ask each time* or *Allowed*. With Ask, a window a
  script wants is not opened; wong asks, and with your yes opens the
  address in a tab the asking page has no hold on. Links that open in a
  new tab are never asked about.
- **Autoplay with sound:** *As in Settings*, *Allowed* or *Blocked*.
- **JavaScript:** a switch. Off, the page's own scripts do not run;
  wong's reader, JSON viewer and Boosts still work.
- **Zoom**, while it is not 100 %, with Reset (⌘+ / ⌘− set it, as
  before).

A choice belongs to one origin (scheme, host and port), like the
permission answers, and applies at once: the page is loaded again where
that is needed. Settings > Websites > Site settings lists every choice
and zoom level with **Forget**, which puts the site back on the default.
A private window does not use the stored choices and stores none: it
starts every site on the defaults and keeps what you change in it until
it closes. See [ADR 0036](docs/adr/0036-feature-round.md).

## Camera, microphone and location

When a site asks for the camera or microphone, wong asks you first (after
macOS's own one-time permission for the app), naming the site. "Remember my
decision" stores the answer for that site; private windows never store
answers and never use stored ones: they ask every time, so a site cannot
tell from a silent yes or no what you answered in standard browsing.
Location requests are refused by default; Settings > Privacy >
Location: Ask turns on the same kind of question for location. Remembered
answers are listed in Settings and can be forgotten.

While a page uses the camera or the microphone, its tab shows a red
camera, microphone or both next to its title, and so does the address
field for the tab you are looking at. Click the mark to stop it, or use
**Stop Camera** / **Stop Microphone** in the tab's menu (right-click the
tab); the page has to ask again to use the device again. Such a tab
never goes to sleep.

An answer belongs to one origin: the scheme, the host and the port
together. Allowing `example.com` says nothing about `www.example.com` or
`example.com:8443`; each is asked on its own. See
[ADR 0033](docs/adr/0033-privacy-round.md).

## Insecure pages

wong opens sites over a secure connection. When a link, a typed address
or a restored tab asks for a page over plain `http://`, nothing is sent:
the tab shows "This site has no secure connection" with the address and
**Open Anyway**. Choosing it allows that one host (not its subdomains)
until wong quits; in a private window, until the window closes, and only
there. The allowance is kept in memory, never on disk, so every session
starts without any. A download link over plain http is refused the same
way.

Opened without asking, because they stay on this Mac or its network and
cannot have a trusted certificate: `localhost` and `*.localhost`, Bonjour
names (`*.local`), and the addresses `127.0.0.0/8`, `10.0.0.0/8`,
`172.16.0.0/12`, `192.168.0.0/16`, `169.254.0.0/16`, `::1`, `fc00::/7`
and `fe80::/10`. A name of one word (`http://router/`) is asked about.
The rule is the same in the packaged app and in a development build. See
[ADR 0036](docs/adr/0036-feature-round.md).

In a container (or the shared store) with a proxy, plain http pages of
the overlay networks I2P and Yggdrasil open without the explanation and
without the warning: names under `.i2p` and `.ygg`, and Yggdrasil
addresses (`200::/7`). Those networks encrypt end to end by themselves.
Without a proxy, or for a domain the proxy excludes, they are treated
like any other http site ([ADR 0037](docs/adr/0037-container-proxies.md)).
A private window with a proxy (Settings > Containers > Private windows)
does the same. Typed without a scheme, `name.i2p` and `name.ygg` (with
a path or not) open as `http://`, since those sites have no https;
without a proxy the explanation page then says why nothing loaded.

Pages loaded over plain `http://` show a warning triangle inside the
address field, at its leading edge, where a secure page shows nothing.
A page wong shows instead of an http site (the explanation above, or a
failed load) shows none: nothing was loaded over http.
There is no text beside it and nothing outside the field; "Not Secure" is
the symbol's tooltip and what VoiceOver says. The triangle is outlined and
quiet on an ordinary page and turns filled and red when the page has a
password field (also one the page adds later). Clicking it explains the
risk. The check for password fields runs where the page's own scripts
cannot see it.

## Context menu

A right click on a page shows wong's own items first: for a link, Open
Link in New Tab, in a Background Tab or in a Private Window, Download
Linked File, Bookmark Link… and Copy Link; for a picture, Open Image in
New Tab, Save Image… and Copy Image; for selected text, Search with your
default search engine and Copy; for the page itself, Back, Forward,
Reload, Bookmark This Page…, Save Screenshot…, Share… and View Page
Source; a link has Share… too. Below them stay the
system's items as WebKit provides them (Look Up, Translate, Speech,
Services, spelling), in the system's language.

Only web addresses (`http`, `https`) can be opened, saved or bookmarked
from the menu; a link to anything else can only be copied. Saving a file
asks like any download. In a private window, Open Link in Private Window
opens a tab in that same window. WebKit's own items that open separate
windows, download without asking or search in another app are not
shown. See [ADR 0036](docs/adr/0036-feature-round.md).

## Sharing a page

**File > Share…** opens the macOS share picker (AirDrop, Mail, Messages,
Notes and so on) for the page you are looking at; **Share…** in a
page's context menu does the same for the page or, on a link, for the
link. What is shared is the address, with the page's title as the
subject. A private window shares the address only, and a link is always
shared by its address alone. wong's own pages and local files are not
shared. wong gives the picker the title and the site's icon itself, so
macOS does not load the page a second time to show them. See
[ADR 0036](docs/adr/0036-feature-round.md).

## Page source and developer tools

**View > View Page Source** (⌥⌘U), also in a page's context menu,
opens the page's source in a new tab: plain text in a monospaced font
with line numbers, read-only, with nothing in it that runs. The text is
taken from the page as the tab has it, so nothing is requested again;
it is the document as it is now, after the page's scripts ran. The
source tab is not recorded in the history and not restored after a
restart.

**Settings > General > Developer** (off by default) lets Safari's Web
Inspector look into wong's pages: in Safari, Develop menu, this Mac,
wong. Other developer tools on the Mac can then do the same, which is
why it is a switch. Pages in private windows can never be inspected.
wong has no inspector window of its own: WebKit gives apps no public
way to open one. See [ADR 0036](docs/adr/0036-feature-round.md).

## Passwords

wong keeps the passwords of the sites you log in to, on this Mac only:
in the macOS Keychain (login keychain), one item per login, never sent
to any server ([ADR 0048](docs/adr/0048-password-manager.md), with the
threat model).

- **Saving.** After you log in to a secure (https) site, with a form or
  a page that logs in by script, a bar at the top of the page asks
  **Save password for example.com?** with **Never** and **Save**, and
  ✕ for not now. When that site and user name are saved with another
  password, it asks **Update password?** instead. Never remembers the
  site for the container you are in; Settings > Passwords lists those
  sites with Remove. Private windows never show the bar and never save.
- **Filling.** Nothing is filled when a page loads, unless you turned on
  auto-fill for that login (below). Click a user name
  or password field (or press ↓ in it) and a small menu lists the saved
  logins for that exact site; pick one. A page moving the focus by
  itself never opens the menu, and a click in the moment the menu
  appears does not pick anything. **Edit > Fill Password** (⌘\\) shows
  the same menu for the field you were in, or for the page (on layouts
  where `\` needs Option, such as Turkish Q, press ⌘⌥ and the key that
  types `\`). Only fields
  you can see on screen get values, so hidden fields a page plants to
  catch passwords stay empty.
- **New passwords.** In a sign-up or change-password field the menu
  offers **Use Strong Password**: 24 letters and digits in four readable
  groups (`maqPo2-surZe3-jukCi4-fehSe2`, about 81 bits), drawn from the
  system's secure random source, with **Generate Another** below it. The
  site's own limits come first (`maxlength`, `minlength`, a simple
  `pattern`, Apple's `passwordrules`); when they cannot be met, the menu
  says so. The password goes into the field and its confirmation, and
  the save bar appears when you send the form (also on a site answered
  "Never"); nothing is saved without it. In a private window the menu
  says the password will not be saved. Settings > Passwords sets the
  length (12 to 64), the groups and symbols.
- **Auto-fill on this site** (off unless you turn it on: in the save bar
  or with Edit… for one login) fills that login once after its page
  loads, only when wong is already unlocked (it never asks on page
  load), only in the page itself (never in a frame), only when that
  login is the one login for the site and was saved on exactly this
  site (not through "Also subdomains"), the form posts to the same site,
  and the tab was not sent there from another site (a redirect, a link,
  a script; until you next type an address or open a bookmark in it).
  Private windows never auto-fill. The rules are in
  [ADR 0048](docs/adr/0048-password-manager.md), "Phase 2".
- **Which logins a page sees.** The exact origin it was saved on:
  scheme, host and port, https only (`www.example.com`,
  `example.com:8443` and look-alike names are other sites). A login
  with **Also subdomains** also fills sites under the host it was saved
  on. A login belongs to the container it was saved in; **All
  containers** offers it everywhere. Private windows may fill logins
  saved without a container and all-container ones. A frame from
  another site inside a page (an advert, an embedded login) is never
  filled and never listened to.
- **The lock.** Showing, copying or filling a password first asks for
  Touch ID or your Mac's password, then stays unlocked for 15 minutes
  (Settings > Passwords: every time, 1, 5, 15 or 60 minutes). wong
  locks at once when the screen locks, the screen saver starts, the Mac
  sleeps, you switch users or wong quits; **Lock Now** does it by hand.
- **Settings > Passwords** lists every login (site, user name,
  container) with a search field, **Show** / **Hide** (a shown password
  hides itself after 30 seconds), **Copy** (the pasteboard is marked
  concealed and cleared after a minute), **Edit…** (user name,
  password, All containers, Also subdomains, Auto-fill) and **Delete…**.
- **Security:** **Check Passwords** (after Touch ID or your password)
  finds weak passwords (short, easy to guess, or among the 3,000 most
  common) and passwords used for more than one login, on this Mac only:
  nothing is sent anywhere, and the result is kept in memory until the
  lock closes (a minute when the lock asks every time). The counts show
  above a switch that lists only those
  logins; rows say "weak" or "reused".
- **Import Passwords…** reads an unencrypted export of Bitwarden (JSON
  or CSV), Chrome and other Chromium browsers, Firefox or Safari (CSV;
  the format is told by its first line), once and without copying it:
  each login with a secure address
  becomes a login of the container you choose (or of all containers).
  Notes, cards, logins without an https address or without a password,
  and logins saved already are counted and left out; a saved login with
  another password is never overwritten. It asks for Touch ID or your
  password before it saves, and afterwards offers to move the export,
  which holds your passwords unencrypted, to the Trash. Encrypted
  Bitwarden exports cannot be read and are recognised as such.
- **Export Passwords…** writes every login to a CSV file in Bitwarden's
  columns, which Bitwarden and wong read back. It warns first that the
  file is not encrypted, then asks where to save it (starting in
  Downloads, away from folders iCloud syncs), then asks for Touch ID or
  your password again even while unlocked. The file is readable by you
  only and left out of backups; delete it once imported (until then
  Spotlight may index it).

- **Verification codes** (two-step, TOTP; [ADR 0049](docs/adr/0049-verification-codes-and-passkeys.md)).
  A login can keep its code: SHA-1, SHA-256 or SHA-512, 6 to 8 digits,
  any period from 1 to 300 seconds, and Steam Guard codes (no
  counter-based HOTP). Add one with **Add Code…** on a login in Settings
  > Passwords, or **Add Code for …** in a code field's menu, from the
  setup key or `otpauth://` link, a QR image file, a QR image on the
  clipboard, or the QR code in the current tab (read on this Mac, no
  screen-recording permission); wong shows what it read and saves after
  you confirm. In a one-time-code field, click it (or press ↓, or ⌘\) and
  the menu offers the code with its countdown. By default every code asks
  for Touch ID again, even while passwords are unlocked (Settings >
  Passwords > Verification codes: **Ask every time** or **Same as
  passwords**). After you fill a password whose login has a code, the
  code is copied (concealed, this Mac only, cleared after 60 seconds) and
  the page says **Code copied**. A fill asks for Touch ID at most once:
  when the fill itself asked, the copy asks nothing more; when passwords
  were already unlocked and codes ask every time, that one prompt is for
  the code, and cancelling it only skips the copy. It never happens in
  private windows or on auto-fill (a switch in Settings). Imports bring Bitwarden's codes (`login.totp`) with their
  logins; **Import Codes…** reads a Google Authenticator export QR code
  and lets you confirm which login each code belongs to. The export
  writes codes back as `otpauth` links. Keeping a code next to its
  password means whoever unlocks wong has both; keep recovery codes
  elsewhere.
- **Passkeys are not supported yet.** They need an Apple entitlement
  wong does not have; until then a field that asks for a passkey says so
  in its menu, and sites fall back to their password or report an error.

## Site logins

Sites that ask for a user name and password with HTTP authentication (router
and server panels) get a login sheet naming the site, with a warning when
the connection is not encrypted. Credentials last for the running session
only and are never written to disk.

## Uploading files

File inputs on web pages open the standard macOS file picker.

## Extensions

**Settings > Extensions > Add Extension…** installs a Chrome or Firefox
extension from a folder or `.zip` that contains a `manifest.json`. wong
copies it, shows what it asks for, and only runs it after you agree.
Each extension gets a toolbar button that runs its action or opens its
popup. Extensions can be switched off or removed in the same list, and
those with settings get an **Options…** button. Extensions may open new
windows but never private ones, and never run in private windows.

The toolbar button follows the extension: its icon, title, badge (a small
capsule in the accent colour) and whether it is enabled, for the tab you
are on. Right-clicking it shows the items the extension added there.
Extension keyboard shortcuts (`commands`) work in standard windows, but
only for keys that neither macOS nor wong uses; wong's own shortcuts,
including the ones you set in Settings > Shortcuts, always win.
Extensions can pin, mute, zoom, duplicate and open background tabs, and
read and change the window's position and state. Removing an extension
also deletes what it stored. See ADR 0044 for what WebKit itself does not
offer (`tabs.move`, `tabs.highlight`).

**Manifest V3 service workers run as pages.** WebKit runs an MV3
extension's background service worker on a thread where opening a
WebSocket stops the extension for good (ADR 0044). For an extension whose
background is only a `service_worker`, wong loads a private copy
(`Extensions/<id>/page-background/`) whose `manifest.json` also lists the
worker as a background script with `preferred_environment: ["document"]`,
so the same code runs in a background page; nothing else in the copy
changes, and the extension keeps its identity, storage and sign-in. wong
leaves the extension on its service worker when the worker uses something
only a service worker has (`importScripts`, `clients`, `skipWaiting`,
install/activate/push/fetch events and the like). Settings > Extensions
says "Background runs as a page (WebKit workaround)" under such an
extension, or which feature kept it a service worker, and its
**Background as a page** switch turns the workaround off (the extension
reloads). Bitwarden's Chrome build is kept a service worker: its bundle
loads its SDK with `importScripts`. See
[ADR 0047](docs/adr/0047-service-worker-as-page.md).

## Welcome

The first launch shows a short tour of three cards: what wong is and
where tabs go (the choice applies at once), importing bookmarks and making
wong the default browser, and three shortcuts worth knowing. Every card
but the last can be skipped. **wong > Welcome to wong…** shows it again.
The tour uses the same look as Settings: the tab layout is chosen from
two picture tiles, and the other cards are grouped cards of rows.

## Settings

**wong > Settings…** (⌘,) is drawn after the macOS app LookAway (ADR
0040): a floating, translucent sidebar lists the panes in groups (General;
Browsing; Privacy & Security; Customisation), each on a coloured tile; a
back and forward capsule and the pane's title sit at the top, and back and
forward walk the panes you visited. Each pane is section headers over
cards of rows; the window is 860 points wide and as tall as the pane needs
(a long pane scrolls). Settings reopens on the pane last shown.

- **General:** interface language, search engine, the search engines you
  added, where downloads are saved and whether each
  file's place is asked for, and which app opens web links, with a button that makes wong the default browser (macOS asks you
  to confirm; only the installed wong.app can be chosen).
  The Developer switch (off by default) lets Safari's Web Inspector
  look into pages; never into private windows.
- **Search:** the search shortcuts, one row each with a switch, its
  `!trigger`, address and containers, Edit… and Delete; Add Shortcut…,
  Export…, Import… (it says which entries it leaves out and why, then
  asks) and Restore Defaults… (built-ins back as they ship, your own
  kept).
- **Tabs:** the layout (tabs in the sidebar or on top) and the density
  (Airy by default, or Compact for more tabs on screen), each chosen from
  two picture tiles showing what it looks like; whether hiding the sidebar
  leaves an icon rail (the rail's width is fixed; the sidebar's resize
  handle only appears at full width), what ⌃Tab steps through, when idle
  tabs go to sleep, whether a tab shows a preview under a resting pointer (on by
  default), **New Tab Page** (a sub-page with switches for the clock,
  favourites and recently visited sites), and which sites open in which
  workspace.
- **Websites:** whether videos may start with sound by themselves (blocked
  by default; muted previews still play), the minimum font size for web
  pages (off by default, or 9 to 24 points; open tabs follow at once and
  wong's own pages keep their sizes), whether JSON is shown formatted
  (on by default), whether sites may ask for your location,
  remembered camera, microphone and location answers, and what was set
  for single sites (pop-up windows, autoplay, JavaScript, zoom), each
  with Forget.
- **Privacy:** content blocking (one switch for everything, one per
  category, with a note under YouTube ads that it can break), the filter
  lists with their maintainers, licences, versions,
  **Update Lists**, **Update All Lists** and **Use Bundled Lists**, the
  sites where protection is off,
  how long history is kept (one day to forever, 30 days by default), the
  addresses live folders fetch, and a button that removes all website data
  (cookies, caches, site storage).
- **Passwords:** the saved logins with search, Show, Copy, Edit… and
  Delete…; Import Passwords… and Export Passwords…; Security (weak and
  reused passwords); the password generator; how long the lock stays
  open, with Lock Now; the sites answered "Never" (see **Passwords**).
- **Containers:** the separate cookie jars workspaces can use, the proxy
  of each and of the shared store, and which of them private windows use.
- **Extensions:** the installed web extensions.
- **Shortcuts:** every menu command, one card per menu, with its main
  shortcut in a recorder at the far end (ⓧ clears it). Help >
  Keyboard Shortcuts opens it too. Search by name or by keys (type
  "⌘L"), or show only changed commands or those without a shortcut. Click
  a shortcut and press the new keys (with ⌘ or ⌃, or an F-key); Delete
  removes it and Esc cancels. "+" adds another shortcut for the same
  command; an extra one's ✕ removes it. If another command has the keys,
  the pane says which; pressing them again moves them. Presets set up
  wong (Safari), Chrome or Arc habits; Export… and Import… carry your set
  to another Mac. Changed commands are bold, with ↺ to go back; Reset All
  Shortcuts restores every built-in one.

On/off settings are switches in the accent blue, choices are borderless
pop-ups with a small chevron disc, and the actions beside list entries
(Remove, Forget, Options…) are filled buttons.

## Dialogs

Every question wong asks is its own dialog, not a system alert: a card
with an icon tile, a bold title, a short message, any fields it needs,
and filled buttons. The button the dialog leads with is blue (red when
it removes something) and shows **↩**; the button that changes nothing
shows **esc**. Return and Escape work in every language, ⌘. cancels as
Escape does, Tab moves between the fields, and the first field has the
keyboard when the dialog opens. Questions about one window (a page's
`alert()`, a site asking for downloads, Add Bookmark) slide in as a sheet
of that window; the others stand in the middle of the screen.

## Changing colours

Every colour wong draws with lives in two files, one per appearance:

- `src/ui/design/theme/dark.rs`: every colour in dark mode.
- `src/ui/design/theme/light.rs`: every colour in light mode, under the
  same names.

Edit one of them and nothing else. Each constant says where it shows;
they are grouped as surfaces, lines, text, accent, controls, semantic
colours, the ramp, the `wong://` pages and the browser window's chrome.
A colour that is the same in both modes is written in both files, so
each mode can change alone; a name missing from one file does not
compile.

The Settings window, panels, dialogs and the browser window read the
constants through the tokens in `palette.rs` and `colors.rs`. The pages'
CSS custom properties (light, dark, private windows, Increase Contrast,
the new tab page's glow) are written from the same constants when wong
builds its page style sheet, so `wong-pages.css` only says `var(--…)`.
The test `theme::stray_colours` fails when a colour value appears
anywhere else under `src/`. Colours the user picks (workspace themes)
are their data and are not in the theme files. See
[ADR 0045](docs/adr/0045-one-file-per-colour-mode.md).

## Requirements

- macOS 27 or later
- Rust, stable, with edition 2024 support (1.85 or later)
- Xcode command line tools (`codesign`, `notarytool`, the Swift
  compiler for the icon script and the YouTube ads release check)

The crate has no build script and no generated sources: `Cargo.toml`
lists the `objc2` bindings, `rusqlite` (history and bookmarks),
`security-framework` (the Keychain), `serde` / `serde_json` and
`roxmltree` (live folders' feeds). The filter lists, the page scripts
and style sheets, the `wong://` pages and the Readability script are
compiled into the binary with `include_str!`.

## Build and run

```sh
cargo run                    # opens wong: the saved session, or a new window
cargo run -- apple.com       # opens the given address or search text
cargo run -- a.com b.org     # one tab per address
cargo run -- notes.html      # opens a local file
cargo build --release        # the release binary only (scripts/bundle.sh makes the app)
```

`cargo run` starts the bare binary, which uses the same data folder as
an installed wong (`~/Library/Application Support/wong/`: session,
history and bookmarks, extensions, updated filter lists). Passwords are
kept apart: a debug build stores them under a Keychain service of its
own (see [Debug-only test hooks](#debug-only-test-hooks)). macOS asks
for camera, microphone and location on behalf of Terminal when wong runs
this way; try those prompts with the packaged app.

## Testing

```sh
cargo test                   # every unit test (about a thousand)
cargo test model::passwords  # one module's tests
cargo clippy -- -D warnings  # lint
cargo fmt --check            # formatting
```

Tests live next to the code they test, in `#[cfg(test)] mod tests`
blocks; there is no `tests/` folder. Most are in `src/model/` (pure
rules with no AppKit) and `src/services/` (storage, conversion,
parsing); `src/ui/` tests cover what runs without a window (design
tokens against the CSS, the theme files, Settings' pane list, extension
rules, error and JSON pages), and `src/localization/` tests the language
choice. A missing translation does not compile at all (ADR 0003). Some
tests guard the repository itself: every bundled filter list must still
convert within WebKit's limits and carry the title wong expects, no
colour value may appear outside `src/ui/design/theme/`, and
`wong-pages.css` must declare every colour the theme files hold.

Windows, menus and real WebKit pages are not exercised by `cargo test`.
Those were checked by hand or with temporary hooks during each round;
what has not been tried yet is listed in
[`docs/KNOWN-ISSUES.md`](docs/KNOWN-ISSUES.md). Two checks run by hand
before a release:

- `scripts/update-filter-lists.sh`, then `cargo test`, to refresh the
  bundled lists ([`filter-lists/README.md`](filter-lists/README.md));
- `scripts/youtube-ads-check/run.sh`, which loads real youtube.com pages
  with the "YouTube ads" category
  ([`scripts/youtube-ads-check/README.md`](scripts/youtube-ads-check/README.md)).

### Debug-only test hooks

Debug builds (`cargo build`, `cargo run`, `cargo test`) accept a few
launch arguments and environment variables so a test run can reach
paths that otherwise need the owner's Touch ID, the system's panels or
the network. Each one is behind `#[cfg(debug_assertions)]`; release
builds, which `scripts/bundle.sh` makes, contain none of them. Switches
(arguments starting with `-`) and their values are never taken as
addresses to open (`model::launch_arguments`).

| Hook | Effect | Where |
|------|--------|-------|
| `--wong-test-authenticator` | the password lock says yes without a prompt and logs each request | `services/passwords/authenticator.rs` |
| `--wong-test-authenticator-refuse-file=<file>` | while `<file>` exists, the lock refuses, as a cancelled Touch ID would | `services/passwords/authenticator.rs` |
| `--wong-test-panel-answer=<file>` | Settings > Passwords' import and export panels and the QR picture panel are not shown; the path written in `<file>` is the answer (empty: cancelled) | `ui/settings_window/passwords_pane.rs` |
| `--wong-test-trust-certificate=<SHA-256>` | accepts exactly that certificate, from `127.0.0.1` or `localhost` only, for a local https test page | `services/test_certificate.rs` |
| `--wong-test-filter-list-base=https://127.0.0.1:<port>/` | Update Lists fetches from a local https test server (other hosts are ignored) | `services/content_blocking/updater.rs` |
| `WONG_CRASH_JOURNAL_DIR=<folder>` | the crash journal writes there instead of `~/Library/Logs/wong/` | `services/crash_journal.rs` |
| `WONG_CRASH_JOURNAL_SELF_TEST=1` | panics a few seconds after launch to check the crash journal end to end | `services/crash_journal.rs` |

Debug builds also keep their logins under the Keychain service
`com.playerberry.wong.passwords.dev.<executable name>` with the
Keychain's own prompts switched off, so a test binary never meets the
real logins or puts a system dialog on screen, and they print short
traces (auto-fill decisions, the YouTube script's user scripts) to
standard error. See
[ADR 0048](docs/adr/0048-password-manager.md), "Testing without the
owner's Touch ID or Keychain prompts".

## Packaging and distribution

```sh
scripts/bundle.sh                                  # dist/wong.app + dist/wong-<version>.dmg
WONG_NOTARY_PROFILE=wong-notary scripts/bundle.sh  # also notarize and staple
WONG_SIGNING_IDENTITY="Developer ID Application: …" scripts/bundle.sh  # pick the signing identity
```

The script builds the release binary, assembles `dist/wong.app` from
`packaging/` (the version comes from `Cargo.toml`, the build number is
the commit count), compiles the Icon Composer icon `assets/wong.icon`
with `actool` (light, dark and tinted renditions in `Assets.car`),
copies the filter lists' README, licences and the GPL-3.0 list beside
the binary, signs with the hardened runtime and
`packaging/wong.entitlements`, and makes a ULFO disk image.

Releases for other people need a **Developer ID Application** certificate in
the keychain and a notarization profile, created once with:

```sh
xcrun notarytool store-credentials wong-notary --apple-id <apple id> --team-id <team id>
```

Without `WONG_SIGNING_IDENTITY` the script uses the first Developer ID
Application identity in the keychain. Without one it signs with Apple
Development and says the app runs on this Mac only. Bundle identifier:
`com.playerberry.wong`.

The app icon is an Icon Composer document, `assets/wong.icon` (ADR
0052): a background and the "w" glyph, each with a colour for the light,
dark and tinted (mono) appearances, so macOS switches the icon with the
system look. `scripts/make-logo.sh` traces the glyph from
`assets/wong-logo-source.png` (needs `brew install potrace`) and writes
`assets/wong-glyph.svg`, `assets/wong-glyph.png`, the icon's glyph layer
and `assets/app-icon.png`, the light rendition that `cargo run` and this
README show. To change colours or effects, open `assets/wong.icon` in
Icon Composer and run the script again.

## Keyboard shortcuts

The built-in shortcuts; Settings > Shortcuts changes any of them.

| Shortcut | Action |
|----------|--------|
| ⌘T | New tab |
| ⌘W | Close tab (the window closes with the last tab of its last workspace; pinned tabs stay) |
| ⌥⌘W | Close the other tabs (pinned tabs stay) |
| ⇧⌘T | Reopen the last closed tab |
| ⇧⌘] / ⇧⌘[, ⌥⌘→ / ⌥⌘← | Next / previous tab |
| ⌃⇧⇞ / ⌃⇧⇟ | Move the tab left / right |
| ⇧⌘A | Search open tabs (the address bar with `@`) |
| ⌘K | Commands (the address bar with `>`) |
| ⌃⌥F | Click with the keyboard: letters on every link and control; type one to click it (⇧ on the last letter: new background tab) |
| F6 / ⇧F6 | Move between the address field, the sidebar and the page; in the sidebar ↑↓ choose a tab, ⌥↑↓ move it, ⌫ closes it, ↩ or Esc go back to the page |
| ⌃M | Mute or unmute the tab |
| ⌘1 … ⌘8 / ⌘9 | Go to tab 1 … 8 / the last tab |
| ⇧⌘L | Show or hide the sidebar (hidden: compact mode) |
| ⌃⌘] / ⌃⌘[ | Next / previous workspace |
| ⌃1 … ⌃9 | Go to workspace 1 … 9 |
| ⌃⇧= | Split view with the previous tab |
| ⌃⇧] / ⌃⇧[ | Next / previous pane in split view |
| ⌃⇧− | Close split view |
| ⌃Tab / ⌃⇧Tab | Recently used tabs (hold ⌃, press Tab, let go to switch); Settings > Tabs can make it go in tab order |
| ⇧⌘C / ⌥⇧⌘C | Copy the page address / as a Markdown link |
| ⇧⌘S | Save a screenshot of the visible page (File menu: whole page too) |
| ⌘D | Add bookmark |
| ⌥⌘B | Show all bookmarks |
| ⌘Y | Show all history |
| ⌥⌘L | Library (downloads, history, bookmarks) |
| ⇧⌘F | Focus mode |
| ⌘, | Settings |
| ⌘P | Print (the print sheet also saves as PDF) |
| ⌘N | New window |
| ⇧⌘N | New private window |
| ⌘L | Focus the address field (⌘↩ in its list opens in a new tab; `!w` before or after the words searches with that search shortcut) |
| ⌘F | Find on page (Enter / ⇧Enter for next / previous, Esc closes) |
| ⌘G / ⇧⌘G | Find next / previous |
| ⌘E | Find the text selected on the page |
| ⌘\\ | Fill a saved password into the focused login field (on layouts where `\` needs Option, such as Turkish Q, press ⌘⌥ and the key that types `\`; on layouts without a backslash key, change it in Settings > Shortcuts) |
| ⌘+ / ⌘− / ⌘0 | Zoom in / out / actual size (remembered per site) |
| ⌘R | Reload |
| ⌥⌘R | Reload from origin, without the cache |
| ⇧⌘H | Start page |
| ⌘O | Open a local file |
| ⌘. | Stop loading |
| ⇧⌘R | Show or hide the reader view |
| ⌥⌘U | View the page's source in a new tab |
| ⌘[ / ⌘] | Back / forward |
| ⇧⌘W | Close window |
| ⌃⌘F | Enter or leave full screen |

## Project layout

```
src/
  main.rs                    entry point; creates NSApplication
  app/                       application delegate and menu bar
    app_delegate.rs          app lifecycle, launch and quit, app-wide menu actions and timers
    main_menu.rs             menu bar and shortcuts
    library_menus.rs         live History and Bookmarks menus
    menu_shortcuts.rs        puts the user's shortcuts on the menu bar
    relaunch.rs              quitting and starting wong again (after a proxy change)
  model/                     pure rules and data, no AppKit (tested)
    tab_list.rs              tab order, pinned tabs, selection, Clear (tested)
    tab_moves.rs             moving a tab to another window: who may, what travels, where it lands (tested)
    tab_preview.rs           when a tab's hover preview may show and what it holds (tested)
    tab_folders.rs           which tab is in which folder (tested)
    live_folders.rs          live folder sources, feed and GitHub parsers (tested)
    media_capture.rs         camera and microphone in use: what a tab shows and offers (tested)
    minimum_font_size.rs     the smallest text size for web pages (tested)
    site_styles.rs           per-site Boosts and Zaps as CSS (tested)
    share_format.rs          the .wong share file format and its checks (tested)
    tab_sleep.rs             when idle tabs go to sleep (tested)
    download_rules.rs        downloads: the folder, what a row offers, pausing, quitting (tested)
    history_days.rs          which day a visit belongs to, for the history's day headings (tested)
    html_text.rs             escaping outside text for the HTML pages wong builds (tested)
    pending_titles.rs        page titles waiting to be written to the history (tested)
    suggestion_list.rs       what the address field suggests, and in which order (tested)
    text_folding.rs          matching typed text whatever its case or Turkish letters (tested)
    share_text.rs            the Markdown link of Copy Address as Markdown (tested)
    site_routes.rs           which sites open in which workspace (tested)
    site_settings.rs         pop-ups, autoplay and JavaScript per site (tested)
    site_status.rs           the lines of the site information panel (tested)
    library_list.rs          the library's sections and history day headings (tested)
    workspaces.rs            the workspace list and its rules (tested)
    icons.rs                 the icons workspaces and containers pick from (tested)
    launch_arguments.rs      which launch arguments are addresses: never a switch (tested)
    workspace_themes.rs      workspace gradients and ready-made themes (tested)
    containers.rs            containers (separate cookie jars) and their rules (tested)
    proxies.rs               a store's proxy setting and its checks (tested)
    developer_tools.rs       which pages developer tools may look into (tested)
    find_matches.rs          the find bar's match counter and its words (tested)
    window_size.rs           the size a new window opens at (tested)
    address_input.rs         typed text -> URL or search; .i2p/.ygg names over http (tested)
    certificate_info.rs      what a certificate says and what is wrong with a refused one (tested)
    https_only.rs            which plain http pages open: local, "Open Anyway", overlay hosts behind a proxy (tested)
    search_engine.rs         built-in and added search engines, the address checks (tested)
    search_shortcuts.rs      search shortcuts (bangs): built-ins, scope, migration, file (tested)
    session.rs               windows, tabs, pins and mutes saved at quit (tested)
    shortcuts.rs             the user's keyboard shortcuts: model and rules (tested)
    command_palette.rs       which menu commands match typed text (tested)
    new_tab_page.rs          what the new tab page shows, and the Mac's clock format (tested)
    option_preview.rs        the shapes of Settings' choice tile previews (tested)
    page_menu.rs             what a page's context menu offers for what was clicked (tested)
    modified_click.rs        when a script-followed link after a ⌘-click or middle-click opens in a background tab (tested)
    page_share.rs            what Share hands to the macOS share picker (tested)
    page_source.rs           View Page Source: reading and rendering a page's source (tested)
    passwords/               the password manager's rules (ADR 0048, all tested): origins and punycode,
                             matching, save or update, the lock, frames, page messages, the Keychain
                             record, the store trait, imports (Bitwarden JSON, Bitwarden, Chrome,
                             Firefox and Safari CSV), the CSV export, the generator and site rules,
                             auto-fill's rules, weak and reused passwords (with the common list);
                             codes/: verification codes (ADR 0049): TOTP, Base32, otpauth and
                             Google export links, code items, the code lock, import mapping
    icon_contrast.rs         which site icons need a light plate in dark appearance (tested)
    connection_warning.rs    which pages get the insecure-page warning (tested)
    site_permissions.rs      remembered camera, microphone, location and download answers (tested)
    zoom.rs                  page zoom steps (tested)
    service_worker_as_page.rs which MV3 manifests run their worker as a page, the rewrite, the scan (ADR 0047, tested)
    zip_listing.rs           a zip's entry names and links, checked before unpacking (tested)
    site_icon_cache.rs       which site icons may be on disk, file names, pruning (tested)
  services/                  storage, networking, blocking, WebKit setup
    live_folder_fetch.rs     fetching live folders' entries
    own_requests.rs          wong's own requests: cookie-less, https only
    github_auth.rs           signing in to GitHub (device flow, Keychain; tested)
    site_icons.rs            choosing and decoding site icons (tested)
    site_icon_store.rs       the site icon cache on disk (tested)
    sha256.rs                the system's SHA-256, for the icon cache's file names (tested)
    certificates.rs          the certificates a server presented, with fingerprints (tested)
    web_view_configuration.rs  privacy settings for every web view; one data store per container
    proxy_configuration.rs   a store's proxy into WebKit (Network.framework), its Keychain password
    passwords/               the password manager's system side (ADR 0048): the Keychain store,
                             LocalAuthentication, the events that lock it, the concealed pasteboard,
                             secure random bytes and the keyed hash, the private export file,
                             QR codes read with Vision; manager/codes.rs: the codes (ADR 0049)
    test_certificate.rs      debug builds only: the local test page's certificate (ADR 0048)
    default_browser.rs       the default browser state and button (tested)
    content_blocking/        content blocking by category: loading, compiling, attaching (tested)
      catalog.rs             the categories and every bundled list's source and licence (tested)
      filter_converter.rs    Adblock Plus -> WebKit rules, split or refused at the limit (tested)
      list_store.rs          updated copies in Application Support (tested)
      updater.rs             the user's "Update Lists" button and its checks (tested)
      youtube_ads/           "YouTube ads": wong's own rule lists and page script, when it is attached (tested)
    library/                 history, bookmarks, suggestions in SQLite (tested)
      history.rs             browsing history: one row per visit (tested)
      bookmarks.rs           bookmarks and their folders as a tree (tested)
      suggestions.rs         address field suggestions from bookmarks and history (tested)
      bookmarks_html.rs      bookmark file import/export format (tested)
    browsing_data.rs         clearing history, site data, cache, downloads (tested)
    internal_pages/          wong://history, wong://bookmarks, wong://start, wong://source
      routes.rs              request routing and api/ (tested)
      assets/                the pages' HTML, CSS and JavaScript
        wong-pages.css       the one style sheet of every page in a tab (ADR 0041); colours via var() only
        start.html, start.js the new tab page: clock, search field, favourites, Customise
        history.html, history.js  wong://history
        bookmarks.html, bookmarks.js  wong://bookmarks, its folders and drag and drop
        common.js            helpers the pages share: the api/ calls to the app
    downloads/               saving files, pause and resume, quarantine, the downloads list
      file_names.rs          safe, unique destination names (tested)
    reader/                  reader view
      page.rs                reader page HTML (tested)
      reader.css             the reader page's style sheet
      vendor/                Mozilla Readability 0.6.0 and its licence
    session_store.rs         reading and writing the session file (tested)
    change_notices.rs        tells the windows that a service's data changed
    crash_journal.rs         TEMPORARY local crash journal: panic hook and breadcrumbs (ADR 0046, tested)
    settings.rs              preferences in NSUserDefaults
  ui/                        windows, views and dialogs
    browser_window/
      mod.rs                 the window class and its Objective-C methods
      window_state.rs        the window's instance variables
      window_setup.rs        building a window, applying settings and layout
      window_session.rs      opening windows, restoring the session, closed tabs
      window_refresh.rs      keeping controls in step; which commands apply
      toolbar_state.rs       toolbar items and sidebar controls kept current
      control_helpers.rs     menu item text and check marks, the clipboard, reload and reader looks
      web_view_events.rs     navigation decisions and milestones, observed web view properties
      text_field_events.rs   editing in the window's fields: address, find, rename, library
      tab_lifecycle.rs       creating, showing and closing tabs; pin, mute
      tab_moving.rs          moving a tab into a new window or another open one
      tab_preview.rs         the preview card of a tab under a resting pointer
      tab_icons.rs           loading site icons for tabs, keeping them on disk
      navigation.rs          where navigations go, visits, failures, loading
      page_facts.rs          a tab's title, site and origin; what kind of navigation or response
      local_files.rs         loading local files with folder-only read access
      json_viewer.rs         the JSON viewer and its setting
      assets/json_viewer.js  the viewer itself, in its own content world
      page_requests.rs       camera, microphone, location, logins, uploads
      page_security.rs       insecure pages and the warning symbol in the address field
      page_sharing.rs        File > Share… and the context menu's Share…: the share picker
      page_zoom.rs           page zoom per site; the minimum font size
      reader_view.rs         switching the reader view
      find_in_page.rs        the window's side of find in page
      address_bar.rs         typing, suggestions, opening the address palette
      extension_bridge.rs    extension buttons, tab events, extension tabs
      toolbar.rs             toolbar items per tab layout
      floating_panel.rs      showing a panel over the page card; Esc and clicks beside it
      tab_views/             the tab views of both layouts
        pill.rs              the tab view both layouts share, its menu
        strip.rs             the top layout's tab strip
        sidebar.rs           the sidebar: pinned grid, tabs, bookmarks, footer
      tab_sleeping.rs        putting tabs to sleep and waking them
      media_card.rs          the sidebar card for sound in another tab
      tab_switcher.rs        the Control-Tab list of recently used tabs
      tab_rename.rs          renaming tabs in place
      tab_selection.rs       selecting several tabs; dragging a tab to split
      keyboard_commands.rs   commands made for the keyboard: move tab, search tabs, click by letters
      assets/link_hints.js   Click with the Keyboard: letters over links and controls
      keyboard_focus.rs      F6 between address field, sidebar and page; keys in the sidebar
      essentials.rs          Essentials and pinned tabs' home pages
      theme_panel.rs         the workspace theme panel
      downloads_panel.rs     the downloads list (tested)
      library_panel.rs       the library: downloads, history, bookmarks as a sidebar mode
      site_panel.rs          the site information panel (tested)
      site_settings_views.rs applying per-site settings: scripts, pop-ups, autoplay
      certificate_panel.rs   the certificates of a connection, and why one was refused
      developer_tools.rs     inspectable pages (the Developer switch), View Page Source
      share_actions.rs       exporting and importing shared setups
      download_animation.rs  the download symbol's flight to the button (tested)
      folder_actions.rs      tab folders: adding, removing, renaming
      folder_views.rs        the folder blocks in the sidebar's tab list
      live_folder_views.rs   live folders in the sidebar and their actions
      site_style_views.rs    Boosts and Zaps in pages; the Boost editor
      assets/zap.js          picking an element to hide
      tab_capture.rs         camera and microphone in use: the marks, stopping a capture
      tab_audio.rs           per-tab mute and the playing-sound speaker (tested)
      assets/tab_audio.js    the script behind it, in wong's own content world
      window_layout.rs       background, sidebar, page card; compact mode
      page_card.rs           the rounded card pages are shown on
      page_scroll.rs         the soft top edge while a page is scrolled
      sidebar_controls.rs    the sidebar's header and footer buttons
      sidebar_metrics.rs     the sidebar's sizes on a 4/8 point grid
      motion.rs              gentle motion; honours Reduce Motion
      focus_mode.rs          focus mode: only the page
      address_palette.rs     the address palette: one panel (⌘L, ⌘T)
      address_field.rs       the address field: site only until focused
      reader_detection.rs    whether a page reads like an article
      workspace_tabs.rs      a window's workspaces: switching, waiting tabs
      workspace_actions.rs   creating, editing and deleting workspaces; site routes
      workspace_swipe.rs     two-finger swipes over the sidebar
      split_view.rs          up to four tabs side by side
      glance.rs              link previews over the page (⌥-click)
      modified_clicks.rs     remembers the last ⌘-click or middle-click on a page, for links its script opens
      address_suggestions.rs the suggestion list, in the palette or under the field
      page_dialogs.rs        JavaScript alert, confirm and prompt as sheets
      page_menu.rs           the page context menu: the web view class, wong's items
      assets/page_menu.js    reports what was right-clicked, in its own content world
      page_overrides.rs      tabs showing a generated page (reader, error)
      error_page.rs          explanation page for failed loads (tested)
      find_bar.rs            find in page
      assets/find_matches.js counts the matches and which one is selected, in its own content world
      password_fill.rs       saving and filling logins: the frame checks, the field menu, ⌘\
      password_bar.rs        the "Save password?" bar, and the "Code copied" note
      code_fill.rs           verification codes in pages: the code menu, the copy after a fill (ADR 0049)
      assets/passwords.js    finds login forms and submits, fills; in its own content world
      printing.rs            print, Export as PDF and the screenshots
      waiting_view.rs        note shown while a page waits for protection
      page_theme.rs          the colour tokens handed to scripts that draw over pages (tested)
    settings_window/         the Settings window (ADR 0040)
      mod.rs                 the window, its navigation and actions
      layout.rs              the floating sidebar, the header and the pane column
      panes.rs               the panes, sidebar groups and back/forward history (tested)
      *_pane.rs              one file per pane's sections (new_tab_pane: Tabs > New Tab Page)
      form.rs                row helpers the panes share
      blocking_rows.rs       Settings > Privacy's content blocking card: categories, filter lists, Update Lists
    welcome_window.rs        the first-launch tour
    verification_codes.rs    adding and importing verification codes: QR, setup key, Google export (ADR 0049)
    extensions/              web extensions on WebKit's WKWebExtension API
      registry.rs            installed extensions list and copying (tested)
      actions.rs             toolbar button state, badge and button menu (tested)
      commands.rs            extension keyboard shortcuts and their precedence (tested)
      data_removal.rs        storage and page data deleted on removal (tested)
      page_background.rs     the service-worker-as-page copy, its cache and switch (ADR 0047, tested)
    design/                  the design system (ADR 0030, ADR 0034, ADR 0040)
      tokens.rs              spacing, radii, type sizes (tested against the CSS)
      theme/                 every colour value, one file per appearance (ADR 0045)
        dark.rs              all dark-mode colours: edit colours here
        light.rs             all light-mode colours, same names: edit colours here
        shade.rs             the colour value type; the one place that builds an NSColor from numbers
        page_tokens.rs       writes wong-pages.css's colour custom properties from the two files (tested)
        stray_colours.rs     test: no colour value anywhere else under src/
      colors.rs              Quiet Graphite colour tokens of the browser window, pairing theme constants
      palette.rs             the redesign's colour tokens and ramp, pairing theme constants (tested)
      shape.rs               one rounded fill, gradient or rim that follows the appearance
      grouped.rs             grouped cards: rows, separators, section headers
      switch.rs              the redesign's switch
      popup.rs               borderless pop-up with a chevron disc
      buttons.rs             filled buttons and the shortcut recorder
      choice_tiles.rs        thumbnail choice tiles with an accent ring
      icon_tiles.rs          gradient navigation tiles and grey row circles
      density.rs             Airy or Compact sizes
      corners.rs             surfaces whose corners follow the window's
      surface.rs             the opaque surface of the Glance card
      transient.rs           transient surfaces: rounded surface, inner cards, rows, capsules, keycaps (ADR 0042)
      panel.rs               the panel: header, groups of rows, hint, switch, chip button
      flipped_view.rs        a view with its origin at the top, for lists in scroll views
      option_cards.rs        the drawn miniature of wong in a choice tile
      fields.rs              text, password and search fields with an accent outline
      dialog.rs              the fields and switches wong puts into its dialogs
      dialog_window.rs       wong's own dialog window: card, icon tile, keycap buttons (ADR 0043)
      icon_grid.rs           a grid of icons to pick one from, keyboard and VoiceOver
      icon_plate.rs          site icons as shown: a light plate under dark marks
      controls.rs            shared buttons, labels, keycaps, hairlines
      constraints.rs         pinning a view to its container's edges or centre; turning constraints on
      key_codes.rs           the virtual key codes of Esc, Return, Tab, Delete and the arrows
    dialogs/                 sheets shared by several windows
      folder_dialogs.rs      folder name and New Live Folder dialogs
      workspace_dialogs.rs   new / edit / delete workspace dialogs
      container_ui.rs        container colours, marks, picker and dialogs
      icon_choices.rs        the icon grid as the workspace and container dialogs show it
      library_dialogs.rs     Add Bookmark and Clear History dialogs
      download_dialogs.rs    the save panel for a download, the folder picker, the quit question
      search_engine_dialog.rs  the dialog that adds a search engine
      search_shortcut_dialog.rs  the dialog that adds or edits a search shortcut and its scope
      proxy_dialog.rs        the dialog that sets a container's proxy
      password_dialogs.rs    editing and deleting a login, the import questions
      code_dialogs.rs        a code's source, its confirmation, deleting it, the Google import mapping
      crash_notice.rs        TEMPORARY: the note at launch after a crash (ADR 0046)
  localization/              interface strings, one file per language (tested)
    english.rs, turkish.rs   one exhaustive match of every string per language
    icon_names.rs            spoken names of the workspace and container icons (tested)
filter-lists/                the bundled filter lists, their sources and licences (LICENSES/)
assets/                      the logo and the app icon (ADR 0052)
  wong.icon/                 the Icon Composer icon: light, dark, tinted (mono)
  wong-glyph.svg, .png       the "w" alone, traced to a vector, transparent
  wong-logo-source.png       the original artwork the glyph is traced from
  app-icon.png               the icon's light rendition (cargo run, README)
packaging/Info.plist         app bundle metadata (template)
packaging/wong.entitlements  hardened runtime: camera, microphone, location
packaging/*.lproj/           camera, microphone, location prompt texts (en, tr)
scripts/
  bundle.sh                  build, sign, notarize, make the DMG
  update-filter-lists.sh     refresh every bundled list before a release
  youtube-ads-check/         release check of the "YouTube ads" category (by hand, uses youtube.com)
  make-logo.sh, logo/        trace the glyph, refresh the icon's files
docs/adr/                    architecture decisions
```

## Architecture decisions

Each decision has a record in [`docs/adr/`](docs/adr/) with its date,
status, context and consequences. Records are not rewritten when the
code changes later: a dated "Later changes" section at the end says what
is current and where. "Decision N" in the records and in code comments
refers to the owner's numbered project decisions, which are kept outside
the repository; each record says what was decided.

- [0001: Native AppKit and WKWebView from Rust](docs/adr/0001-native-appkit-from-rust.md)
- [0002: Tabs in two layouts](docs/adr/0002-tabs-in-two-layouts.md)
- [0003: Localization in Rust](docs/adr/0003-localization-in-rust.md)
- [0004: Bundled tracker and ad blocking](docs/adr/0004-bundled-content-blocking.md)
- [0005: History, bookmarks and wong:// pages](docs/adr/0005-library-and-internal-pages.md)
- [0006: Downloads and reader view](docs/adr/0006-downloads-and-reader.md)
- [0007: App bundle, distribution and the Settings window](docs/adr/0007-app-bundle-and-settings.md)
- [0008: Everyday browsing features](docs/adr/0008-everyday-browsing.md)
- [0009: Phase 8 additions and web extensions](docs/adr/0009-phase-8-additions.md)
- [0010: Phase 10 additions](docs/adr/0010-phase-10-additions.md)
- [0011: Design round inspired by Zen Browser](docs/adr/0011-design-round.md)
- [0012: Workspaces](docs/adr/0012-workspaces.md)
- [0013: Split view](docs/adr/0013-split-view.md)
- [0014: Glance](docs/adr/0014-glance.md)
- [0015: Containers](docs/adr/0015-containers.md)
- [0016: Tab folders](docs/adr/0016-tab-folders.md)
- [0017: Live folders](docs/adr/0017-live-folders.md)
- [0018: Boosts and Zaps](docs/adr/0018-boosts-and-zaps.md)
- [0019: Shortcut editor](docs/adr/0019-shortcut-editor.md)
- [0020: GitHub sign-in for live folders](docs/adr/0020-github-sign-in.md)
- [0021: Essentials and pinned tab homes](docs/adr/0021-essentials.md)
- [0022: Commands from the address field](docs/adr/0022-command-palette.md)
- [0023: Workspace themes](docs/adr/0023-workspace-themes.md)
- [0024: Library panel](docs/adr/0024-library-panel.md)
- [0025: Site information panel](docs/adr/0025-site-information-panel.md)
- [0026: Sharing setups as files](docs/adr/0026-sharing-setups.md)
- [0027: Download animation](docs/adr/0027-download-animation.md)
- [0028: Welcome tour](docs/adr/0028-welcome-tour.md)
- [0029: Calmer interface](docs/adr/0029-calmer-interface.md)
- [0030: Architecture layers and design system](docs/adr/0030-architecture-and-design-system.md)
- [0031: Local files, the JSON viewer, images and media](docs/adr/0031-local-files-json-and-media.md)
- [0032: The airy interface round](docs/adr/0032-airy-interface-round.md)
- [0033: The privacy round](docs/adr/0033-privacy-round.md)
- [0034: Quiet Graphite](docs/adr/0034-quiet-graphite.md)
- [0035: Fixes from the code audit](docs/adr/0035-code-audit-fixes.md)
- [0036: The feature round](docs/adr/0036-feature-round.md)
- [0037: A proxy per container](docs/adr/0037-container-proxies.md)
- [0038: Icons for workspaces and containers](docs/adr/0038-icons-for-workspaces-and-containers.md)
- [0039: Search shortcuts](docs/adr/0039-search-shortcuts.md)
- [0040: The LookAway-derived design system](docs/adr/0040-lookaway-design-system.md)
- [0041: The pages redesign](docs/adr/0041-wong-pages-redesign.md)
- [0042: Transient surfaces](docs/adr/0042-transient-surfaces.md)
- [0043: wong's own dialogs](docs/adr/0043-own-dialogs.md)
- [0044: Extension glue for MV2 (and MV3) extensions](docs/adr/0044-extension-glue.md)
- [0045: One file per colour mode](docs/adr/0045-one-file-per-colour-mode.md)
- [0046: A temporary crash journal](docs/adr/0046-temporary-crash-journal.md)
- [0047: MV3 service workers run as background pages](docs/adr/0047-service-worker-as-page.md)
- [0048: A built-in password manager, phases 1 and 2](docs/adr/0048-password-manager.md)
- [0049: Two-step verification codes, and what wong says about passkeys](docs/adr/0049-verification-codes-and-passkeys.md)
- [0050: Content blocking by category, and a user-started list update](docs/adr/0050-blocking-categories.md)
- [0051: A "YouTube ads" category with its own rules and page script](docs/adr/0051-youtube-ads.md)
- [0052: The app icon as an Icon Composer document](docs/adr/0052-icon-composer-app-icon.md)

Known issues are listed in [`docs/KNOWN-ISSUES.md`](docs/KNOWN-ISSUES.md).

## Third-party components

- EasyList, EasyPrivacy and the EasyList cookie, social and annoyance
  lists, GPL-3.0 or CC BY-SA 3.0 (EasyList Cookie's header: CC BY 3.0);
  AdGuard Turkish, GPL-3.0 — see [`filter-lists/README.md`](filter-lists/README.md).
- Mozilla Readability 0.6.0, Apache-2.0 — see [`src/services/reader/vendor/LICENSE.md`](src/services/reader/vendor/LICENSE.md).
- The common-password list behind the "weak password" hint
  (`src/model/passwords/common-passwords.txt`): the first 3,000 distinct
  entries, lower-cased, of SecLists'
  `xato-net-10-million-passwords-10000.txt` (MIT licence; the data is
  Mark Burnett's password set, released to the public domain) — see
  [ADR 0048](docs/adr/0048-password-manager.md), "Weak and reused
  passwords".
- The "YouTube ads" rules and page script are wong's own
  (`src/services/content_blocking/youtube_ads/`, [ADR 0051](docs/adr/0051-youtube-ads.md)).
- The Rust crates in `Cargo.toml` and `Cargo.lock`, under their own
  licences.
