# 0047: MV3 service workers run as background pages

Date: 2026-11-19
Status: built (project decision 78). Works around the WebKit fault in
ADR 0044, "A WebSocket in an MV3 service worker hangs its process".

## Context

WebKit runs a Manifest V3 extension's background service worker on its
WebContent process's main thread (`WorkerMainRunLoop`). There,
`new WebSocket()` blocks for good in
`WorkerThreadableWebSocketChannel::Bridge::initialize`: the channel waits
for a main-thread task while it runs on the main thread. This is a WebKit
regression from commit 502bfe7b3124 (2025-02, bug 287784). The
extension's background, its popup and its inspector stop. Signed-in
Bitwarden (Chrome MV3 build) hits it through its SignalR WebSocket.

A background *document* does not have the problem: a page's WebSocket
runs on the page's own thread. WebKit's manifest parser (`WebExtension.cpp`,
`populateBackgroundPropertiesIfNeeded`) accepts
`background.preferred_environment`; with `["document"]` it drops
`service_worker` and uses `scripts` (or `page`). Since WebKit 2024-03
(`afcd0d3bf64b`) `scripts` also wins over `service_worker` without a
preference. Safari ships extensions this way (uBlock Origin Lite lists
`scripts`; Bitwarden's Safari build is an MV2 page). No public API picks
the environment for an extension, so the manifest is the only lever.

## Decision

### Which extensions

`model::service_worker_as_page::classify`: `manifest_version` is 3 and
`background` is an object with a non-empty, relative `service_worker`
and **none** of `scripts`, `page` or `preferred_environment` (any value
counts: the author said something about the background, and wong does
not second-guess it). Everything else, MV2 included, is loaded exactly as
before.

### The copy

`ui::extensions::page_background` keeps a private copy next to the
installed original: `Extensions/<id>/page-background/`, built in
`page-background.partial/` and renamed into place, so a half-made copy is
never loaded.

- **Folders** are copied with `registry::copy_tree` (links left out, as
  at install).
- **Zips** are first read with `/usr/bin/unzip -p <zip> manifest.json`
  (to standard output only), so archives this does not concern are never
  unpacked. A qualifying archive's central directory is read in Rust
  (`model::zip_listing`) and refused when an entry name is absolute,
  holds a `..` part, a backslash or NUL, or is a symbolic link ("zip
  slip" and link-through writes). Only then does `/usr/bin/ditto -x -k
  --noqtn <zip> <copy>` unpack it, with fixed arguments. ZIP64 and
  multi-disk archives are not read and keep their service worker. After
  unpacking (or copying) the tree is walked again and any link aborts.
- **The manifest** is the only file that changes
  (`rewrite_manifest`). The original text is parsed with `serde_json` to
  check its shape; then the top-level members are walked with a small
  scanner to find the `{` of `background`, and
  `"scripts": [<worker>], "preferred_environment": ["document"], ` is
  inserted right after it. Key order, spacing, `service_worker` and
  `type` stay byte for byte (re-serialising would reorder keys, since
  serde_json's map is sorted). `type: "module"` makes WebKit generate
  `<script type="module">`, so an ES module worker stays a module. The
  result is parsed again and must list the worker under both keys; a
  manifest with two top-level `background` keys, comments or invalid
  JSON is refused. A UTF-8 byte order mark is kept.
- **Loading.** `resource_to_load` returns the copy when it is prepared
  and the entry's switch is on, otherwise the original. `start`,
  turning an extension on, installing and the switch all go through it.
  The context's `uniqueIdentifier` (the registry id) and base URL
  (`base_url_for`, `webkit-extension://<id>/`) are set as before, so
  `storage.*`, the pages' website data and a sign-in survive moving
  between the original and the copy. Installing reads the original for
  the consent dialog and then loads the copy (same permissions).

### The scan

The copy is only used when the worker does not need a real service
worker. `scan` reads the worker's text, and for a module worker every
file it imports with a relative static `import`/`export … from`
(and string `import()`), up to 512 files of at most 32 MB each. It is a
text scan, not a parser: strings and comments count too. A false finding
only keeps the extension on its service worker, which is the old
behaviour, so it errs that way. Identifiers are matched whole.

| Finding | Matched | Not matched (why) |
|---|---|---|
| `importScripts()` | `importScripts(` as a call, also `self.importScripts (` | `o.g.importScripts&&…` (a feature test, no call) |
| `registration` | `registration.` member access (`self.registration.showNotification`, `registration.pushManager`) | `self.registration` read as a value, `registration?.x`: feature detection, `undefined` in a page |
| `clients` | `clients.` member access | `ipcclients.x`, the word in a string list |
| `skipWaiting()` | the identifier, any use | `skipWaitingList` |
| install/activate/push/fetch events | `addEventListener(` + quoted `install`, `activate`, `push`, `fetch` | `"message"`, `"installed"`, `runtime.onInstalled` |
| `oninstall` … | `oninstall`, `onactivate`, `onpush`, `onfetch` | `onfetching` |
| `ServiceWorkerGlobalScope` | any use except after `typeof` | `typeof ServiceWorkerGlobalScope` (feature test) |

The outcome (prepared, refused with its findings, not applicable, or
failed with a reason) is kept in `Extensions/<id>/page-background.json`
and logged at load ("keeps its service worker; it uses …").

**Bitwarden's Chrome build (2026.10.2)** was checked against every rule:

- `self.registration` fires the brief's naive rule, but it is feature
  detection: `const e = self?.registration; webPush = e != null ? new
  WebPush(…, e) : new NoopWebPush()`. In a page it is `undefined` and the
  no-op is used. Hence the refined "member access only" rule.
- `clients` appears only inside other identifiers
  (`ipcclientsubscription`) and in a word list; whole-identifier matching
  leaves it out.
- `importScripts(` is **real use**: webpack's chunk loader for the
  `webworker` target, `o.f.i = (chunk) => installed[chunk] ||
  importScripts(o.p + o.u(chunk))`, and the MV3 path calls `o.e(719)` at
  start-up to load the WASM SDK chunk (`719.background.js`). In a page
  `importScripts` does not exist, so the background would throw while
  starting. The rule stays and **Bitwarden's Chrome build keeps its
  service worker**. A copy forced into a page anyway (test only, not
  shipped) showed the popup's spinner indefinitely, confirming the
  refusal. Preloading the chunk through `scripts` does not help either:
  this runtime does not adopt chunks pushed before it starts.

### The cache

The copy is keyed by `cache_key_text`: `FORMAT_VERSION`, the resource's
name, and every original file's relative path, size and modification
time (nanoseconds), sorted; its SHA-256 (`services::sha256`) is stored in
the outcome file. An unchanged extension is reused (a launch only reads
file metadata); a replaced or touched one is rebuilt; a new
`FORMAT_VERSION` rebuilds every copy. Hashing every byte would also catch
an edit that keeps size and time, which only a deliberate tool does;
reading a 20 MB bundle at every launch is not worth that. Refusals are
cached the same way, so a refused zip is not unpacked again. The first
preparation of a large zip runs on the main thread before the extension
loads and takes a moment (unpacking); later launches do not.

### Settings

Settings > Extensions shows under a prepared extension's name
"Background runs as a page (WebKit workaround)" ("Arka plan sayfa
olarak çalışıyor (WebKit geçici çözümü)"), and a "Background as a page"
row with the redesign's switch. Off, the row explains that the
background runs as a service worker, where a WebSocket stops the
extension. A refused extension says "Background stays a service worker:
it uses …". The switch is `ExtensionEntry::background_as_page` in
`extensions.json`, `#[serde(default = "background_as_page_by_default")]` (true), so entries saved before it
existed get the workaround. Changing it unloads the extension and loads
it again from the folder that now applies. Only design components are
used; no colour is written outside the theme files.

### Removing

`data_removal::remove_page_copy` deletes the copy, a leftover partial
copy and the outcome file before `Extensions/<id>` itself is deleted.
Turning the switch off keeps the copy, so turning it on again is
immediate.

## Verification (2026-11-19)

Uniquely named debug binary (`wong-swpage`), scratch homes, buttons
pressed by pid through accessibility, windows captured by id:

- Six-line repro (service worker opens `wss://example.invalid/hub` from a
  `setTimeout`; its popup asks the background for "pong"): switch off at
  launch, the popup never appeared; switch on, it showed
  "answer: pong". Turning the switch off and on in Settings reloaded the
  extension each time and the popup answered "pong" afterwards; turned
  off at run time, the popup answered `undefined` (no background).
- Bitwarden Chrome 2026.10.2, fresh install: refused (`importScripts()`),
  loaded as before, popup shows "Security, prioritized".
- Bitwarden Firefox 2026.10.2 (MV2) and the MV2 core test extension:
  not applicable, no copy made, popup and background tests as before.

## Removal once WebKit is fixed

WebKit commit 60e7492cd3b7 (2026-11-10, bug 325495) moves a worker
WebSocket's channel handling off the main thread and may fix the
deadlock; it is on WebKit main only. When a macOS release ships with it:
run the repro with the switch off; if it answers, delete
`page_background.rs`, `model::service_worker_as_page`,
`model::zip_listing` (if nothing else uses it), the Settings row and
strings, and make `resource_to_load`'s callers use
`entry.resource_path` again. A `background_as_page` key left in
`extensions.json` is then ignored (the registry does not deny unknown
fields). Leftover
`page-background*` folders are deleted with their extension; a one-time
sweep can remove them earlier.

## Risks

- A page is not a service worker. Code that is valid in both but behaves
  differently (`self` is `window`, `globalThis.document` exists, idle
  unloading follows the page's rules) may change behaviour; the scan only
  catches the listed features, and only in text it can see (not code
  fetched or evaluated later, not dynamic imports with computed names).
- The scan is text based; a false negative would make a background throw
  where it worked before. The switch is the escape hatch.
- WebKit may keep the extension's earlier service worker registration
  for its origin after a switch to a page; WebKit unregisters it when
  the background unloads, and extension-scheme loads never reach
  service worker interception (WebKit bug 330478).
- The copy doubles the extension's disk use while it exists.
- Bitwarden's Chrome build, the case that motivated this, is not helped
  (above); its Firefox build is the working option.
