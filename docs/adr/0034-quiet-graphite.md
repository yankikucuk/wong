# 0034: Quiet Graphite

Date: 2026-11-15
Status: built, steps S2 to S8 (project decision 55) and the sweep (decision 56c); nothing was used by hand yet, see `docs/KNOWN-ISSUES.md`
Superseded in part: where they conflict,
[ADR 0040](0040-lookaway-design-system.md) (the LookAway-derived design
system), [ADR 0042](0042-transient-surfaces.md) (transient surfaces) and
[ADR 0043](0043-own-dialogs.md) (wong's own dialogs) replace this record;
[ADR 0045](0045-one-file-per-colour-mode.md) moved every colour value
into the theme files.

An audit of every surface in both appearances (37 captures) and a look at
concept and shipping browser designs showed the same faults in many
places: translucent materials that let the wallpaper and the page show
through text, several unrelated fills and outlines for "selected", colour
used for state instead of content, and floating panels that each looked
different. The owner chose the direction called Quiet Graphite ("Sakin
Grafit"):

1. One neutral surface in four steps: window, card, selected row, field.
   Opaque, not translucent.
2. In dark appearance surfaces are separated by hairlines, not shadows.
   Shadows stay under floating things only.
3. Colour comes from content: site icons are the only colour in the
   sidebar.
4. One accent, used once: the workspace's colour, or the default accent.
   It marks the text caret, the keyboard focus and the active pinned tile.
   Selected rows are neutral fills.
5. Every floating surface belongs to one family.
6. Light and dark get the same care; both are checked on screen.

The round is built in steps, each recorded below as it lands. ADR 0030
(layers, design tokens) and ADR 0032 (sizes) stay in force.

## S2. Tokens and surfaces

### What changed

`ui/design/colors.rs` holds the colour tokens. Each is a pair of shades
and becomes a dynamic `NSColor` that follows the appearance it is drawn
in.

| Token | Dark | Light |
|---|---|---|
| `WINDOW` (sidebar and frame) | #1B1C1E | #ECEDEE |
| `CARD` (page card, wong's own pages) | #232427 | #FFFFFF |
| `FLOATING` (palette, popovers) | #26272B | #FFFFFF |
| `TEXT_PRIMARY` | #EDEDEF | #1D1E20 |
| `TEXT_SECONDARY` | #8D8F94 | #6D7076 |
| `HAIRLINE` | white 9% | black 9% |
| `SELECTED_ROW` | white 8.5% | #FFFFFF, with a hairline |
| `FIELD` | white 5.5% | black 4.5% |
| `ACCENT` (default) | #8FA6FF | #3F5BD9 |
| `private::WINDOW`, `CARD`, `FLOATING`, `ACCENT` | #17172A, #1D1D33, #222240, #B3A5FF | #E4E2F3, #F6F5FD, #FFFFFF, #5A48C9 |

- **Window ground.** The sidebar material behind the window
  (`NSVisualEffectView`, blending with what is behind the window) is
  replaced by a box filled with `WINDOW`. The wallpaper no longer tints
  the sidebar, which the audit had noted in light appearance. A
  workspace's colour or theme is still drawn over the ground as the same
  see-through gradient (`WorkspaceTint`), so decision 42 works as before.
- **Floating sidebar** (compact mode): its menu material became the
  `WINDOW` colour with a hairline. It keeps its shadow, because it floats
  over the page.
- **Page card.** Filled with `CARD` (what shows before a page paints, and
  under the note shown while protection gets ready) and outlined with a
  hairline. The shadow stays in light appearance only, at 8% instead of
  12%. A layer does not follow the appearance by itself, so
  `design::corners::ConcentricView` resolves fill, hairline and shadow in
  `updateLayer`, which AppKit calls again when the appearance changes.
  Focus mode hides the hairline with the rounding.
- **Selected and hovered rows.** A selected tab is `SELECTED_ROW` with a
  hairline in both appearances and no longer takes the workspace's colour
  (decision 55 replaces that part of decision 43); a row under the pointer
  is `FIELD`. The same applies to the tab strip of the top layout.
- **Address field.** Its surface is `FIELD` without a border. While it is
  edited it is outlined 1.5 pt in the accent, and the caret takes the
  accent too.
- **Accent.** `BrowserWindowController::accent` is the shown workspace's
  colour or `ACCENT`. The loading line and the sidebar's keyboard outline
  (F6) use it instead of the system accent.
- **Back and forward** without history stay in place at 30% opacity
  (`colors::UNAVAILABLE_OPACITY`). AppKit's own dimming of a disabled
  image is switched off for them, otherwise the two would multiply and the
  button would vanish. The window buttons are untouched.
- **Internal pages.** `style.css` declares every token as `--color-…` for
  both appearances, and the test
  `the_internal_pages_use_the_same_colours` fails when the style sheet
  and the Rust tokens disagree. The pages' own variables point at them: a
  page's background is the card, its controls are fields, its separators
  are hairlines, its accent is the default accent. The error page builds
  its style from the same tokens.

### Why

Opaque surfaces make text contrast a property of the design instead of
the wallpaper. A dynamic `NSColor` per token means views need no code for
appearance changes; only layers do, and that code is in one view class.

### What was measured

Checked on screen in both appearances with a throwaway home, from window
captures taken without input: the window ground, the selected row with
its hairline, the address field's fill, back and forward at rest, the card
colour and its hairline, and a workspace theme over the ground.

### What was not tried

- The private tokens are declared but no window uses them yet (step S5).
  `FLOATING` is used from step S4 on.
- The find bar, the address palette, the suggestion list, the tab
  switcher and the library panel are still glass; steps S4 and S6 replace
  them.
- The toolbar of the top layout still shows unavailable back and forward
  the way AppKit draws disabled toolbar items (step S8).
- The split view's focus line and the loading line still use the accent,
  which is more than the three uses principle 4 names. They are not part
  of this step.

## S3. Sidebar

### What changed

The sidebar is rebuilt as a header, the address field, three zones in one
scrolling list and a footer (`tab_views/sidebar.rs`,
`sidebar_controls.rs`; sizes in `sidebar_metrics.rs`).

| Part | Size | Before |
|---|---|---|
| Header row | 44 high, fixed (40 in Compact) | as high as the navigation row made it |
| Pinned tile | 40 high, radius 10, gap 6, four columns (34 in Compact) | 44, gap 8 |
| Tab, New Tab and bookmark rows | 34 high (28 in Compact), icon 16, content inset 8 | tab rows 34, bookmark rows 26 |
| Section label row | 24 high, 11 pt semibold | label only with two workspaces |
| Footer | 8 above the buttons, one hairline | workspace pill and "+" |
| Workspace mark | dot 6, bar 16 by 6 | glass button with the workspace's symbol |

- **Header.** Back, forward and reload stand right after the window
  buttons, directly on the window's ground: the glass capsule is gone and
  the symbols are in the secondary colour. The row is still placed on the
  measured window buttons (`align_navigation_row`), but the address field
  no longer hangs under it: it starts at the header's fixed height, so it
  is at the same place in every state.
- **Pinned grid.** A tile is always the field fill. The active tile gets
  a 1.5 pt outline in the accent and no other change. Essentials used to
  be the tiles with the accent outline; since the accent now means "you
  are here", an Essential has a hairline instead.
- **Tabs.** A label row carries the workspace's name (and its container)
  and **Clear**. Every row leads with a 16 pt icon: the site's when it is
  in memory, else a neutral globe, so titles line up down the list.
  Titles are primary; a sleeping tab's title is secondary and its icon is
  drawn at 55%. The close button shows on the selected row and under the
  pointer, as before. New Tab is the last row, in the secondary colour.
- **Bookmarks.** Under a hairline and their own label, as rows like the
  tabs. A bookmark shows its site's icon when this window has loaded it
  and the neutral globe otherwise; the star is gone. Folders keep a
  folder symbol.
- **Footer.** One line above a hairline: the library button (View > Show
  Library) and extension buttons at the leading end, the workspace
  switcher in the middle, the downloads button at the trailing end. The
  downloads button is always there now; before the first download its
  menu offers the Downloads folder.
- **Workspace switcher.** A short bar in the accent for the shown
  workspace, a dot for each of the others; the name is the tooltip and
  the spoken label. The "+" is gone: a mark's menu has New Workspace, and
  the bar's menu also Edit and Delete.
- **Clear.** `TabList::clear_plan` (pure, tested) says which tabs close:
  every unpinned tab of the shown workspace. The window closes them
  through the ordinary close path (`close_web_view`), so each goes to
  the closed-tabs list and Reopen Closed Tab brings them back one by one.
  When no pinned tab would be left, a new tab opens first, because
  closing a window's last tab closes the window. There is nothing to
  clear when the only unpinned tab is a blank one; the button hides then.
  **Window > Clear Tabs** is the same command, so it has a name for the
  address bar's commands and can be given a shortcut; it has none by
  default. The closed-tabs list grew from 20 to 100 entries so that a
  cleared workspace comes back whole.

### Why

The audit found the sidebar flat: tabs, New Tab and bookmarks had the same
weight, bookmarks carried a star instead of the site's icon, the pinned
tile stood alone, the footer read as unfinished, and the navigation group
moved between states. Three zones with labels, one line of icons and one
fixed header answer those findings. Site icons are the only colour, and
the accent appears once in the list (the active tile) and once in the
footer (the shown workspace).

### What was measured

Window captures without input, in both appearances, with a prepared
session (five pinned tabs, two of them Essentials, four tabs): the grid
wraps to a second row with tiles of equal width; the address field's top
edge is at 44 pt in every capture; icons and titles share their lines;
the active tile's outline takes a workspace's colour and otherwise the
default accent; the footer shows one bar and one dot per other workspace.
Compact density and the top layout were captured too.

### What was not tried

- Nothing was clicked or typed while this was built (the owner was using
  the Mac). Clear, the marks' menus, hovering rows and tiles, the icon
  rail and the floating sidebar of compact mode were not seen on screen;
  `docs/KNOWN-ISSUES.md` lists them.
- Private windows have no Clear: their closed tabs are never remembered,
  so it could not be undone. They get their own look in step S5.
- A sleeping tab restored from the session shows the neutral globe and
  its site until it wakes; the icon cache on disk is step S5.
- Rows that are not tabs (New Tab, bookmarks) do not light up under the
  pointer.
- The workspace's symbol is no longer shown in the sidebar; it remains in
  the workspace dialogs.
- The library panel still covers the sidebar as glass (step S6).

## S4. Address palette

### What changed

The address palette and the suggestion list were two things: a glass bar
tinted almost black, and under it a separate glass panel that let the
page show through, with the selected row in the system's blue. They are
one opaque panel now (`address_palette.rs`, `address_suggestions.rs`).

| Part | Size |
|---|---|
| Panel | 600 wide (narrower in a narrow window), radius 16, floating colour, hairline, shadow |
| Input row | 50 high: magnifier, the address field, an "esc" key label |
| Group label | 28 high, 11 pt semibold, secondary colour |
| Row | 38 high, 6 from the panel's edge, radius 10: icon 16, title, detail, key label |
| Footer | 34 high above a hairline: key labels with what they do |

- **One surface family.** `design::surface::FloatingSurface` is the view
  every floating surface is drawn with: the `FLOATING` colour, the
  window's radius, a hairline and a shadow (40% in dark appearance, 22%
  in light). Floating things are the only ones with a shadow in dark
  appearance. Like the page card it resolves its layer's colours in
  `updateLayer`, so it follows the appearance.
- **The sidebar keeps still.** The address field moves into the palette
  while it is open. Its row in the sidebar has a fixed height and shows
  the field's empty shape meanwhile (`SidebarControls::address_slot`),
  so the list below does not jump up, which it did when this step first
  landed.
- **One panel.** The palette is a column: the input row, and under it
  the suggestion list while there is one. The list is the same view in
  both places it can show (`Placement`): inside the palette, or in a
  borderless child panel under the field edited in place (a click on the
  field in the toolbar or the sidebar), which has the same surface. The
  panel hangs from the input row, whose centre stays at 38% of the page
  card's height (where the new tab page has its search field), and grows
  downwards; a long list in a short window moves the panel up instead of
  running past the card.
- **Rows.** A row leads with the site's icon when the window has it in
  memory, else a quiet symbol (magnifier for a search, globe for a page,
  ⌘ for a command); `model::suggestion_list::icon_address` says which
  rows name a site. The title is primary, the detail secondary. The
  selected row is the `SELECTED_ROW` fill with a hairline, as in the
  sidebar.
- **Key labels.** `design::controls::key_label` draws keys as a small
  outlined chip. The action row carries ↩, a command its shortcut (the
  shortcut used to be part of the detail text; it is its own field,
  `Suggestion::keys`, now), the input row "esc", and the footer one per
  hint.
- **Group labels** are in sentence case: "Open tabs", "Bookmarks and
  history" (was "Pages"), "Commands". The footer's third hint is "new
  tab".

### Why

The audit's finding was that the palette read as two unrelated objects
and that the page behind the list competed with the text on it. One
opaque panel in the floating colour makes the contrast a property of the
design, and the neutral selection keeps the accent for the caret.

### What was measured

The palette cannot be opened without the keyboard, and the owner was
using the Mac. It was looked at with a hook that existed only in the
working tree while this step was built (never committed): it put text
into the address field three seconds after launch and asked for the
suggestions. Window captures, taken without input:

- dark and light, sidebar layout: the panel with the input row, the
  action row selected, "Bookmarks and history", the footer;
- dark: "Open tabs" and "Bookmarks and history" over a web page, with
  the highlight moved three rows down;
- light: the commands list (`>`), each command with its shortcut as a
  key label;
- dark, tabs on top: the list in its panel under the field edited in
  place.

### What was not tried

- Nothing was typed or clicked. Typing letter by letter, the arrow
  keys, Enter, ⌘Enter, Esc, a click on a row and a click on the dimmed
  page run through the code that handled them before, but were not
  exercised by hand; `docs/KNOWN-ISSUES.md` lists them.
- The panel moving up for a list longer than the room under the input
  row was not seen (it needs a short window and ten rows).
- The list under the sidebar's field edited in place and Compact density
  were not captured.
- The find bar, the tab switcher and the library panel are still glass
  (step S6 for the panels).

## S5. New tab page, site icon cache, private windows

### What changed

**New tab page** (`services/internal_pages/assets/start.*`).

| Part | Size | Before |
|---|---|---|
| Search field | 480 wide at most, 46 high, radius 14, field fill, hairline | capsule, 520 wide, shadow |
| Favourite tile | 52 by 52, radius 14, field fill, hairline, icon 24 | 64 by 64 letter tile in a tone per site |
| Favourite | 84 wide (room for "wikipedia.org"), 8 apart | 88 wide, 12 apart |
| Section heading | 11 pt, sentence case, secondary colour | 12 pt upper case |

- The page is the plain card colour; the accent glow at the top is gone.
- A favourite shows the site's own icon when the icon cache has one,
  else the site's initial in the secondary colour. The tones per site
  are gone: the icons are the only colour.
- "Recently visited" is off until it is switched on in Customise
  (`settings::start_shows_recent` is true only for a stored "on"). A
  stored choice is respected; whoever never opened Customise now sees
  favourites only. The page data carries recent sites only when the
  section is on.
- The empty card shows when there are no bookmarks (and recent sites are
  off), and says that Customise can add recent sites.
- A private window's page says what it keeps in one line under the
  favourites instead of a card. The app serves the page with the
  `private` class on its body for `?private=1`, so it has the private
  colours from its first paint.

**Site icon cache** (`model/site_icon_cache.rs`,
`services/site_icon_store.rs`). This is the one addition of the round
that writes something about browsing to disk, so here is exactly what it
does.

- *Where:* `~/Library/Application Support/wong/site-icons/`, one file
  per host.
- *Which sites:* only hosts of addresses that are on disk already:
  every bookmark (in any folder) and every tab saved in the session
  (tabs of standard windows, shown or waiting in another workspace;
  pinned tabs and Essentials' home pages are among them). The rule is
  per host: `docs.example.org` being bookmarked does not make
  `example.org` cacheable.
- *Never:* sites that were only visited (history is not a reason),
  link previews, anything from a private window (a private window reads
  the cache, for bookmark rows and favourites, and never writes to it).
- *What:* only the picture. The icon the window loaded anyway (decision
  36: one same-site request, no cookies, no redirects, bitmap formats
  only, no SVG) is drawn into a new bitmap of its own size, 64 by 64
  pixels at most, and written as PNG. Nothing else of the site's file
  reaches the disk. A file is at most 64 KiB; anything read back that is
  not a PNG within that size is ignored.
- *File name:* the first 32 hexadecimal digits of the SHA-256 of the
  lower-case host, and `.png`. A name is hexadecimal digits and one dot
  whatever the host contains, so it cannot leave the folder.
  The digest is the system's (`CC_SHA256` from CommonCrypto, declared
  in `services/sha256.rs`); the model's rule turns a digest into a
  name and makes no system call. Step S5 first shipped a hand-written
  SHA-256 in the model layer; it was replaced, with the names
  unchanged (a test pins the name of `example.org`), because wong
  should not own hash code.
- *When it is written:* when a standard window finishes loading a
  site's icon and the host is cacheable at that moment. A fresh load
  replaces the file.
- *When it is removed:* every file that is not the icon of a cacheable
  host is deleted (`prune`): at launch, once the windows are open; after
  the session file is written because tabs changed (every 30 seconds at
  most), or when an icon was written since the last prune; when the
  library changes through wong's own pages or Clear History; at quit.
  So the icon of a closed tab goes within half a minute, and at the
  latest at the next launch if wong did not quit normally. A bookmark
  deleted from a menu or dialog is pruned with the next of those events.
- *Clearing:* Settings > Privacy > Remove All Website Data and Clear
  History with "cookies and site data" or "cache" ticked delete every
  file, whatever period was chosen. The site panel's Remove Cookies and
  Data deletes the icons of that site's hosts.
- *Requests:* none. The cache stores what a window loaded anyway, and
  wong's pages read it from `wong://start/api/icon?host=…`, which, like
  the other `api/` routes, answers internal pages only.

With the cache, bookmark rows, favourites, pinned tiles and tabs
restored asleep show their icon after a restart, and suggestion rows for
those sites too.

**Private windows.** `design::colors::Surfaces` is the set of tokens one
window is drawn with; a private window takes `Surfaces::PRIVATE` for the
window's ground, the page card (and the waiting note on it), the address
palette and suggestion panel, and the accent (caret, focus outline,
loading line). A small "Private" label (`controls::tag_label`, in the
private accent) sits at the far end of the sidebar's header, and after
the navigation buttons in the toolbar when tabs are on top; its tooltip
says what a private window keeps. The address field's placeholder is the
same in every window now: the "Private ·" prefix did not fit the
sidebar's field and the label says it.

### Why

The audit found the new tab page louder than anything else in the
window (tinted tiles, capitals, a glow) and private windows hard to tell
from standard ones. Icons on disk were asked for in step S3, where
bookmarks and sleeping tabs showed a globe after every restart; limiting
the cache to addresses that are on disk anyway means it tells nobody
anything the bookmarks and the session file do not already say.

### What was measured

Window captures without input, with a throwaway home:

- New tab page, dark and light: field, four favourites (three with
  icons from the cache, one initial), no recent sites, Customise.
- The cache itself: after loading three bookmarked sites in three
  launches, three 64 by 64 PNG files named by the hosts' hashes (the
  name of `en.wikipedia.org` was checked against `shasum`). After
  loading a site that is not bookmarked, a fourth file; after the next
  launch without that tab, three again.
- A restored session with five pinned and four other tabs, all but one
  asleep: tiles and rows of cached sites show their icon, the others a
  letter or the globe; bookmark rows show icons with no tab of their
  site awake.
- Private windows were opened with the same kind of hook as in S4
  (working tree only, never committed), because File > New Private
  Window needs input: dark and light with the sidebar, dark with tabs on
  top, and dark with the palette open and a suggestion from the cache.

### What was not tried

- New Private Window from the menu or ⇧⌘N, typing in a private window,
  and Customise's switches were not operated by hand.
- Removal on clearing website data (three paths) is unit tested at the
  file level (`prune` with nothing cacheable) but the dialogs were not
  pressed. Pruning after a tab closes while wong runs (the 30 second
  path) and at a normal quit were not observed; pruning at launch was.
- A dark icon on a dark tile (GitHub's) is hard to see; icons are shown
  as the sites made them.
- In the toolbar AppKit groups the "Private" label into the capsule of
  the navigation buttons; step S8 lays the top layout out again.
- `wong://history` and `wong://bookmarks` still draw letter badges; the
  library becomes a sidebar mode in step S6.

## S6. Panels and library

### What changed: panels

The site information panel and the Boost editor were system popovers
with an arrow, the workspace theme panel a titled utility window, and
the downloads list a menu. The four are one kind of panel now.

**The component** (`ui/design/panel.rs`).

| Part | Size |
|---|---|
| Panel | 300 wide, floating colour, hairline, shadow, radius as the palette's; blocks 12 from its edge and 12 apart |
| Header | picture 24, title 13 pt semibold, second line 11 pt secondary, a control at the far end |
| Group | rounded box (radius 10) in the field colour; rows 36 high, content 12 from the edge, a hairline between two rows |
| Row | optional picture 16, title 13 pt, detail 12 pt secondary, optional control at the far end |
| Hint and caption | 11 pt secondary |
| Switch | 34 by 20, the accent while on |

- A `Panel` is a `FloatingSurface` with a column of blocks: `header`,
  `group` (of `row` and `action_row`), `caption`, `hint`, or any view a
  panel brings itself (the theme panel's swatches, the Boost editor's
  CSS field).
- The controls rows carry are built there too: `switch` (a toggle
  button drawn as a capsule with a knob, because the system's switch
  cannot take the window's accent), `chip_button` ("Forget", "Reset":
  an outlined word, shaped like a key label), `slider` (its filled part
  in the accent) and `check_mark`.
- An action row is clickable over its whole width; a control at its far
  end keeps its own clicks.

**How a panel is shown** (`browser_window/floating_panel.rs`). A panel
is a view inside the browser window, over a corner of the page card,
like the address palette; a window shows one at a time. It is not a
popover and not a second window, so its text field and pop-up buttons
need no second key window, the theme panel's colour wells can use the
system colour panel while the panel stays, and the surface is the same
as the palette's. A see-through button under the panel covers the rest
of the window: a click beside the panel closes it. Esc closes it too
(one key watcher, as for the link preview), and so does calling it
again (View > Site Information… twice). The site panel and the Boost
editor also close when another tab is shown, and any panel closes when
the address palette opens. With the sidebar, panels sit at the card's
near top corner (beside the address field and its shield) and the
downloads list at its near bottom corner (beside the downloads button);
with tabs on top, all sit at the far top corner, under the toolbar.

**Site information panel** (`site_panel.rs`, lines from
`model/site_status.rs`).

- Header: the site's icon (the one the window loaded or the cached
  one, else a globe), the site, "Secure connection" or "Connection is
  not secure", and the switch for tracker and ad blocking on this site.
  The switch is disabled while protection is off in Settings.
- Status list: *Trackers and ads* (Blocked with a check mark, or Not
  blocked), *Cookies from other sites* (always Blocked with a check
  mark: WebKit keeps them out whatever the switch says, measured for
  ADR 0033), *Camera and microphone*, *Location*, *Downloads*. These
  three read the remembered answer for the page's origin
  (`settings::media_permission`): Allowed, Blocked, or Ask each time.
  Location says Blocked while Settings refuses every location request.
  Camera and microphone share a line while they stand the same and get
  a line each when they differ.
- A line with a remembered answer has **Forget**, which removes exactly
  the answers behind that line and fills the panel again in place. A
  zoom level other than 100% is listed with **Reset**.
- Actions: Boost this site… and Show Hidden Elements (not in a private
  window), Remove cookies and data….
- Hint: "Site looks broken? Turn the switch off for this site."
- No counts of anything (decision 44).

**Boost editor** (`site_style_views.rs`): a header with the site's
icon, one group (font, brightness, contrast, saturation, invert), the
CSS field on a surface in the field colour, Reset and Export… as
action rows, and the note as the hint.

**Workspace theme panel** (`theme_panel.rs`): the ready-made gradients
as eight swatches that fill the panel's width, one group (the colour
wells with their count, the strength), "No theme" as an action row.
It closes like the other panels; it used to stay until its close
button was pressed.

**Downloads list** (`downloads_panel.rs`): the eight most recent
downloads of the session, newest first. A finished one shows its file
in Finder when clicked; a running one shows its percentage and a
button that stops it, and the panel fills again while files download;
a failed one says so. Under the list: Show Downloads folder and Clear
list. The toolbar's downloads item (tabs on top) is an ordinary button
now instead of a menu item.

### Why: panels

Principle 5: every floating surface is the same family. Four system
chromes for four small lists was the audit's finding. Showing panels
inside the window, as the palette already is, is what makes one
surface possible; a popover brings its own material and arrow, and a
borderless child window cannot take the keyboard without a subclass.

### What was measured: panels

The panels cannot be opened without input, and the owner was using the
Mac. They were opened by a hook that existed only in the working tree
(never committed) and called the same methods the menu commands call,
a few seconds after launch. Window captures without input, with a
throwaway home:

- site panel, dark and light: header with icon and switch, the list
  with two check marks, Camera "Blocked" with Forget and Microphone
  "Ask each time" on separate lines (a camera answer was stored for
  the capture), Downloads "Allowed" with Forget, both actions, the
  hint;
- site panel in a private window, dark: private floating colour and
  accent, no Boost row;
- Boost editor and theme panel, dark and light;
- downloads list: empty (dark), a finished and a failed download
  (light), a running one at 11% with its stop button (dark), and the
  empty list with tabs on top (dark, far top corner).

The page behind the panels is blank in these captures: another app's
window covered wong's while they were taken, and WebKit does not paint
a covered page. The same happened with the build before this step.

### What was not tried: panels

- Nothing was clicked or typed: the switch, Forget, Reset, the action
  rows, the sliders, the pop-up buttons, the colour wells with the
  system colour panel, typing CSS, the stop button of a running
  download, a click beside a panel, and Esc. `docs/KNOWN-ISSUES.md`
  lists them.
- The sliders' filled part was grey in the captures, as AppKit draws
  controls in a window that is not the key window; the accent on them
  was not seen.
- A panel taller than the page card (a short window) is not handled;
  the site panel is about 470 points high with every line.
- Rows do not light up under the pointer.
- The check marks are in the secondary colour, not green as in the
  mock-up: a green would have been the only colour in the panels that
  is not content, and a new token.

### What changed: library

The library was a glass panel laid over the sidebar: the tab list
showed through it, blurred, and its picker was the system's segmented
control with a blue segment. It is a mode of the sidebar now
(`library_panel.rs`; `TabSidebar::show_library`).

| Part | Size |
|---|---|
| Header row | the sidebar's own: 44 high (40 in Compact), window buttons, back, forward, reload |
| Picker | in the address field's place, as high as the field (34, 28 in Compact), field colour, radius 12; the chosen segment a neutral fill with a hairline |
| Search field (History) | 8 under the picker |
| Rows | as tab rows: 34 high (28 in Compact), icon 16, title 13 pt; day and folder labels as the sidebar's section labels |
| Footer | the sidebar's own |

- **Opaque by construction.** While the library is open the address
  row, the tab list and the media card are hidden and the library's
  view stands between the header and the footer. There is no material
  and nothing behind it but the window's ground.
- **The header and the footer stay.** Back, forward and reload work on
  the shown page as always; the workspace marks and the downloads
  button stay too.
- **Picker** (`design/segments.rs`): Downloads, History, Bookmarks, as
  words on a strip in the field colour. The chosen segment is the
  selected-row fill with a hairline and its word is primary; the others
  are secondary. The library reopens on the section last shown.
- **Rows** are built with the sidebar's own row code (`list_row`,
  `list_heading`, `list_note` in `tab_views/sidebar.rs`). A history or
  bookmark row leads with the site's icon when the window has loaded
  it or the icon cache holds it, else with the globe; a download with
  a document symbol, or the picture itself once a picture is finished,
  and how it stands at the far end (a percentage, "Failed"). Bookmark
  folders are labels, with what is in them moved in under them.
- **No icon is stored for history.** The lookup behind a row
  (`icon_for_address`) only reads: the window's icons in memory and the
  cache on disk, which holds icons of bookmarks and saved tabs alone
  (step S5). Listing a visited site neither loads nor writes anything.
- **The way back.** The footer's library button opens the library and,
  while it is open, is drawn filled in the primary colour and named
  "Back to Tabs". View > Show Library (⌥⌘L) toggles as before. Esc
  returns to the tabs, unless text is being edited: in the search
  field Esc first clears the search and then leaves, as before.
- The library closes when the sidebar becomes the icon rail or the
  layout changes to tabs on top; it is not offered in the rail.
- The address palette opened from the library (⌘L, ⌘T) does not show
  the field's empty shape in the sidebar: the picker is in its place.

Which section a stored position means, and where the day headings go
in the history list, are rules in `model/library_list.rs`.

### Why: library

A sheet of glass over a list makes two lists compete. As a mode, the
library has the sidebar's own ground, the same header in the same
place and the same rows, so going there and back does not feel like
leaving the window's structure.

### What was measured: library

Opened by the same kind of working-tree hook as the panels (never
committed), which called the method behind View > Show Library and
then the picker's. Window captures without input:

- dark: Bookmarks (four rows, three with icons from the cache), History
  (a "Today" label and nine rows; the three sites that are bookmarked
  have their icon, the six that were only visited a globe), Downloads
  (empty);
- light: History, and Downloads with one finished download and the
  "Show Downloads folder" row;
- in all of them: the header row and the footer where they are with
  tabs, the picker exactly in the address field's place, nothing of the
  tab list, the library button filled.
- After these launches the icon cache held the same three files as
  before (the bookmarked hosts); none for the hosts listed in History.

### What was not tried: library

- Nothing was clicked or typed: the segments, a row, the search field,
  Esc, the footer button as the way back, ⌥⌘L. `docs/KNOWN-ISSUES.md`
  lists them.
- A running download in the library, a bookmark folder with rows moved
  in under it, Compact density, a private window and the address
  palette opened while the library is open were not captured.
- The search field is the system's; it was not restyled.
- Rows do not light up under the pointer, like the sidebar's bookmark
  rows.
- `wong://history` and `wong://bookmarks` still draw letter badges;
  they are pages, not part of this step.
- The find bar, the tab switcher and link previews are still glass. The
  specification's step S6 names the four panels and the library; those
  three are left as they were.


## Decision 56d. The insecure-page warning inside the address field

### What changed

A page over plain http used to get a badge before the address field: a
filled triangle and the words "Not Secure", outside the field's surface.
The warning is a symbol inside the field now
(`address_field.rs`, `page_security.rs`).

- **Where.** An icon button at the field's leading edge, as far from it
  as the shield is from the trailing edge, so the site's name stays
  centred between the two. A page that is not on plain http shows
  nothing there and the text starts at the surface's edge
  (`AddressField::show_warning` switches between two constraints).
- **What.** `exclamationmark.triangle` in the secondary text colour. On
  a page with a password field it becomes the filled triangle in the
  system's red: the stronger state changes shape as well as colour, so
  it does not rest on colour alone.
- **Words.** None are shown. "Not Secure" ("Güvenli Değil") is the
  button's tooltip and its accessibility label.
- **Click.** Opens the same sheet as before (`explain_insecure_page`).
- **Editing.** Unlike the shield, the warning stays while the address
  is edited, also when the field floats in the address palette: there
  it stands between the magnifier and the text.
- **Rule.** `model::connection_warning` says which warning a page gets
  from its address's scheme and whether a password field was seen;
  the window's two checks for "plain http" use it too.

### Why

The owner asked for a minimalist warning (decision 56d). The badge was
the one thing in the sidebar that stood outside the field and took its
width; in a 260 point sidebar it left the address about half the row.

### What was measured

Window captures without input, a page served by a local http server:

- dark and light, sidebar: the outlined triangle in the field, the
  address centred, nothing before the field;
- dark, sidebar, and light, tabs on top: the red filled triangle on a
  page with a password field;
- dark, the address palette opened by a working-tree hook (never
  committed): the triangle between the magnifier and the text.

### What was not tried

- The symbol was not clicked and not hovered: the sheet and the tooltip
  were not seen. VoiceOver was not run.
- A password field added after the page loaded was not served in this
  check (that path did not change).
- Compact density was not captured.

## S7. JSON viewer and Settings

### What changed: JSON viewer

`assets/json_viewer.js`, `json_viewer.rs`.

| Part | Look |
|---|---|
| Page | the card colour; text in the primary colour; 12.5 px / 1.75 in the system's monospaced font |
| Keys | the accent (the default one, or a private window's) |
| Punctuation | brackets, colons, commas and the count of a closed block in the secondary colour |
| Values | the primary colour, whatever their type |
| Indentation guide | a hairline down the left of every level |
| Toolbar | on the card colour above a hairline, 12 px in the secondary colour: the picker, the size, the filter |
| Picker | Formatted / Raw on a strip in the field colour; the chosen one is the selected-row fill with a hairline, as in the library's picker |
| Size | "9 keys" for an object, "3 items" for an array, at the top level |
| Filter | a field 200 wide in the field colour at the far end; its placeholder is the hint "⌘F to filter" |

- **Colours from the tokens, sent, not copied.** The script holds no
  colour. When it asks wong for its settings, the answer carries
  `theme`: the tokens as CSS custom properties (`--json-card`,
  `--json-accent`, …), the light shades on `:root` and the dark ones
  under `prefers-color-scheme: dark`, built by `theme_css` from
  `design::colors`. A test fails when the script uses a property wong
  does not send, or writes a colour itself. This is the other of the
  two ways the specification allows (mirror with a sync test, or
  inject); injecting needs no second copy of the shades.
- **Private windows.** The handler sees which web view asked; a web
  view whose data store is not persistent belongs to a private window
  and gets the private card, floating colour and accent.
- **Values are not coloured by type.** The viewer had four colours for
  strings, numbers, literals and keys. Principle 3 keeps colour for
  content and principle 4 names one accent; keys take it, as the
  specification says, and values stay primary.
- **A constructed style sheet instead of a `<style>` element.** Hosts
  that serve JSON often send `Content-Security-Policy: default-src
  'none'`. The audit's capture of `api.github.com`, which sends it,
  shows the viewer unstyled: serif text, default buttons, the count
  beside an open block. That is what a refused style element looks
  like; the policy reaching an element added from another content
  world is the reading that fits, though the old script was not run
  again to prove it. A style sheet made with `new CSSStyleSheet()` and
  adopted by the document is not subject to that rule, and the viewer
  is styled on a local page served with the same policy. The element
  remains as the fallback.
- **Kept as they were:** the script runs in its own content world; it
  writes with `textContent` only (a test now fails on `innerHTML` and
  its relatives); only plain ⌘F focuses the filter; clicking a key
  copies its path; broken JSON keeps the raw text under a line that
  says what is wrong (that line is no longer red: there is no token
  for it and the words say it).
- New strings in both languages: the filter hint and the four sizes.
- `colors::FLOATING_SHADOW` is a token now (it was two numbers in
  `surface.rs`), so the "Path copied" note has the same shadow as the
  floating surfaces.

### What changed: Settings

`settings_window/`, `design/option_cards.rs`,
`model/option_preview.rs`.

- **Window.** Its ground is the `WINDOW` token; labels are
  `TEXT_PRIMARY` and notes `TEXT_SECONDARY` (`controls::label` and
  `controls::secondary_label` set the tokens for every caller now,
  where they used to leave AppKit's label colours).
- **Shortcuts pane.** The window is 720 wide for this pane (560 for
  the others; `Pane::window_width`, growing to both sides) and the
  pane is no longer a form row beside a "Menu commands:" label: it
  fills the window. The search field takes all the room beside the
  filter (it was 160 wide and cut its placeholder). One row holds the
  preset with Apply at the near end and Export…, Import… and Reset All
  Shortcuts at the far end. Each command's row is as wide as the list:
  the name at the near end, then extra shortcuts, the main shortcut
  (96 wide), "+" and ↺ at the far end. The last three are columns: ↺
  keeps its place, unseen, on unchanged commands. The list is 360
  high (was 340).
- **Option cards.** Layout and Density were pop-up buttons. Each is
  two cards now, side by side and together as wide as a pop-up: a
  drawn preview 100 by 60 and the name under it. The chosen card is
  the selected-row fill with a hairline and its name in the primary
  colour; the other is the field fill with a secondary name. No
  accent: these are neutral selections, like the picker's segment.
  The previews are drawn from the tokens (window, card, field,
  selected row, hairline), so they follow the appearance: a window
  with rows beside the card or pills above it; three roomy rows or
  five tight ones. What a preview consists of is a tested rule in the
  model; the view only fills the shapes. Layout lists the sidebar
  first (it is the default).
- **Shared controls.** The four checkboxes (autoplay, JSON,
  protection, an extension's on/off) are the round's switch with the
  words beside it; the system checkbox fills with the system accent.
  The small buttons beside list entries and in the Shortcuts pane
  (Remove, Forget, Turn On, Delete, Options…, Apply, Export…, Import…,
  Reset All Shortcuts, and the shortcuts themselves) are the panels'
  chip button. The actions are unchanged: a switch is a toggle button
  with the same `state()`.
- Nothing else was restructured: the same panes, rows, order and
  wording, apart from the "Menu commands:" label, which is gone.

### Why

The audit's captures showed the JSON viewer as the one page that
looked like no other part of wong, and Settings as a stock form whose
widest pane was squeezed into the narrowest layout. Cards with a
picture answer "what will this do to my window" before the choice is
made.

### What was measured

Window captures without input, a `.json` file from a local server:

- JSON viewer, dark and light, served with `default-src 'none'`: the
  toolbar, "9 keys", accent keys, quiet punctuation, guides, closed
  blocks with their counts;
- broken JSON, dark: the line above the raw text.
- With a working-tree hook (never committed) that opened a private
  window at launch: the viewer in a private window, dark and light.
- With a working-tree hook (never committed) that opened Settings
  three seconds after launch on the pane stored in the defaults:
  Tabs, Shortcuts and Websites in dark and light, Privacy in dark.
  Seen: both card pairs with the chosen card, the previews in both
  appearances, the search field at full width with its whole
  placeholder, the shortcut column, the switches in line with their
  form labels.

### What was not tried

- Nothing was clicked or typed: the cards, the switches, the chips,
  recording a shortcut, the search field, the picker and the filter
  of the viewer, ⌘F, copying a path, Raw. `docs/KNOWN-ISSUES.md`
  lists them.
- General, Containers and Extensions were not captured; a list with
  entries (a site route, a remembered permission, an extension) was
  not captured either, so a chip beside an entry was only seen in the
  Shortcuts pane.
- A command with extra shortcuts, a changed command (bold, ↺) and the
  conflict line were not captured.
- The fallback to a style element was not exercised.
- The pop-up buttons, the search field and the push buttons that
  start something (Add Extension…, Remove All Website Data…) are the
  system's. A focused search field has the system's focus ring and
  the chosen pane in the toolbar the system's tint while the window
  is the key window.
- A card shows no keyboard focus: its button is see-through.

## S8. Tabs on top

### What changed

`tab_views/strip.rs`, `tab_views/pill.rs`, `toolbar.rs`,
`sidebar_controls.rs`, `tab_views/sidebar.rs`.

| Part | Size | Before |
|---|---|---|
| Pill | 200 wide while there is room, 32 high (28 in Compact), radius 10, 6 apart | the strip's width shared equally: one tab filled it |
| Pill content | icon 16, title 13 pt left-aligned after it, close button at the far end | title centred, an icon only when the site's was known |
| Strip | 44 high (36 in Compact), 8 from the window's sides | the same |
| Card | 8 from the sides and the bottom, 2 under the strip or the toolbar, radius as in the sidebar layout | the same |

- **Pills at the leading end.** Every unpinned pill is as wide as the
  first; the first wants 200 points and may have less. An empty view
  after the last pill takes the rest of the strip. With more tabs than
  fit at 200, the wish for the full width gives way and the pills
  shrink together (twelve tabs in a 1280 point window: about 100
  each). Pinned tabs keep their compact pill (icon or initial).
- **The sidebar's row on its side.** A pill is built by the code that
  builds a sidebar row, so the colours are the same by construction:
  clear at rest, the field fill under the pointer, the selected-row
  fill with a hairline when selected; the selected title in medium
  weight, the others regular, all primary. The pill now always leads
  with an icon: the site's, or the neutral globe.
- **Sleeping tabs** keep icon and title, the icon at 55% and the title
  in the secondary colour, as in the sidebar. They used to show a bare
  address without an icon.
- **The page card.** The top layout has had the card since S2 (the one
  `PageCard`, placed by `window_layout`): the same 8 point inset at the
  sides and the bottom, the same concentric radius, the hairline, the
  shadow in light appearance only. This step changed nothing in it; it
  was looked at again in both appearances. Under the strip the inset is
  2 points, because the strip's own 6 points of room stand above it.
- **"Private" in the toolbar.** AppKit draws neighbouring toolbar items
  in one glass capsule, which pulled the label in with back, forward
  and reload. A fixed space item now stands between them, so the label
  is an item group of its own. Its view is the word alone in the
  private accent (`private_toolbar_label`): the capsule AppKit draws
  round it is its shape, and the boxed tag would have been a chip in a
  chip.
- **"Private" in the sidebar.** It was at the far end of the header
  and was cut to "Pri" when the page offered the reader button. The
  header cannot hold it: at the default width (248) the window buttons
  and three navigation buttons leave about 62 points, the label needs
  54 and the reader button 32; at the narrowest width (180) they leave
  2. The label is in the middle of the footer now, where a standard
  window has its workspace switcher and a private window had nothing.
  There the whole word fits at every width (32 + 54 + 32 of 180), and
  it stays while the library is shown. `rebuild_workspaces` puts it
  there.

### Why

One tab stretched over the whole strip, and centred titles without
icons, made the top layout look like another app beside the sidebar
layout. Left-aligned pills with an icon are the same object in both.

### What was measured

Window captures without input:

- dark and light, four tabs (one awake, three asleep, three of the
  sites with an icon in the cache, one without): pills from the card's
  left edge, icons and left-aligned titles, the selected pill filled
  and hairlined, the sleeping ones dimmed with icon and title, the
  card's corners and inset;
- dark, twelve tabs: all equally wide, the strip full, titles cut with
  an ellipsis.
- With a working-tree hook (never committed) that opened a private
  window at launch: tabs on top, dark, "Private" in its own capsule
  after the navigation buttons, which keep theirs; the sidebar, dark
  and light, on a page that offers the reader button: "Private" whole
  in the middle of the footer, the reader button alone at the header's
  far end.

### What was not tried

- Nothing was clicked, dragged or hovered: selecting, closing and
  reordering pills, the field fill under the pointer, the close button
  appearing on a pill under the pointer.
- Pinned tabs in the strip, a tab playing sound, Compact density and
  a workspace theme behind the strip were not captured in this step.
- The card's hairline in dark appearance was seen on the new tab page
  in step S5, not again here: the pages loaded for these captures are
  white up to the card's edge.
- Unavailable back and forward in the toolbar are still drawn the way
  AppKit dims a disabled toolbar item, not at the token's 30%.
- The narrowest sidebar (180) and the icon rail were not captured in
  a private window; the rail hides the footer, and with it the label,
  as it hid the header before.
- A dark site icon on the dark strip (GitHub's) is as hard to see as
  in the sidebar.

## Sweep (decision 56c)

The owner's instruction after S8: "make sure the design is applied to
every surface". Steps S2 to S8 covered the sidebar, the address
palette, the new tab page, private windows, the panels, the library,
the JSON viewer, Settings and tabs on top. The sweep went through
everything else, searched the interface code for the old look (system
materials, the system accent, `NSColor` system colours, numbers
written into views) and brought what it found into the round's look.

### New shared pieces

- `design::fields`: text, password and search fields on a surface in
  the field colour; outlined 1.5 pt in the accent, with the caret in
  the accent, while they are edited; no system bezel or focus ring.
  The search field is the system's without its magnifier, which a
  field without a bezel draws over its own text.
- `design::dialog`: the fields and switches wong puts into alerts.
- `design::icon_plate` and `model::icon_contrast`: the light plate
  under site icons that are too dark for a dark surface.
- `controls::push_button`: a plain command as a small hairlined
  surface (the welcome window).
- `colors::SCRIM` (black 18%, what dims a page), `colors::ICON_PLATE`
  (#EDEDEF in dark, clear in light) and `colors::FOCUS_OUTLINE_WIDTH`
  (1.5), mirrored in the pages' style sheet with the other tokens.
- `page_theme`: the colour tokens as JSON for the two scripts that
  draw over web pages. A test fails when either script writes a
  colour itself or asks for one wong does not send.
- `controls::glass_surface` is gone: nothing is glass any more.

### The table

"Hook" in the last column means the surface was opened by a hook that
existed only in the working tree while the sweep was built (it called
the methods the menu commands and gestures call, four seconds after
launch) and was captured without input. "Launch" means a capture of a
plain launch. Every capture was taken in dark and in light unless a
line says otherwise.

| Surface | What it used | What it uses now | Seen on screen |
|---|---|---|---|
| Find bar | glass tinted with the system window colour, system search field and focus ring, a bare "Done" | `FloatingSurface` in the window's floating colour; the round's search field with the window's accent; arrows in the secondary colour; "Done" as a chip button; 12 from the card's corner | hook |
| Tab switcher (⌃Tab) | glass, rows 32 high, the highlighted row in the system's selection blue, a site icon only when the tab was awake | `FloatingSurface`; rows 38 high and 6 from the edge like the palette's, radius 10; the highlighted row the selected-row fill with a hairline; every row leads with the site's icon or the globe, sleeping tabs included | hook |
| Link preview (Glance) | a literal 35% black backdrop, a card with a literal shadow and radius 8, the buttons on a glass capsule | the `SCRIM` token; the card and the column of buttons are `FloatingSurface`s in the window's floating colour (a private window's in a private window); buttons secondary; insets from the spacing tokens | hook, also in a private window |
| Media card | field fill (already), default button colours, radius 8 | the row radius, title primary, play and close secondary, icon at the rows' size | not seen: needs a tab playing sound |
| Waiting note | card fill (already), the detail in the system's secondary label colour | the secondary text token, body size | not seen: shows only while the rules compile |
| Split view, focused pane | 2 pt outline in the workspace's colour, else the system accent; literal radius 8 | 1.5 pt in the window's accent (workspace colour, private accent or default), resolved for the window's appearance; card radius; gap from the tokens | not seen: needs a split |
| Drop hint of a dragged tab | 2 pt system accent outline over a 15% system accent fill | the `SCRIM` fill with a 1.5 pt outline in the secondary colour; card radius | hook |
| Dragged tab | a literal 55% | the named constant the sleeping icon uses | not seen: needs a drag |
| Focus mode | nothing of the old look: it hides the sidebar, the toolbar and the card's rounding | unchanged | not looked at again |
| Icon rail | tiles in the tokens (S3); no "Private" in a private window | the "Private" tag alone in the footer's place (54 of the rail's 76 points) | hook, private window |
| Floating sidebar (compact mode) | window colour and hairline (S2); a literal 30% shadow in both appearances | the floating shadow token for the appearance (40% dark, 22% light); radius and drop as named sizes | hook, dark only |
| Tab folders | system label colour, an unsized symbol in the button's tint | name primary, folder symbol secondary at the row symbol size | hook |
| Live folders | system secondary and tertiary label colours, unsized symbols | secondary text token for header, entries and the status line; symbols at the small symbol size | hook (header and the "Could not load" line; no entries) |
| Tab rename field | the system's bezelled field and focus ring | the round's field over the title, outlined in the window's accent, caret in the accent | hook |
| Several tabs selected | the selected-row fill (S2) | unchanged | not looked at again |
| Download animation | the symbol in the system accent | the primary text colour | not seen: 0.6 s of motion |
| Link hints | yellow labels (#FFD84D) with a literal shadow | key labels turned inside out: the text colour as fill, the card colour as text, hairline and the floating shadow, from the window's tokens | hook |
| Zap picker | red outline (#FF3B30) over 12% red; a black hint | outline in the window's accent over the `SCRIM` colour; the hint a floating surface (floating colour, hairline, shadow) | hook: the hint; the outline needs the pointer |
| Back, forward, reload in the toolbar (tabs on top) | image items: unavailable ones dimmed AppKit's way, all three in one glass capsule | items whose view is wong's icon button: unavailable back and forward at 30%; the three stand bare on the toolbar like the sidebar's | launch |
| Site icons too dark for dark surfaces | shown as made: GitHub's mark nearly unseen | a light plate (`ICON_PLATE`, radius a quarter of the side, the icon inset an eighth) in dark appearance, decided from the pixels | launch: sidebar rows, the strip, the switcher, `wong://bookmarks` |
| Dialogs (add bookmark, clear history, login, prompt, folder, live folder, workspace, container) | system text fields with the system focus ring, system checkboxes, system label colour | the alert stays the system's (see below); its fields are the round's, its on/off choices the round's switch, its form labels the primary text token | hook: add bookmark, clear history, login; the others share the same helpers and were not opened |
| Permission question, confirmations, the insecure-page explanation, extension consent, import and export | system alerts and panels with nothing of wong's inside | unchanged, see below | not opened |
| Welcome window | system window ground, layout as two system push buttons with the chosen one tinted in the system accent, symbols in the system accent, system push buttons | the window colour; the layout as the option cards of Settings; symbols secondary; texts in the text tokens; Skip, Back, Next as `push_button`, the one Return triggers on the selected-row fill | hook: pages 1 and 3 in dark, page 1 in light |
| Settings, pane picker | a toolbar whose chosen pane AppKit tints with the system accent | no toolbar: the round's segmented picker at the top of the window, the shown pane a neutral fill with a hairline; the title bar takes the window colour | hook |
| Settings, Shortcuts search field | the system's, with the system focus ring | the round's search field | hook, focused |
| Settings, option cards | no keyboard focus shown | the card is outlined 1.5 pt in the accent while its button has the keyboard, and gets its own outline back after | hook, dark; the hook gave the button the keyboard directly |
| Library search field | the system's | the round's search field, as high as the picker above it, with the window's accent | not seen |
| `wong://bookmarks` | a letter badge in a hue per site | the site's cached icon (`api/icon`, as on the new tab page), else a neutral letter on the field colour; folders a plain arrow | launch |
| `wong://history` | the same coloured badges | always the neutral letter: no icon is read or stored for a visit | launch |
| Pages' style sheet | a tertiary grey, a hover grey, a 3 px accent glow on focused fields, two literal shadows | secondary text token, selected-row token for hover, a 1.5 px accent outline, the floating shadow token; the list's own shadow is gone | launch |
| Error pages | tokens (S2); "Try Again" a capsule filled with the accent | a field-coloured button with a hairline; the accent only outlines it while it has the keyboard | launch |
| Reader page | its own paper, ink and link colours | card, primary, secondary, hairline, field and accent tokens under its own names; a test keeps them in step; its typography untouched | not seen: no article was loaded; the test covers the colours |
| Context menus, menu-bar menus | the system's | unchanged by design | - |

### What stays the system's, and why

- **Alerts and sheets.** Their window, title, icon and buttons are
  AppKit's, like the menus. An alert's default button is drawn in the
  system accent while its window is the key window; AppKit offers no
  colour for it that survives being the default button, and replacing
  some twenty alerts with windows of wong's own would be a rebuild of
  every dialog's keyboard and sheet behaviour, with nothing of it
  testable without input. What wong puts inside them is the round's.
- **Open and save panels, the print panel, the colour panel** are the
  system's and run outside wong's process.
- **Pop-up buttons** (in dialogs, Settings, the Boost editor, the theme
  panel) are the system's: their menus are system menus.
- **The spinner** of the waiting note is the system's.
- **The red of a warning** (the filled triangle on an insecure page
  with a password field, the conflict line in Settings > Shortcuts,
  "delete" under the pointer on wong's pages) is the system's red, not
  a token: it is a state the words alone should not carry, and the
  round has no second colour to give it.
- **Workspace and container colours** are the user's choice among the
  system's named colours, as before.

### Decisions the specification did not cover

- Settings lost its toolbar (decision 40 had it "like macOS's own
  settings windows"). A toolbar cannot show its chosen item without
  the system accent, and the picker is the control the library already
  uses for the same job.
- Reload became a bare icon button in the toolbar with back and
  forward, because an item with a view loses its glass and one glass
  circle beside two bare symbols looked like two kinds of button.
- Link hints are light on dark and dark on light (the text colour as
  the fill) rather than a quiet chip: they must be found at a glance
  on any page.
- A link preview's backdrop went from 35% to the palette's 18% black.
- The plate rule: an icon gets one when what is visible of it has an
  average luminance under 0.2 and it covers between 3% and 90% of its
  square. An icon that fills its square (a dark tile with a light
  letter) is left alone.

### Also fixed

- **Closing the library ended the app.** `toggle_library` kept the
  library borrowed while it refreshed the sidebar's buttons, which ask
  whether the library is open. The first close by hand panicked; the
  captures of S6 only ever opened it. Found when a release build that
  was being measured went down 41 seconds after launch.
- **Downloads into a missing `~/Downloads`** failed. The folder is
  created when a file is about to be saved or the folder is opened.
- **The tab switcher** showed no icon for sleeping tabs, because it
  asked the web view, which has no address while asleep.

### What was not tried

- Nothing was clicked, typed, hovered or dragged. Everything the
  table marks "hook" was opened by code and looked at; none of it was
  used.
- The system accent on an alert's default button and on a focused
  pop-up button was not seen, because wong's windows were never the
  key window during a capture.
- Turkish was not captured. The Settings picker has seven words in a
  560 point window; in English "Containers" and "Extensions" nearly
  touch.
- An app-wide accent (`NSAccentColorName` in the bundle) would give
  alerts and pop-up buttons the round's accent for users who keep the
  system's multicolour setting. It needs an asset catalogue and a
  packaged build and was not tried.

## Memory while the blocking rules compile

Not part of the look, but measured and changed in the same round
(decision 56c).

### What was found

The main process is small while the compiled blocking rules are cached
and large on the first launch after the filter lists change, when the
lists are converted and WebKit compiles them. `vmmap --summary` of the
main process during such a launch (release build) showed two allocators
at work:

| Zone | Whose | Before, while compiling | Before, after the compile |
|---|---|---|---|
| `DefaultMallocZone` | wong (Rust) and Foundation | 246 MB in 1.2 million allocations, from the first second until the last list was compiled | 14 MB allocated, 134 MB of freed pages still dirty |
| `WebKit Malloc` | WebKit | growing to 380 to 424 MB | 0.3 MB allocated |

- **wong's part** was the converted rules: about 115,000 rules as a
  tree of JSON values (`Vec<serde_json::Value>`), kept until both lists
  were compiled, and beside them each list's JSON text and its copy as
  a system string. Both lists were handed to WebKit at once.
- **WebKit's part** is its rule compiler. It runs in the app's process,
  not in a helper (the zone that grows is the main process's), parses
  the JSON into its own tree and builds the matching automata. Nothing
  wong passes changes how much that needs, short of fewer rules.

### What changed

`services/content_blocking/filter_converter.rs`, `mod.rs`.

- **No tree of values.** A rule is written into its list's text the
  moment it is made (`RuleList`) and its value dropped. The network
  list's text is built in one buffer sized once from the lists' length
  (13.5 MB of text from 3.6 MB of lists; a test keeps the estimate
  large enough), the element hiding list's in another (1.2 MB). The
  text is byte for byte what the old code produced (compared once over
  the bundled lists), so the converter's version and the compiled
  lists' names did not change.
- **One list at a time.** wong first asks WebKit for both compiled
  lists. Only when both answers are in does it convert, keep the text
  of the lists that are missing and drop the rest; then it hands WebKit
  one list, and the next when that one is done.
- **Dropped at once.** A list's text is dropped as soon as the system
  string for WebKit exists, and wong's reference to that string goes
  when the call returns. Nothing of the conversion is alive after the
  last list is compiled.

### What was measured

Release build (`cargo build --release`), a throwaway home, no page
loaded but the new tab page. The recompile was forced by moving the two
compiled lists out of WebKit's store
(`~/Library/WebKit/wong/ContentRuleLists/ContentRuleList-wong.*`, which
`HOME` does not redirect) before the launch; nothing in the code was
changed for it. Resident size is `ps -o rss` of the main process, ten
times a second; the footprint is the "Physical footprint" line of
`vmmap --summary`. The Mac was in use and short of memory during the
runs (macOS was swapping), so resident size moved by itself between
runs; the footprint, which counts swapped pages, is the steadier number.
The two lines marked "pair" were taken back to back.

| Launch | Resident, peak | Footprint, peak | wong's zone while compiling | 86 s after launch |
|---|---|---|---|---|
| Lists cached, after | 156 MB | 76 MB | 14 MB | 91 MB resident, 71 MB footprint at 26 s |
| Recompile, before | 1061 MB | at least 637 MB (read at 40 s) | 246 MB | 337 MB resident at 70 s |
| Recompile, before (pair) | 807 MB | 881 MB | 246 MB | 144 MB resident, 153 MB footprint |
| Recompile, after (pair) | 570 MB | 586 MB | 15 MB | 72 MB resident, 145 MB footprint |
| Recompile, after | 490 MB | 593 MB (read at 45 s) | 15 MB | 59 MB resident at 118 s |

So the peak fell by about 300 MB in footprint, which is wong's 246 MB
and the copies beside it. What is left of the peak is WebKit's own
compile: its zone reaches about 380 MB with wong's at 15 MB. The
compile also finished sooner in the paired runs (about 35 s instead of
70 s), which is the swapping it no longer caused, not a faster
compiler.

### What was not tried

- Fewer rules. The lists are converted whole; splitting them or
  leaving rules out is a protection decision, not a memory one.
- Compiling in a helper process, so that the memory is returned to
  the system when the helper ends. WebKit offers no way to move its
  compiler; wong would have to run a second process with its own
  WebKit and share the store.
- A debug build was not measured again; the 1.24 GB the round started
  from was a debug build's number.

## Later changes

Names this record uses that the code no longer has:

- `style.css` and its test `the_internal_pages_use_the_same_colours`
  (S2): the pages share `wong-pages.css` since ADR 0041, and its colour
  custom properties are generated from the theme files since ADR 0045
  (`theme::page_tokens`, tested by
  `each_appearance_declares_every_page_colour`).
- `design::controls::key_label` (S4) and `design/segments.rs` (S6):
  removed with ADR 0042. Keys are drawn as `transient::keycap`, and the
  library's picker is `transient::CapsuleSegments`.
- `settings::start_shows_recent` (S5): the new tab page's sections are
  read by `settings::new_tab_sections()` since decision 65/5 (ADR 0041).
  Recently visited sites are still off until switched on.
- `theme_css` (S7): gone with ADR 0041. The JSON viewer adopts the shared
  sheet (`internal_pages::page_style_sheet()`) and is told whether its
  window is private.
- `Pane::window_width` (S7): the Settings window is 860 points wide for
  every pane since ADR 0040 (`settings_window::layout::WINDOW_WIDTH`).
- `controls::push_button` (Sweep and the table): removed with ADR 0043.
  The welcome tour's buttons are `buttons::filled_button` (ADR 0040).
