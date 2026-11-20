# 0046: A temporary crash journal

Date: 2026-11-18
Status: built (project decision 71). Temporary: to be removed once the
crashes it is meant to explain are understood.

## Context

Build 212 aborted inside `webView:decidePolicyForNavigationResponse:`:
an objc2 getter that may never return nil got nil and panicked, and a
panic inside an Objective-C callback aborts a release build. macOS's
`.ips` report named only the function. It could not say what the owner
was doing or which site was open; he remembered "Wikipedia open, ⌘L,
typed a site, ⌘↩, crash", and the crash could not be reproduced from
that. The owner asked for "something that records crash reports nicely,
for now; we remove it later".

Decision 5 rules out crash reporting and telemetry. Its purpose is that
nothing about the user leaves the Mac without being asked for, so a
journal that never leaves the Mac fits inside it.

## Decision

One module, `src/services/crash_journal.rs`, installed first thing in
`main`.

### The panic hook

`std::panic::set_hook` puts a hook in front of the one already set,
which still runs afterwards (Rust's default prints to standard error).
The hook runs before the panic unwinds, so before a release build
aborts at the Objective-C boundary. It writes
`~/Library/Logs/wong/crash-<UTC time>.txt`, for example
`crash-2026-11-18T21-02-33Z.txt`, with:

- the panic message and `file:line:column`;
- the thread's name;
- a forced `std::backtrace::Backtrace`, symbolised (release builds keep
  their symbols, see `Cargo.toml`);
- `CFBundleShortVersionString (CFBundleVersion)`, or the cargo version
  when run unbundled;
- the macOS version;
- the time since launch;
- the last 50 breadcrumbs, oldest first.

The version, macOS version and folder are read once at launch, so the
hook makes no Objective-C calls. It uses plain std I/O, writes with
`create_new` (two panics in one second get `-2`, never an overwrite),
flushes to disk, and never panics itself (a panic inside the hook would
abort before the file is written). It does not wait for the breadcrumb
lock (the panicking thread may hold it). After writing it deletes the
oldest crash files so at most 20 stay; other files in the folder are
left alone.

### Breadcrumbs

A ring of 50 `(time since launch, short text)` entries behind a
`Mutex`. The same text twice in a row counts up (`(x12)`) instead of
taking another place, so a page with many frames cannot push out what
the user did. Notes are recorded at:

- the address palette opening and closing;
- an address submitted in the current tab or in a new tab (⌘↩), with
  its target;
- a navigation started (host, main frame / subframe / new window, and
  wong's answer), a navigation response (host, main frame or not),
  finished and failed (host, error domain and code);
- the web content process terminating;
- a tab opened, closed and selected (with its host); a window opened
  (standard or private) and closed;
- an extension's toolbar button clicked and its popup shown (extension
  name);
- a dialog shown (its title's `Text` key, or its icon's symbol when the
  title is formatted text);
- a download started (host of the page);
- a Settings pane chosen (its identifier).

### What is never recorded

- Full addresses, paths, query strings, fragments, user names and
  ports: `crash_journal::site` keeps the host only. `file:` addresses
  read "local file", wong's pages "wong://history" and so on.
- Search words: a submission reads "search", or "bang !w" for a search
  shortcut, never the typed text.
- Page content and titles.
- Hosts of private windows: they record "private window".

As a safety net, `crash_journal::note` cuts any word that looks like a
web address to its host and caps a note at 160 characters. Unit tests
cover the ring, the redaction, private windows, the report layout and
the pruning.

### Showing the files

Help > Show Crash Logs ("Çökme Günlüklerini Göster") opens the folder in
Finder and creates it when missing. At the next launch after a crash a
small note in wong's own dialog style (ADR 0043), shown without a modal
session so the windows keep working, offers to show the new file in
Finder. It is offered once per crash (`.last-noticed` in the folder
holds the newest file already offered). Nothing is uploaded, ever.

### Checking it

Debug builds only, never compiled into a release:

- `WONG_CRASH_JOURNAL_DIR=<folder>` writes the journal there instead;
- `WONG_CRASH_JOURNAL_SELF_TEST=1` panics on the main thread, inside a
  run loop callback, six seconds after launch.

## Removing it

Delete `src/services/crash_journal.rs` and then the lines the compiler
points at:

- `services::crash_journal::install()` in `src/main.rs`;
- `pub mod crash_journal;` in `src/services/mod.rs`;
- `crash_notice::offer_after_crash` and the `showCrashLogs:` action in
  `src/app/app_delegate.rs`, and the Help menu item in
  `src/app/main_menu.rs`;
- `src/ui/dialogs/crash_notice.rs` (the next-launch note; moved out of
  the service on 2026-11-20 so the service no longer calls `ui`, see
  ADR 0030 "Later changes") and its `pub mod` line in
  `src/ui/dialogs/mod.rs`;
- every `crash_journal::note(…)` call (`grep -rn crash_journal src`);
- the `Text` keys `MenuShowCrashLogs` and `CrashNotice…` in
  `src/localization/` (three files);
- the privacy line in `README.md`, the layout line and this ADR's link.

`Dialog::titled` and `Dialog::show_floating` (ADR 0043's dialog) were
added with it but are general and may stay.

## Consequences

- A crash now leaves a readable file with what led up to it, on this Mac
  only. Decision 5 holds: nothing leaves the Mac.
- Hosts of standard windows' recent pages sit in `~/Library/Logs/wong/`
  until the files are pruned or deleted. That is less than the history
  database already keeps, and the files can be removed at any time.
- Each note costs a short format and a lock on the main thread; the
  places chosen are user actions and navigation events, not per-frame
  work.
