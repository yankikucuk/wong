# 0044: Extension glue for MV2 (and MV3) extensions

Date: 2026-11-18
Status: built (project decisions 68 and 69/1). Extends ADR 0009 (web
extensions) and ADR 0010 (pinned tabs, per-tab mute).

## Context

Decision 68 checked how well wong runs Manifest V2 extensions on WebKit's
`WKWebExtension` API. Most of the API is WebKit's own and worked. Seven
gaps were wong's: WebKit asks the browser for them through delegate
methods and protocols, and wong had not answered.

1. The toolbar button never changed: no icon, badge, title or enabled
   state from `browserAction` / `pageAction` / `action`
   (`webExtensionController:didUpdateAction:forExtensionContext:`).
2. Manifest `commands` (keyboard shortcuts) never ran
   (`WKWebExtensionContext performCommandForEvent:`).
3. `tabs.create({active: false})` selected the new tab, and
   `tabs.onActivated` always said `previousTabId: -1`.
4. `tabs.update({pinned})`, `tabs.update({muted})`, `tabs.duplicate`,
   `tabs.detectLanguage`, `tabs.onMoved` and the window's frame, type and
   state were missing, although wong has pinned tabs, per-tab mute and
   zoom.
5. The toolbar button had no menu (`contextMenus` with
   `contexts: ["browser_action"]`).
6. Options pages went through WebKit's fallback (`openNewTab`), and the
   ⌘L address palette opened over them like over an empty new tab.
7. Removing an extension left its storage and its pages' website data
   behind.

Only public API may be used (no private WebKit SPI), no new crates, and
colours only from `ui::design::palette`.

## Decision

### 1. Toolbar action state (`ui/extensions/actions.rs`)

The controller delegate implements `didUpdateAction`. Any action change
refreshes the extension buttons of every standard window; a window also
refreshes them when its selected tab changes. Each button reads
`context.actionForTab(selectedTab)`, so per-tab state (a tab's badge,
`pageAction` enabled for one tab) follows the selection, and shows:

- the action's icon (`iconForSize:` at the toolbar size), falling back to
  the extension's own icon, then the puzzle-piece symbol;
- the badge (`badgeText`) as a small capsule at the button's top trailing
  corner: `palette::ACCENT` fill, `palette::ON_ACCENT` text, at most four
  characters, control characters dropped (`badge_display`, tested). The
  colour an extension asks for (`setBadgeBackgroundColor`) is not exposed
  by WebKit, and wong keeps to its own palette anyway;
- the title (`label`) as tooltip and accessibility label, the extension's
  name when the title is empty; the badge is the accessibility value;
- the enabled state (`isEnabled`): a disabled action's button is disabled.
  This is what `pageAction` and `action.disable()` turn into.

### 2. Keyboard shortcuts (`ui/extensions/commands.rs`)

A local key-down monitor offers keys to every loaded extension's
`performCommandForEvent:`, in load order, before AppKit dispatches
them. Load order is usually install order, but WebKit reads extensions
asynchronously at launch and one turned off and on again comes last.
With no extension loaded the monitor offers nothing and walks no menus.
Precedence, highest first:

1. **System shortcuts** (⌘Q, ⌘H, ⌘⌥H, ⌘M, ⌘Tab, ⌘`, ⌘Space, ⌘⇧3/4/5,
   ⌘⌥Esc, ⌘⌥D, ⌃⌘Q, ⌃⌘F, ⌃ with an arrow or Space) are never offered.
2. **wong's shortcuts**: every key equivalent on the menu bar at that
   moment, built-in or set in Settings > Shortcuts, hidden alias items
   included, is never offered. An extension cannot take a wong shortcut,
   whatever its manifest says.
3. **Typing**: keys without ⌘, ⌥ or ⌃ are never offered.
4. **Extension commands** get everything else; the first extension whose
   command matches runs it and the key stops there.
5. **The page** gets the rest, as before.

Keys are only offered while a standard browser window is key: never in a
private window, Settings or a dialog (the shortcut recorder sees every
key). `_execute_browser_action` / `_execute_action` perform the action,
which opens the popup under the toolbar button. The rule is a pure
function (`commands::owner`) with unit tests. Not built: a menu listing
extension commands (optional in the brief, left out to keep this round
small).

### 3. New tabs from extensions

`openNewTabUsingConfiguration` honours `shouldBeActive`, `index`,
`window`, `shouldBePinned` and `shouldBeMuted`. The tab is inserted with
`TabList::insert_at` (tested), which keeps the selection when the tab
opens in the background and never lands among pinned tabs. The page
starts loading before the tab is shown. `didActivateTab:previousActiveTab:`
gets the tab that was selected in that window before, unless it closed.

### 4. Tab and window methods

- Pinned and muted go through wong's own `toggle_pinned` / `toggle_muted`,
  so the sidebar, session and Essentials follow; changes by the user are
  reported too (`didChangeTabProperties` with Pinned, Muted,
  PlayingAudio).
- `zoomFactor` / `setZoomFactor` use `pageZoom`, kept in wong's range and
  remembered for the site in a standard window, like ⌘+ (Chrome's
  default per-origin zoom).
- `duplicate` opens the tab's address in a new tab where WebKit's
  configuration puts it (after the original, active by default).
- `detectWebpageLocale` returns the page's declared `<html lang>` as a
  locale (`locale_identifier`, tested). wong does not guess a language
  from the text.
- Moves the user makes (drag, Move Tab Left/Right, pinning) are reported
  with `didMoveTab:fromIndex:inWindow:`.
- Windows answer `windowType` (always normal), `windowState` (minimised,
  full screen, zoomed as "maximized", normal) and `setWindowState`,
  `frame`, `screenFrame` and `setFrame` (AppKit coordinates; WebKit
  flips them).

Private windows stay invisible: they are never listed, their tabs are
never reported, and the key monitor ignores them.

### 5. The button's menu

Each extension button has a menu holding the `menuItems` of its action
for the selected tab: the items the extension created for the
`browser_action`, `page_action` or `action` context. The brief named
`context.menuItemsForTab:`, but WebKit documents and implements that as
the `"tab"` context (a tab's own menu), so it returned nothing for the
button; the action's list is the right one. The menu is filled whenever
the button's state is refreshed and again just before it opens (AppKit
never opens an empty menu, so filling it only on opening never worked).
The button is a small `NSButton` subclass (`actions::ExtensionButton`)
that opens the menu on a right click or ⌃-click. The menu's title names
the extension; the window is found from the button that owns the menu.

### 6. Options pages

The delegate implements `openOptionsPageForExtensionContext:` and opens
the page the way Settings > Options… does. Tabs opened for extensions
load before they are shown, so the address palette (which opens for an
empty new tab) no longer covers them.

### 7. Removing an extension

`extensions::remove` (`ui/extensions/data_removal.rs`) also deletes:

- the extension storage of its context identifier, through
  `fetchDataRecordsOfTypes:` + `removeDataOfTypes:fromDataRecords:`
  (works whether the extension is loaded or not);
- the website data of its own pages (background, popup, options) from
  the controller configuration's website data store, by the host of its
  `webkit-extension://` origin. WebKit picks a new host at every load, so
  wong takes it from the loaded context, or from
  `last_origin_host`, which the registry keeps when an extension is
  turned off. Since every extension has a fixed origin (below), an
  extension known by neither falls back to that fixed host
  (`webkit-extension://<id>/`).

WebKit's `State.plist` for the identifier stays; it holds only the name,
version and last base URL and has no public API.

## Not possible with public API (WebKit limits)

- `tabs.move` needs the private delegate method
  `_webExtensionController:moveTabs:toIndex:inWindow:…`; it stays "not
  implemented".
- `tabs.highlight` is not in WebKit's API.
- WebKit's `pageAction` is the generic action object: it has
  `enable`/`disable`, not Chrome's `show`/`hide`/`show_matches`.
- WebKit resets a tab's own action state (badge, enabled) when the tab
  navigates, so per-tab state set before a load does not survive it.
- The badge colour an extension sets is not exposed.

## Consequences

- MV2 suite (decision 68 test extensions, rerun 2026-11-18): every
  `tabs` test passes except `tabs.move` and `tabs.highlight` (above).
- A tab put to sleep or rebuilt for another autoplay rule gets a new web
  view, which extensions see as a close and an open
  (`didReplaceTab:withTab:` is not used yet; KNOWN-ISSUES).
- While an extension is loaded, the key monitor walks the menu bar for
  every key with ⌘, ⌥ or ⌃
  (plain typing returns before that), so a shortcut changed in Settings
  is respected at once. On keyboard layouts where macOS adapts a
  built-in shortcut (⌘, read as ⌘Ö on a Turkish keyboard), the adapted
  key is not in the menu item and could reach an extension command bound
  to exactly that key.

## Extension pages get their own data store (2026-11-18)

### Context

The official Bitwarden 2026.10.2 Chrome (Manifest V3) build showed only
its spinner when its popup opened, while the Firefox (MV2) build worked.
The popup started, read `storage.local`, then posted to its `session`
port to the background and failed at once (`postMessage` threw: the port
was already disconnected), so it waited forever for the background's
in-memory state.

The background was gone because WebKit's tracking prevention (ITP) had
deleted the website data of the extension's origin. Extension pages used
`WKWebsiteDataStore.defaultDataStore`, the store of standard tabs. ITP
removes the script-written data (local storage, IndexedDB, caches,
service worker registrations) of every site without unexpired user
interaction, but only once the store's oldest recorded interaction is
older than its minimum interval between removals (about an hour). Tabs
record interaction with every site the user clicks in; an extension's
background never gets any. So in any store that had been browsed, the
extension origin was removed shortly after load (`dataRecordsRemoved = 1`
in `ResourceLoadStatistics/observations.db`), its MV3 service worker
registration with it, and the popup found no listener for its port. An
MV2 background page survives the same removal, which is why the Firefox
build worked.

Evidence: with a copy of the debug build's WebKit folder the popup spun
every time; with an empty one it never did. Bisecting the folder
narrowed it to `WebsiteData/ResourceLoadStatistics`, then to the rows of
domains with recorded user interaction (with only rows without
interaction the popup worked). This also explains why earlier tests in a
"fresh home" spun: `HOME` gave wong a fresh Application Support folder,
but WebKit's folder is named after the executable and was shared by all
runs. The prepended logger that "fixed" it only changed timing; it was
not the cause.

### Decision

- Extension pages use a persistent store of their own,
  `WKWebsiteDataStore dataStoreForIdentifier:` with a fixed identifier
  (`services::web_view_configuration::extension_pages_data_store`). Both
  the controller configuration's `webViewConfiguration.websiteDataStore`
  (the store the background, popup and options web views are made with)
  and its `defaultWebsiteDataStore` (the store the `cookies` API sees and
  the one removing an extension cleans) name it. It follows the shared
  store's proxy setting, as extension pages did before. In this store
  only extension pages record interaction.
- Each extension gets a fixed origin, `webkit-extension://<id>/`
  (`extensions::base_url_for`), set before its context loads. WebKit's
  default host is new at every load, which loses the interaction ITP saw
  there (and the pages' own website data) at every launch.

Only public API is used. There is no public way to switch ITP off for a
store or to exempt an origin from its removals (WebKit's exemption lists
are app-bound, managed and private "persisted" domains).

### Consequences

- The official Bitwarden Chrome build's popup shows "Security,
  prioritized / Create account / Log in" with the WebKit folder that made
  it spin before, in an empty one, and again after a relaunch. The
  Firefox build and the MV2 core test extension behave as before (same
  passes and failures).
- Remaining limit (KNOWN-ISSUES): the rule still holds inside the new
  store. Once any extension page has recorded interaction more than about
  an hour old, an extension origin without unexpired interaction loses
  its script-written data and an MV3 background stops until the next
  launch. Using an extension's popup records interaction for its fixed
  origin, so extensions in use are kept. Seeding the store with old
  interaction reproduced the spinner for an extension never used and
  showed it gone once its origin had recent interaction.
- Website data extension pages kept in the tabs' store stays there,
  unused; it was already unreachable, because the origin changed at every
  launch.
- Clearing website data from Settings does not touch the extension pages'
  store; removing an extension does, for that extension's origin.

## A WebSocket in an MV3 service worker hangs its process (2026-11-18)

### Context

Decision 76: with Yankı's signed-in Bitwarden data, the official Chrome
build's toolbar button opened nothing, or an empty popover. With a fresh
state the popup worked. Bisection had pointed at Bitwarden's own
`LocalStorage.db`, which is where a signed-in account lives.

### What was found

Safari's Web Inspector, attached through the Develop menu (extension
contexts follow the Developer switch since this investigation), could
show the background's host page and the popup page, but the service
worker never answered a console evaluation. A `sample` of the extension's
WebContent process showed why. WebKit runs an extension's service worker
on that process's **main thread** (`WorkerMainRunLoop`), and the main
thread was parked for good in:

```
constructJSWebSocket1
  WebSocket::create / WebSocket::connect
    WorkerThreadableWebSocketChannel::WorkerThreadableWebSocketChannel
      waitWithSTWParticipation(BinarySemaphore&)
```

The worker-side WebSocket channel waits for a task on the main thread
while it is itself running on the main thread, so it waits forever (no
CPU use). Nothing else in that process runs again: no timers, no
messages from the popup, no inspector.

Bitwarden opens that WebSocket only for a signed-in account:
`MainBackground.bootstrap()` ends with a 500 ms `setTimeout` that calls
`serverNotificationsService.startListening()`, which connects SignalR
(`SignalRConnectionService.connect$`, `skipNegotiation: true`,
`transport: WebSockets`) and so `WebSocketTransport.connect` runs
`new WebSocket(...)`. That is why the background's logs stopped right
after start-up and why removing the signed-in state "fixed" it.

A six-line Manifest V3 extension whose service worker only calls
`new WebSocket("wss://example.invalid/hub")` from a `setTimeout` hangs
the same way in a fresh home (main thread: `DOMTimer::fired` ->
`ScheduledAction::execute(WorkerGlobalScope&)` -> the stack above), and
its popup never appears. The same extension with `fetch` instead answers
its popup at once. WebKit build 22625.1.29.11.28 on macOS 27.0.1.

### Decision

wong is not at fault and changes nothing in its glue for this: the
service worker's thread, and the WebSocket channel, are WebKit's. No
public API chooses where an extension's service worker runs or keeps
`new WebSocket` from creating its channel. A workaround would have to
change the extension's own code or manifest (for example a
`connect-src` that refuses `wss:`, which makes the constructor fail
before the channel is made), which is a product decision, not glue.

### Consequences

- Any Manifest V3 extension whose service worker opens a WebSocket
  hangs its pages in wong (and, by the same code path, presumably in any
  app using WebKit's extension API; Safari was not tried). Bitwarden's
  Chrome build is unusable while signed in. Its Firefox (MV2) build runs
  its background as a page, where WebSocket works.
- Listed in `docs/KNOWN-ISSUES.md`; worth reporting to WebKit.

## Later changes (2026-11-20)

- The WebSocket hang above is worked around since decision 78
  ([ADR 0047](0047-service-worker-as-page.md)): a Manifest V3 extension
  whose background is only a service worker, and that passes a scan of
  its worker script, runs that script as a background page instead
  (`model::service_worker_as_page`, `ui/extensions/page_background.rs`;
  Settings > Extensions can turn it off per extension). Bitwarden's
  Chrome build does not pass the scan and still hangs when signed in
  (`docs/KNOWN-ISSUES.md`).
