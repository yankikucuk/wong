# Known issues

Things found but not fixed yet. Each entry says how it was found.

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
- **Dark site icons are hard to see in dark appearance.** A black icon
  on a transparent ground (GitHub's) nearly vanishes on the sidebar and
  on a favourite tile. Icons are shown as the sites made them. Noted
  2026-11-15.
- **Sites never opened since the icon cache exists show a globe.** A
  bookmark's icon is stored the first time its site is loaded in a
  standard window. Noted 2026-11-15.
- **Clear brings back at most 100 tabs.** Reopen Closed Tab keeps the
  last 100 closed tabs (in memory only); a workspace with more loses the
  oldest when cleared. Noted 2026-11-15.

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
- **An option card shows no keyboard focus.** The cards for layout and
  density take clicks through a see-through button, which draws no focus
  ring; with full keyboard access a card can be reached and pressed but
  not seen as focused. Noted 2026-11-15.
- **Settings still shows the system accent in two places.** A focused
  search field (Shortcuts) has the system focus ring, and the toolbar
  tints the chosen pane while the window is the key window. Both are
  drawn by AppKit. Noted 2026-11-15.

- **The top layout's pills were only looked at.** Step S8 was seen in
  window captures (dark and light, four and twelve tabs, a private
  window opened by a temporary hook). Not yet tried by hand: selecting,
  closing and dragging a pill, pills under the pointer, pinned tabs and
  a tab playing sound in the strip, Compact density. Noted 2026-11-15.
- **The icon rail of a private window does not say "Private".** The
  label is in the sidebar's footer, which the rail hides (it was in the
  header, which the rail hides too). The window's colours still tell.
  Noted 2026-11-15.
- **Back and forward in the toolbar dim the way AppKit dims them.** With
  tabs on top, unavailable back and forward are disabled toolbar items;
  their strength is AppKit's, not the 30% of the sidebar's buttons.
  Noted 2026-11-15.

### From the decision 46 audits (2026-11-13), not done yet

The other privacy and security findings were closed on 2026-11-15 (ADR
0033).

Privacy and security:

- **Password fields inside shadow roots are not seen.** The "password on
  an insecure page" warning watches the page's own document, also for
  fields added later (ADR 0033), but not inside components' shadow roots.
- **Local addresses over plain http are untried in the packaged app.** The
  packaged app refuses plain `http://` sites (App Transport Security, ADR
  0033); a public http-only site was measured. Whether router and device
  pages on local addresses (`192.168.…`, `.local`) still open there has
  not been tried: the development build has no such rule, so it cannot
  show it.

Performance:

- **The tab list is rebuilt from scratch on every change.** Merging
  updates, ignoring hidden workspaces and building tab menus only when
  they open removed most of the cost; keeping rows and updating only the
  ones that changed would remove the rest.
- **Address field suggestions query the visits table per key press.** The
  query uses `LIKE '%…%'` and groups all visits. A summary table of pages
  (one row per address) kept current on each visit, or a short delay after
  the last key, would make it cheaper with very large histories.
- **Measured, not worth changing:** converting the bundled filter lists
  takes about 0.1 s in a release build (WebKit's own compile, which runs in
  its process, is the long part), and hashing them at launch takes a few
  milliseconds.
