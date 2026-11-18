# 0048: A built-in password manager, phase 1

Date: 2026-11-19
Status: phase 1 built (project decision 80, answers 1A to 8A); the
findings of its independent security review (M1 to M5, L1 to L11) are
fixed, see "Security review". Phase 2
(generator, per-site auto-fill, weak and reused warnings, other CSV
imports, export) and phase 3 (TOTP, passkeys) are not built. Every phase
gets an independent security review before it is merged.

Decision 53a once closed passwords ("wong keeps no passwords"). Decision
80 reopens them on the owner's word, with the rules below. This record
holds the threat model, the trust boundaries, the data flow, the storage
format and the lock, fill and import rules of phase 1.

## Threat model

### What it protects against

- **Phishing by look-alike sites.** A login is offered only on the exact
  origin it was saved for: scheme, host and port. `paypa1.com`,
  `paypal.com.evil.example`, `xn--pypal-4ve.com` (Cyrillic `а`) and
  `paypal.com:8443` are all different origins and get nothing.
- **Hostile page scripts.** wong's form script runs in its own
  `WKContentWorld` (`wong-passwords`). The page shares the DOM with it but
  not its JavaScript objects: it cannot read the script's state, call its
  functions or post to its message channel, which is registered in that
  world only. Logins are never put where the page's world can read them,
  except into the fields the user asked to fill (where the page reads
  them anyway when it submits).
- **The origin a message claims.** The script never says which site it
  runs on. wong takes the origin only from `WKScriptMessage.frameInfo`
  (`securityOrigin`, `isMainFrame`), which WebKit fills in from the
  frame that really sent the message.
- **Hidden-field traps.** Nothing is filled when a page loads. Filling
  needs the user's choice (the field menu or ⌘\\), and then only fillable
  fields of the chosen form get values (see "Which fields are filled"); a
  trap stays empty.
- **A page steering the user's click.** The field menu opens only for the
  user's own click or ↓ on the field (trusted events), never for a focus a
  page script moves; a choice in the first 400 ms after the menu appears
  is ignored, and a dismissed menu stays closed for a moment. A choice
  fills only the request it was made for, in the tab on screen.
- **Plain http and embedded frames.** Nothing is saved from or filled into
  http pages. A frame whose origin differs from the top-level page's
  origin is ignored, so an advertiser's or attacker's iframe on a login
  page neither sees its logins nor reports a capture.
- **Someone else at an unlocked Mac.** Revealing, copying or filling a
  password asks for Touch ID or the Mac's password first
  (`LAContext`, device-owner authentication), then stays unlocked for the
  chosen time (15 minutes by default, or every time). Screen lock, sleep,
  screen saver, switching user and quitting lock it again at once.
- **A stolen disk or backup.** Passwords are stored by the macOS Keychain,
  which encrypts them with keys bound to the user's login password.

### What it does not protect against

- Malicious software running as the same user (key loggers, screen
  readers, a debugger attached to wong). No password manager can fully
  stop that. Software running as the user can also ask the Keychain for
  wong's items; macOS shows its own "allow access" prompt for programs
  other than wong.
- A compromised macOS, or WebKit itself turned against wong.
- The site leaking the password, or a site that is itself malicious on its
  own origin: it receives what it is given.
- A session the user leaves unlocked: the timeout limits the window, it
  does not close it.
- Which sites and user names are saved. Keychain attributes (wong's
  metadata, see "Storage") are not encrypted the way the secret is; other
  programs of the user can list them without a prompt, and may be able to
  change them. A change cannot redirect a password: the secret carries
  its own binding, and an item whose attributes disagree with it is never
  filled or shown (see "The items").
- Copies of a password that leave wong's control: the page's own memory
  after a fill, the pasteboard after Copy (this Mac only, marked
  concealed, cleared after 60 seconds or when wong quits), and the
  immutable `NSString` copies AppKit and WebKit
  make. wong overwrites its own buffers (`model::passwords::Secret`) when
  it drops them, but cannot reach those copies.

## Trust boundaries

```text
 page world (untrusted)        wong-passwords world (wong's script)     wong process (trusted)
 ───────────────────────       ─────────────────────────────────────    ─────────────────────────
 page scripts, DOM ─── DOM ───► detects forms, watches submits ──post──► frameInfo → origin
                                (never sees any login unless told      checks: model::passwords::frames
                                 to fill one field set)                 decides: save_offer, matching
                               ◄── callAsyncJavaScript(inFrame, ───────  lock gate (LocalAuthentication)
                                   inContentWorld) with one login        Keychain (Security.framework)
```

- The page world is untrusted. It can lie about everything in the DOM,
  fire synthetic events, and add or hide fields.
- The `wong-passwords` world is wong's code but runs inside the web
  content process, which a WebKit exploit would own. So everything it
  posts is treated as untrusted data: the body carries no origin, is
  size-limited and parsed strictly (`model::passwords::page_messages`),
  and the origin comes from `frameInfo` alone.
- The wong process holds the logins. The web content process gets one
  login, for one frame, after the user chose it and the lock let it
  through.

## Data flow

**Save.** The script sees a form submitted (the `submit` event), or a
click on a submit-like button while a password field has a value,
followed by a navigation, the password field emptied, hidden or removed,
or the address changing (pages that log in with `fetch` and redraw).
It posts `{kind: "capture", username, password, action}` to the
`wongPasswords` handler of its world. wong checks the frame
(`frames::frame_verdict`), drops the message in private windows (6A; the
script there is also told not to send captures), and asks
`save_offer::decide` what to offer. The bar shows; until it is answered,
dismissed, or the tab goes elsewhere (at most five minutes), the captured
password is held as a `Secret`, then dropped.

**Fill.** The script posts `{kind: "focus", field, open_menu, rect}`
when a username or password field gets the focus. A plain focus
(`open_menu: false`) only records the field and its frame for ⌘\\. The
menu is asked for (`open_menu: true`) only for the user's own click on
the field, that is a trusted `pointerdown` and `click` on that same field
within a second while `navigator.userActivation.isActive`, or a trusted
↓ in it. wong takes such a message only from a tab on screen, checks the
frame, lists matching logins (metadata only, no unlock needed) and shows
the field menu at that field (`model::passwords::field_menu`): each
request gets a generation, each item carries the generation and the
login's id, and a choice fills only when it is the current request's, in
a tab still on screen, at least 400 ms after the menu appeared; after a
dismissal the menu stays closed for that tab for 1.5 s. ⌘\\ shows the
same menu at the field focused last, or at the page's top. Choosing a
login asks the lock gate; once it lets the request through, wong reads
the password (checking its binding, see "The items") and calls
`wongPasswordsFill` in that frame and world only
(`callAsyncJavaScript:arguments:inFrame:inContentWorld:`, so the values
travel as arguments, never as script text). Before the call wong checks
that the web view's *current* address still has the matched origin and
that the login still matches the tab's place; the frame info it holds is
a snapshot of the field's report and cannot show whether that frame has
navigated since. The guard against that race is the script's live check
right before it sets anything: `location.origin` and `self.origin` (an
opaque or sandboxed document fails it) must be the expected origin, and
for a subframe the top frame's origin must be the expected top origin.
It then sets the fillable username and password fields of the chosen
form, fires `input` and `change`, and the secret is dropped. A fill in a
private window does not record the login's last use, which would
rewrite the Keychain item.

**Which fields are filled** (`isFillable` in the script): at least 4 by
4 points and not scaled down by a transform; no ancestor with `hidden`,
`inert`, `aria-hidden`, `display: none`, `visibility: hidden` or
`collapse`, a `clip-path`, a `clip`, or a `filter` of `opacity()` under
0.1 or `blur()` over 2 px; the opacities of the field and every ancestor
multiplied together at least 0.1; text and background not both
transparent; the field's middle inside the viewport on every side; and
the topmost element at that middle is the field or inside it, never
another element over it and never an ancestor. The username field is a
field with an `autocomplete` username or email hint *in the same form and
before* the password field, else the nearest fillable text field before
it; nothing else is guessed for a fill.

**Reveal and copy** happen in Settings > Passwords only, after the gate.
A revealed password shows in its row until Hide, 30 seconds, leaving the
pane, the lock, or closing the Settings window. Copy writes the
pasteboard for this Mac only (`NSPasteboardContentsCurrentHostOnly`, no
Universal Clipboard) with `org.nspasteboard.ConcealedType`, and clears it
after 60 seconds, or when wong quits, unless something else was copied
since.

Passwords never go into addresses, the history, the session, logs, the
crash journal's breadcrumbs (they say "password saved", never a host or
a name) or the pasteboard (other than Copy).

## Storage (decision 80, 1A)

### Can the item carry Touch ID itself? Tested first: no

A Keychain item can require user presence on every read
(`SecAccessControl` with `kSecAccessControlUserPresence`). On macOS this
needs the *data protection* keychain (`kSecUseDataProtectionKeychain`);
the file-based login keychain refuses an access-control attribute too.
Measured on 2026-11-19 with a probe binary, unique service names, no
prompt allowed (`kSecUseAuthenticationUIFail`):

| Signature | Data protection + user presence | Data protection, no flag | File keychain + flag | File keychain |
|---|---|---|---|---|
| ad hoc (linker) | `-34018` errSecMissingEntitlement | `-34018` | `-34018` | works |
| Apple Development, hardened runtime, `packaging/wong.entitlements` (what `scripts/bundle.sh` does today) | `-34018` | `-34018` | not tried | works |
| Apple Development + `keychain-access-groups` and `com.apple.application-identifier` (team KH4CW3E3GF) | killed at launch (`SIGKILL`) | killed | | |

The data protection keychain needs an application identifier and a
keychain access group in the signature. On macOS those are restricted
entitlements: the system kills a binary that claims them without an
embedded provisioning profile that grants them. This Mac has only an
iOS team profile (`iOS Team Provisioning Profile: *`), no macOS one.

**So phase 1 uses the fallback:** one generic-password item per login in
the user's login keychain, **without** an access-control flag, and every
read of a secret for reveal, copy or fill goes through wong's own lock
gate (LocalAuthentication, below). To move to item-level Touch ID later:
register the App ID `com.playerberry.wong` with Keychain Sharing in the
developer account, make macOS development and Developer ID provisioning
profiles, embed the profile in `scripts/bundle.sh`, add the two
entitlements, and switch `services::passwords::keychain` to the data
protection keychain with `kSecAccessControlUserPresence` (only that file
and the migration change; the store sits behind `LoginStore`).

### The items

| Attribute | Value |
|---|---|
| `kSecClass` | generic password |
| `kSecAttrService` | `com.playerberry.wong.passwords`; a debug build uses `com.playerberry.wong.passwords.dev.<executable name>` so it never touches a release build's items |
| `kSecAttrAccount` | the login's id: 32 lowercase hex digits from `SecRandomCopyBytes` |
| `kSecAttrLabel` | `wong: <host>` (what Keychain Access lists) |
| `kSecAttrDescription` | `wong web login` |
| `kSecAttrGeneric` | the metadata as compact JSON, for listing only (below) |
| `kSecValueData` | the password bound to its login, compact JSON (below); the authority |

The secret (`model::passwords::keychain_record::encode_secret`), format 2:

```json
{"version":2,"origin":"https://example.com","container":"",
 "all_containers":false,"subdomains":false,"username":"alice",
 "password":"…"}
```

The metadata in the generic attribute, format 2:

```json
{"v":2,"scheme":"https","host":"example.com","port":443,"username":"alice",
 "container":"","all_containers":false,"subdomains":false,
 "created":1795046400,"last_used":null}
```

The Keychain encrypts the secret; the attributes it does not, and another
program of the user may be able to change them without a prompt. So the
attributes serve only to list logins without reading any secret. Every
read of a password (fill, copy, reveal, edit, a comparison for the bar)
reads attributes and secret together and compares origin, container,
both switches and user name (`binding_matches`); on any difference the
store answers `Damaged`: nothing is filled or shown, a fixed sentence
without site or name goes to the crash journal and standard error, and
Settings marks the row damaged. The times are not bound (a last use is
not worth a secret write). Format 1, the first phase-1 build, kept the
bare password as the secret (`"v":1`); such an item is read as legacy and
rewritten in format 2, bound to its attributes, the first time its
password is read. Only test items were ever written in format 1.

`container` is the container id, empty for workspaces without one (the
shared store). Times are seconds since 1970. An item whose metadata does
not parse, has another version, is longer than 4 KiB or names a
non-https origin is listed as unreadable and left alone: never filled,
never overwritten, never deleted by wong (a damaged one can still be
deleted by the user in Settings). Every query names wong's
service, so wong never reads, lists or deletes anything else.

`LoginStore` (`model::passwords::store`) is the trait the rest of wong
uses: list metadata, add, update metadata, update the password, read the
password, delete. `MemoryStore` implements it for the model's and UI's
tests; `services::passwords::keychain::KeychainStore` is the real one.

## The lock (2A)

- **What asks:** the first reveal, copy or fill, an edit, deleting a
  login, and making the timeout longer (a shorter one, or every time,
  needs nothing). Listing logins (sites, user names) and saving a new or
  changed password from the bar do not ask: the first shows nothing
  secret, the second stores what the user just typed. Importing asks
  before it writes.
- **How:** `LAContext.evaluatePolicy(.deviceOwnerAuthentication)`: Touch
  ID, or the Mac's password when there is no Touch ID or it fails.
- **For how long:** 1, 5, 15 (default) or 60 minutes, or every time
  (Settings > Passwords). The time of the last unlock is kept in memory
  only, as a monotonic instant.
- **Locks at once on:** the screen locking (`com.apple.screenIsLocked`),
  the screen saver starting, the displays sleeping, the Mac going to
  sleep (`NSWorkspaceWillSleepNotification`), the user session being
  switched away (`NSWorkspaceSessionDidResignActiveNotification`), and
  quitting. The sleep lock is what bounds an unlock across sleep: Rust's
  `Instant`, which the timeout is measured with, reads an uptime clock on
  macOS that does not count time asleep, so without it 15 minutes would
  mean 15 *awake* minutes however long the Mac slept. The distributed
  notifications are registered to be delivered immediately, also while
  wong is in the background.
- **Races:** a lock while an authentication is on screen wins: the
  request that started it is refused even when the user then passes
  (`model::passwords::lock::LockGate` counts lock generations). While one
  authentication is on screen, other requests are refused, so a page
  cannot stack prompts.
- **Secrets in memory:** a password read from the Keychain lives in a
  `Secret` for one fill, one copy or one reveal and is overwritten when
  dropped.

## Detecting logins

The script (`ui/browser_window/assets/passwords.js`) is injected at
document start into every frame of normal, container and private windows'
tabs (private ones for filling only), in the `wong-passwords` world.

- A **password field** is an `input type=password`. A **username field**
  is, in order: an input with `autocomplete` `username` or `email`; the
  nearest text, email or tel input before the password field in the same
  form (or the document, for forms without a `<form>`); an input whose
  name or id says user, login, email or account. `autocomplete="new-password"`
  fields are treated as passwords too (sign-up forms); `one-time-code`
  fields never are.
- **Submits:** the `submit` event (capture phase, so a page's
  `stopPropagation` does not hide it); a click (or Enter) on a submit-like
  element (a submit button, a button, `role=button`, a link styled as
  one) while a visible password field has a value, confirmed within ten
  seconds by `pagehide`, the address changing, or the password field
  being emptied, hidden or removed.

Frames (`model::passwords::frames::frame_verdict`) are refused when their
scheme is not https (http, `about:`, `data:`, `blob:`, `file:`,
`wong:`, `webkit-extension:` and anything else), when they are a
subframe whose origin differs from the main frame's, or when the main
frame's origin is unknown.

## Save or update (decision 80, 5 and 6A)

`model::passwords::save_offer::decide`:

1. A private window: nothing (and nothing stored, not even "Never").
2. Not https, an empty password, a form posting to plain http: nothing.
3. The origin is on the container's "Never" list: nothing.
4. A login visible in this place (below) with the same origin and user
   name exists: the same password, nothing; a different one, **Update
   password?** for that login. Among several, the one saved in this very
   container wins over an all-containers one.
5. Otherwise **Save password for <host>?**

The bar has **Never** (remembers the origin for this container; listed
in Settings > Passwords with Remove) and **Save** / **Update**, and a
close button for "not now".

## Matching and filling (3A, 4A, 5A, 6A)

`model::passwords::matching::login_matches`:

- the page's origin is https;
- the login's origin is the page's origin exactly (scheme, host, port), or
  the login has **also subdomains** and the page's host ends with
  `.` + the login's host, on the same scheme and port. Decision 80/4A
  speaks of the "registrable host"; working that out needs the public
  suffix list, which 4A was chosen to avoid (4B would have embedded it).
  So the subdomain rule only ever goes **down** from the host the login was
  saved on, which is safe without the list: a login saved on
  `accounts.example.com` with the switch on fills `eu.accounts.example.com`,
  not `example.com`; to cover `example.com` and its subdomains, the login
  is saved on (or edited to) `example.com`. IP addresses and one-label
  hosts never match subdomains;
- hosts are compared in their ASCII (punycode) form: WebKit reports IDN
  hosts that way, and imports turn Unicode host names into punycode
  (`model::passwords::punycode`), so `bücher.example` saved and
  `xn--bcher-kva.example` visited are the same, and a look-alike is
  another host;
- the container: logins of the window's container plus all-container
  logins. The tab's place comes from the workspace model (the shown
  workspace's container) and is confirmed by the tab's data store being
  that container's store (the window's own store without a container);
  when it is any other store, the tab has no place and is neither filled
  nor saved from. There is no fallback to the shared store. A workspace without a container sees logins saved without one.
  **Private windows** (6A: fill after unlock) see logins saved without a
  container and all-container logins; they never see a container's own
  logins.

There is no automatic fill in phase 1. The two triggers are the field
menu and ⌘\\ (View > Fill Password, listed in Settings > Shortcuts).

## Settings > Passwords

In the Privacy & Security group: a search field, the list (site, user
name, container), and per login Reveal (Hide), Copy, Edit… (user name,
password, "All containers", "Also subdomains") and Delete… (asks). Below:
the lock timeout, the "Never" sites per container with Remove, and
Import from Bitwarden….

## Import from Bitwarden (8A, phase 1 part)

- Formats: Bitwarden's unencrypted JSON export and its CSV export, read
  by wong's own parsers (`model::passwords::import`; RFC 4180 CSV with
  quotes, doubled quotes, line breaks in fields, CRLF and a BOM).
- Encrypted exports (`"encrypted": true`, account or password protected)
  are recognised and refused with a sentence saying so.
- Limits: at most 100,000 entries (JSON items or CSV rows), else the
  file is refused with a sentence; user names follow the capture's rules
  (at most 512 bytes, no control characters) and others are skipped and
  counted; repeats are found with a hash set. Parsing runs on the main
  thread: the file is at most 20 MB and a vault of thousands of logins
  parses in well under a second.
- Mapping: each login item becomes one login per https URI (`match`
  "never" and "regular expression" URIs are skipped; a URI without a
  scheme is read as https). Non-login items, logins without an https URI
  and logins without a password are skipped and counted.
- Duplicates: the same origin and user name twice in the file is
  imported once; a login that already exists in the target with the same
  password is skipped as "already saved"; one with a different password is
  left unchanged and counted, never overwritten silently.
- Target: one container, or all containers.
- The gate asks before anything is written. The file is read once into
  memory and never copied; afterwards wong says plainly that the file holds
  the passwords unencrypted and offers to move it to the Trash.

## Extension points for phases 2 and 3

- Generator: `save_offer` already distinguishes sign-up fields
  (`new-password`); the script reports `autocomplete` hints and
  `maxlength`.
- Per-site auto-fill: `LoginMetadata` is versioned; a new field gets a
  default and a version bump.
- Other CSV imports: `import::csv` is format-neutral; a new mapping is one
  file next to `bitwarden.rs`.
- Export: goes through the same `LockGate`.
- Item-level Touch ID: see "Can the item carry Touch ID itself?".

## Not chosen

- Our own encrypted vault file (1B): more code to get right and keep
  right than the Keychain.
- Registrable-domain matching (4B): needs the public suffix list and fills
  sibling subdomains the user never saved on.
- `evaluateJavaScript` with the values written into the script text: one
  escaping mistake would turn a password into code; `callAsyncJavaScript`
  passes them as arguments (still with `inFrame` and `inContentWorld`).

## Testing without the owner's Touch ID or Keychain prompts

- Unit tests use `MemoryStore`, a fake clock and a fake authenticator.
- Debug builds only: the launch argument `--wong-test-authenticator`
  replaces LocalAuthentication with one that says yes and logs it, and
  debug builds turn off the Keychain's own prompts
  (`SecKeychainSetUserInteractionAllowed(false)`) so a refused item fails
  instead of asking. Both are `#[cfg(debug_assertions)]` and are not in
  the release binary that `scripts/bundle.sh` signs (checked with
  `strings`).
- Debug builds only: `--wong-test-trust-certificate=<SHA-256>` accepts
  exactly that server certificate, and only from `127.0.0.1` or
  `localhost` (`services::test_certificate`). wong has no certificate
  exception of its own (decision 57), and trusting a test certificate
  system-wide asks for the owner's password, so the local https test
  page is served with a self-signed certificate this switch names.
- The test binary gets a unique name, so its defaults, WebKit data and
  Keychain service (`….dev.<name>`) are its own; its HOME is a throwaway
  folder whose `Library/Keychains` points at the real one (without it,
  the Keychain cannot find the login keychain and macOS asks where it
  is).

## Found while building

- On the Turkish Q (PC) layout macOS moved ⌘\\ to ⌘, (Settings' key)
  through its automatic key-equivalent localization. Fill Password's
  item opts out (`main_menu`, `menu_shortcuts::keeps_its_keys`).
- Moving the focus into the password field after a fill reported a new
  focus and opened the field menu again; the script now ignores the
  focus its own fill causes.
- The field menu first opened on any focus, which let a page open it by
  script; since the security review (M1) only the user's own click or ↓
  opens it, and only when logins match, so a page without saved logins
  never shows it; ⌘\\ always answers, with a line saying why nothing can
  be filled when that is so.

## Security review

An independent review of phase 1 ("merge after fixes", no Critical or
High findings) asked for these changes, each its own commit:

| Finding | Fix |
|---|---|
| M1 a page could open the field menu and steal a click | menu only after a trusted click or ↓ on the field; 400 ms selection grace; 1.5 s pause after a dismissal (`field_menu`, `passwords.js`) |
| M2 a choice could fill another request | generations; item carries generation and id; only the current request in a tab on screen fills; messages from tabs off screen ignored |
| M3 hidden fields could pass the filter | `isFillable` rules above; username hint only in the same form before the password; the test page holds a trap of each kind |
| M4 private-window fills wrote to disk | `Place::records_use`: no last-use write in private windows |
| M5 attributes not protected | password bound to its login in the secret, checked on every read; damaged items never used; format 1 migrated |
| L1 Universal Clipboard | `NSPasteboardContentsCurrentHostOnly` |
| L2 copy outlived wong | cleared on quit when still ours |
| L3 lock notifications held back | distributed observers deliver immediately |
| L4 unknown store fell back to Shared | place from the workspace model, confirmed by the store; otherwise no fill, no save |
| L5 opaque documents | `self.origin` checked too |
| L6 a "check once more" on a snapshot | comments and this record say the script's live check is the guard |
| L7 import user names | capture limits; counted when skipped |
| L8 import scale | hash set for repeats; 100,000 entry cap with a message |
| L9 reveal outlived the window | hidden when the Settings window closes |
| L10 weakening without unlock | deleting and a longer timeout need the gate |
| L11 sleep and the clock | the lock section says how the uptime clock and the sleep lock relate |

Found while checking the fixes in the app: NSMenu delivers an item's
action only after its selection flash (about 0.4 s after an
accessibility press 130 ms into the menu's life), so the time of the
action could not tell a hasty choice. The login items are therefore
disabled until the grace has passed (a timer in the common run loop
modes enables them), and the generation-and-time check stays as the
second line. Also, a menu popped up "in" the tab's web view went through
its context-menu hook, which crashed on the nil event of a menu opened
by code; the menu now opens through the web view's superview, and the
hook leaves menus without an event alone.
