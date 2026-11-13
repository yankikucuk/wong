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
- **The start page's search field shows through the floating address
  bar.** ⌘T on the start page opens the floating address bar over the
  page's own search field (on purpose, ADR 0029), but the glass lets the
  page's placeholder show through, so two texts overlap. To be solved in
  the UI/UX round, for example by hiding the page field while the bar is
  open. Found 2026-11-13 while checking the design tokens (decision 46).
- **Toolbar and menu symbols are sized by AppKit.** They keep
  `NSImage::imageWithSystemSymbolName` without a point size, because
  toolbars and menus scale their images themselves; only symbols in
  wong's own views use `symbol_size` (ADR 0030). Noted 2026-11-13.

### From the decision 46 audits (2026-11-13), not done yet

Privacy and security:

- **Downloads start without asking.** A page can start downloads on its
  own and fill ~/Downloads. File names are cleaned (folders, hidden names,
  control and invisible direction characters), but there is no per-site
  "allow automatic downloads" question yet.
- **The internal pages' trust flag belongs to the window.** The flag that
  lets a wong:// page call its own `api/` is set per window, not per tab
  and address. No way to abuse it was found; tying it to one web view and
  URL would be tidier.
- **Permissions are remembered per host, not per origin.** Camera,
  microphone and location answers for `example.com` also apply to
  `example.com:8443`. WebKit's secure-context rule already keeps plain
  http pages out.
- **Password fields added after the page loaded are not checked.** The
  "password on an insecure page" warning looks once, when the page
  finishes loading.
- **A Boost's style element is visible to the site.** Sites can read the
  `<style>` wong adds for a Boost (in private windows too), a small
  fingerprinting signal.
- **The user agent's Safari version is fixed** (`Version/27.0`) and will
  drift from the real Safari after system updates.
- **Reader pages keep `<meta http-equiv=refresh>`** if Readability leaves
  one in the article; the stricter policy blocks scripts, forms and
  plain-http resources but not a refresh.
- **Not confirmed at runtime:** that Intelligent Tracking Prevention blocks
  third-party cookies inside container data stores, and how App Transport
  Security applies to web views without an `NSAppTransportSecurity` key.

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
