# 0010: Phase 10 additions

Date: 2026-11-13
Status: accepted, awaiting the owner's review (project decision 35)

Phase 10 adds smaller everyday features on top of the finished browser.
Extension options pages and new windows (10a) are described in ADR 0009.
Password saving (10b) is deliberately not part of this phase's work; it
needs the owner's own decision. Notes on how each item is built and why:

## Pinned tabs and per-tab mute (10c)

- **Where pinned tabs live.** Pinned tabs are always the first tabs of a
  window. `TabList` keeps a pinned count and every operation preserves the
  rule: new tabs (even links opened from a pinned tab) land after the
  pinned group, and dragging never crosses the border; Pin/Unpin moves a
  tab across it.
- **Compact.** In the top strip a pinned tab is a narrow pill with the
  site's initial (wong fetched no site icons then; see ADR 0011); in
  the sidebar it is a shorter row with a pin glyph. Pinned tabs have no
  close button.
- **⌘W keeps pinned tabs (Safari's behaviour).** Pressing ⌘W on a pinned
  tab shows the first unpinned tab instead of closing it; when only pinned
  tabs are open, ⌘W does nothing and Close Tab is disabled. A confirmation
  dialog was the alternative; it was rejected because it interrupts every
  time and trains people to click through it, while "pinned tabs stay put"
  is what Safari users already expect. Close Tab in the tab's context menu
  and closing the window still close pinned tabs.
- **Commands.** Pin/Unpin and Mute/Unmute are in each tab's context menu
  (right-click or Control-click) and in the Window menu for the selected
  tab, whose titles follow the tab's state.
- **Mute uses a page script, not WebKit API.** WebKit has no public way to
  mute a `WKWebView` (only private calls) and no public "is playing audio"
  state: `requestMediaPlaybackState` reports silent, muted autoplay
  previews as playing too. So `browser_window/assets/tab_audio.js` runs at
  document start in every frame, in wong's own content world
  (`wong-tab-audio`), where the page's scripts cannot see, call or detect
  it. It reports when its frame becomes audible or silent and sets `muted`
  on the frame's `<audio>` and `<video>` elements while the tab is muted,
  re-muting any the page unmutes. On unmute it restores only the elements
  it muted itself. Each report is answered with the tab's mute state, so
  frames loaded later and restored tabs mute themselves.
- **Known limits of the script approach.** Sound from the Web Audio API,
  from media elements never added to the document (`new Audio()`), or
  inside shadow roots is neither muted nor shown by the speaker. A tab
  already playing when it is muted may sound for a moment while the
  message travels. Listed in `KNOWN-ISSUES.md`.
- **Speaker.** Tabs that play sound show a speaker; muted tabs show a
  crossed-out speaker even while silent, so a muted tab can always be found
  and unmuted. Clicking the speaker toggles mute.
- **Sessions.** Pinned and muted state is saved with the session and
  restored at launch. A plain tab is still written as a bare address, so
  session files from before this change load unchanged. Private windows
  are never saved, so their pins and mutes leave nothing behind.

## Clearing browsing data for a period (10d)

- **One entry point.** History > Clear History… was extended rather than
  adding a second dialog: it already asked for a period. It now also
  offers the last week, calls the longest period "All Time", and lists
  what to remove: history, cookies and website data, cached files, and the
  downloads list. Settings > Privacy keeps its one-click "Remove All
  Website Data…" button for the everything-forever case.
- **Defaults keep sign-ins.** History, cache and the downloads list are
  ticked; cookies and website data are not. Clearing history is a common,
  casual action, and signing the user out of every site as a side effect
  would be a nasty surprise. Removing them takes one deliberate tick.
- **WebKit does the site data.** `removeDataOfTypes:modifiedSince:` on the
  standard data store removes data changed since the start of the period.
  The cache types (disk, memory, fetch, offline application cache) are
  split from everything else by name; any type a future WebKit adds counts
  as site data, so ticking both boxes always removes everything.
  Private windows are not touched: their data never reaches the disk and
  disappears with the window.
- **Downloads list.** Finished and failed downloads started in the period
  are forgotten; the files stay. Running downloads always stay in the list,
  so a transfer is never hidden while it still writes a file.

## Picture-in-picture (10e): not built

Checked on 2026-11-13 with the macOS 27.2 SDK and a local test page in
wong. The page sees `document.pictureInPictureEnabled === true`, but
`video.webkitSupportsPresentationMode("picture-in-picture")` is `false`
and `requestPictureInPicture()` from a click fails with
`NotSupportedError: The video element does not support the
Picture-in-Picture mode`. The only setting for it,
`WKWebViewConfiguration.allowsPictureInPictureMediaPlayback`, is declared
inside `#if TARGET_OS_IPHONE` and does not exist on macOS; enabling it on
the Mac takes a private `WKPreferences` key. wong uses public API only
(ADR 0001), so picture-in-picture waits for a public macOS switch and is
listed in `KNOWN-ISSUES.md`.

## Default browser button (10f)

- **Where.** Settings > General > Default browser shows which app opens
  web links and a "Make wong the Default Browser" button.
- **Default means both schemes.** wong counts as the default only when it
  handles both `http` and `https` (`NSWorkspace
  URLForApplicationToOpenURL:`); if they go to different apps, both names
  are shown and the button stays available.
- **Never silent.** The button calls `setDefaultApplicationAtURL:
  toOpenURLsWithScheme:` for both schemes; macOS then asks the user to
  confirm, and Settings refreshes once macOS answers. wong never sets
  itself as the default on its own, at launch or anywhere else.
- **Only the installed app.** A bare binary (`cargo run`) cannot be
  registered with Launch Services, so the button is disabled there with
  a note. The bundle's `Info.plist` already declares the http/https URL
  types macOS needs.
- **Tested logic, untried click.** The state rules are unit tested. The
  real button has not been pressed during development, because it would
  change the owner's default browser; that first press is the owner's.

## Later changes (2026-11-20)

- Extensions can pin, mute and read the pinned and muted state of tabs
  since [ADR 0044](0044-extension-glue.md). Picture-in-picture is still
  not available (`docs/KNOWN-ISSUES.md`).
