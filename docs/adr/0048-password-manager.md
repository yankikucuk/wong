# 0048: A built-in password manager, phases 1 and 2

Date: 2026-11-19
Status: phase 1 built (project decision 80, answers 1A to 8A); the
findings of its independent security review (M1 to M5, L1 to L11) are
fixed, see "Security review". Phase 2 (generator, per-site auto-fill,
weak and reused warnings, Chrome, Firefox and Safari CSV imports, export;
decision 81) is built and merged; the findings of its own independent
security review (H1, M1 to M3, L1 to L7) are fixed, see "Security review
(phase 2)". Phase 3 (verification codes, and
what wong says about passkeys; decisions 82 and 83) is
[ADR 0049](0049-verification-codes-and-passkeys.md).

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

Phase 1 has no automatic fill. Its two triggers are the field menu and
⌘\\ (Edit > Fill Password, listed in Settings > Shortcuts). On layouts
where `\` needs Option (Turkish Q, for example), the shortcut is pressed
as ⌘⌥ plus the key that types `\`. Phase 2 adds an opt-in auto-fill per
login under its own rules (see "Phase 2").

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
  item opts out (`main_menu`, `menu_shortcuts::keeps_its_keys`). On
  layouts where `\` is typed with Option (Turkish Q), the shortcut is
  pressed as ⌘⌥ plus the key that types `\` (confirmed by the owner,
  2026-11-19).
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

## Phase 2

Built on decision 81 (b): the generator (7A), per-site auto-fill (3A,
opt-in), weak and reused warnings (local only), the Chrome, Firefox and
Safari CSV imports and the CSV export (8A). Every phase 1 guarantee above
holds unchanged: the isolated content world with the origin from
`frameInfo` only, the script's live origin check (`location.origin` and
`self.origin`), the field menu only after a trusted click or ↓ with the
400 ms grace, the hardened visibility rules, no write from private
windows, the secret as the authority, fail-closed places and the
current-host concealed pasteboard. Private windows keep the phase 1 scope
(decision 81 a).

### Format 3: the auto-fill switch is bound

Logins gain `auto_fill` (default off). It is written into the generic
attribute **and** into the secret, and `binding_matches` compares it like
the other switches, so another program that turns it on in the
attributes makes the item damaged instead of filling it on page load.
Format 2 items (phase 1) read as "off" in both parts and are written in
format 3 the next time wong changes them; a format 3 attribute without
the field, or a format 2 one with it, is unreadable. An older wong build
lists format 3 items as unreadable (it does not know the version), so
going back to a phase 1 build after phase 2 wrote an item hides that
item until phase 2 is installed again.

### The generator (7A)

`model::passwords::generator`, `model::passwords::password_rules`.

- **Default:** 24 letters and digits in four readable groups of six,
  joined by dashes, 27 characters in all (`maqPo2-surZe3-jukCi4-fehSe2`).
  A group is consonant, vowel, consonant, Capital, vowel, digit. No `l`,
  `y`, `0`, `1` or capital vowels, so nothing reads as something else.
  "24 characters in four groups" is read as 24 characters of content;
  the dashes come on top.
- **Randomness:** every position is drawn with `uniform_index`: 32 bits
  from `SecRandomCopyBytes` (`services::passwords::random`), values at
  or above the largest multiple of the set's size thrown away, the
  remainder taken. No modulo bias; a chi-square test over 62,000 draws
  checks the distribution.
- **Entropy, computed, not guessed** (`Recipe::entropy_bits`). For the
  readable groups, the sum of log2 of each position's choices: per group
  19 · 5 · 19 · 19 · 5 · 8 = 1,371,800, so **81.6 bits** for the default.
  For a random run (groups off), the passwords holding every required
  class are counted exactly by inclusion and exclusion: 24 characters of
  62 with lower, upper and digit required is 142.9 bits. A
  `max-consecutive` rule removes a few more, which is not subtracted (a
  fraction of a bit with two or more allowed).
- **Settings** (Settings > Passwords > Password Generator): length 12 to
  64 in steps of four, readable groups on or off, symbols on or off
  (`!#$%&*+.:=?@_~`; with groups, every second group ends in a symbol
  instead of a digit). An example with its strength is shown. Generating
  needs no unlock: it shows nothing saved.
- **Site rules.** The new-password field reports its `maxlength`,
  `minlength`, `pattern` and `passwordrules`. `password_rules::parse`
  reads Apple's attribute (`required`, `allowed`, `max-consecutive`,
  `minlength`, `maxlength`; classes `upper`, `lower`, `digit`,
  `special`, `ascii-printable`, `unicode`, `[custom]`); unknown parts are
  left out, never guessed. `parse_pattern` reads one character class
  with a count (`[A-Za-z0-9]{8,16}`, `\d{6}`, `.{12,}`); a pattern it
  cannot read is checked by the script against the real `RegExp` before
  anything is filled, and a refused password is not filled (a dialog
  says so). `generator::plan` keeps the readable groups when the site
  allows everything they hold, every required set is sure to be met and
  they still reach 80 bits (`STRONG_BITS`; security review L2: with
  `maxlength=16` they would carry about 47, random letters and digits
  95); otherwise it draws a random run from the user's classes that the site
  allows, adding each set the site requires. Every length read from
  `passwordrules` or a pattern is cut to 128 (`LENGTH_LIMIT`), and
  without any maximum the longer of the minimum and the user's length
  (with the dashes of readable groups) is the maximum, so a hostile `minlength: 999999999999999999` can neither
  overflow an allocation (which would abort wong inside an Objective-C
  callback) nor make the generator draw for minutes (security review
  M2).
- **Fallback.** Rules that cannot be met together (a required set the
  length cannot hold, a single allowed character with `max-consecutive:
  1`, no draw in 1,000 passing) are left out, keeping only the field's
  own length limits; the menu says "The site's password rules could not
  all be met: check that it accepts this one". Whenever the password
  has less than 80 bits (a short `maxlength`, or a short length chosen in
  Settings), the menu says "A weaker password: N characters, under 80
  bits". The readable groups are used only from 24 characters, where
  they reach 80 bits; shorter lengths get random letters and digits. A minimum above the
  maximum offers nothing and says so.
- **Offer.** The field menu of a new-password field (`autocomplete=
  "new-password"`; else all password fields of the form but those marked
  `current-password`; else both of a pair, or all but the first of
  three; a single one only in a form whose id, name, action or button
  says it signs up) shows **Use Strong Password** with the password and
  its bits under it, then **Generate Another**, under the same rules as
  a login: trusted click or ↓, generations, the 400 ms grace (the items
  are disabled until it passes), tab on screen. Generate Another makes a
  new request and shows the menu again.
- **Fill.** `wongPasswordsFillGenerated` fills the field and the form's
  other new-password fields (the confirmation), fillable ones only,
  after the same live origin check as any fill.
- **Pending offer.** Outside private windows the filled password is kept
  for its tab (30 minutes at most: a timer drops and wipes it then, also
  when the form is never sent). When the form is sent, the capture
  with the same origin and password is marked `generated`, and the normal
  save or update bar shows, even on a site answered "Never" (the user
  asked for a new password there; without the bar it would be lost).
  Nothing is saved without the bar. In a private window the menu says
  "Private window: this password will not be saved", and nothing is
  kept.

### Per-site auto-fill (3A, opt-in)

The switch: **Auto-fill on this site** in the save bar (for a new login,
off each time) and **Auto-fill** in Settings > Passwords > Edit… (behind
the lock, like every edit). Rows show "auto-fill".

`model::passwords::auto_fill::decide` is the whole rule, pure and tested
as a table. A login is filled without a click only when, in this order:

1. the window is not private and the tab has a known place;
2. the report comes from the **main frame** (`WKFrameInfo.isMainFrame`),
   whose https origin is the address the tab shows (a subframe never
   auto-fills, not even a same-origin one; the script in a subframe does
   not even report);
3. the tab is on screen;
4. it is the **first try since the page committed** (one per navigation,
   whatever came of it; same-document navigations do not count again);
5. the tab is **not tainted** (`NavigationTrail::tainted`, fed by
   `WKNavigationAction.sourceFrame`, `didStartProvisionalNavigation`,
   `didReceiveServerRedirectForProvisionalNavigation` and
   `didCommitNavigation`). The taint is sticky per tab (security review
   M1): a navigation that a page of another origin started (a link, a
   form, a script, a meta refresh) or that a server redirect carried
   across origins taints the tab, and every later navigation the page on
   screen starts, a reload (the toolbar's too) and back or forward keep
   it. So a reflected script that reloads its page, or a landing page
   that sends the tab on to the login page, gains nothing. Only wong's
   own load clears it (the address field, a bookmark, a restored tab, the
   home page: `load_on_wongs_behalf`), when no redirect on its way crossed
   origins. The starter is a tri-state, `Unknown | Own | Page(origin)`
   (security review M3): without a source frame with a real origin it is
   `Unknown`, which taints; a tab wong has seen no navigation of, and a
   tab a page opened (a pop-up, a link opened in a new tab), start
   tainted, which is stricter than inheriting the opener's verdict. wong
   cannot tell a page's script from the user's click on that page, so it
   does not try. WebKit names the page on screen as the source frame of
   wong's own loads too (measured: a typed address had `sourceFrame`
   set); wong therefore notes those loads (`password_fill::note_own_load`)
   and treats them as its own;
6. the login form posts to this **same origin** (or has no action); an
   action that is not an address (`javascript:`) counts as elsewhere;
7. **exactly one** login matches the page (`matching::login_matches`,
   with the container rules); with two or more nothing is filled, even
   if only one of them is opted in;
8. that login was saved on **exactly** this origin: "also subdomains"
   widens the field menu only, never auto-fill, so a sibling subdomain
   someone else controls (after a subdomain takeover) cannot reload
   itself and receive the parent's login (security review H1);
9. that login has auto-fill on;
10. the manager is **unlocked now** (`LockGate::if_unlocked`). It never
   asks: a page load must not put a Touch ID prompt on screen.

The script (`wongPasswordsAutoFill`) then checks again, live: main
frame, `location.origin` and `self.origin`, the form still posting to
this origin, and the fields still empty (or the user name already the
same), so nothing the user typed is overwritten; it fills visible fields
only (`isFillable`). After the fill it watches the form: if its `action`
changes to another origin, or it is sent with a submit button whose
`formaction` is elsewhere, the password is taken back out of the field
before the form's data is collected (the `submit` event comes first).
This guard covers markup without script only: an injected form or
button pointing elsewhere. A script of the page's own origin reads the
field, or sends it with `fetch`, whatever the guard does; that is the
accepted residual risk of opt-in auto-fill (below). The script reads a
form's `action`, `elements` and attributes through getters taken from
`HTMLFormElement.prototype` and `Element.prototype` at injection, never
through the form itself, so markup cannot clobber them (an
`<input name="action">` would otherwise make `form.action` that input;
security review L3). A private window's fill writes no last use (M4).

What auto-fill cannot protect against, by design of the opt-in: a script
of the site's own origin (an XSS on that site) reads a password filled
into a visible field without a click. This is why it is off by default
and per login.

### Weak and reused passwords (local only)

`model::passwords::strength`, `PasswordManager::check_security`.

- **When:** Settings > Passwords > Security > **Check Passwords**, after
  the lock gate. Every password is read once, judged, hashed and wiped.
- **Weak:** fewer than 8 characters; or on the common list (compared in
  lower case, also in "leet" spelling and with digits and symbols around
  a core of four letters or more: `P@ssw0rd`, `Password123!`); or less
  than 50 bits by a simple estimate (each character adds log2 of the
  pool its classes span, a repeat or a run like `abc` adds one bit).
- **The list:** `src/model/passwords/common-passwords.txt`, the first
  3,000 distinct entries, lower-cased, of
  `Passwords/Common-Credentials/xato-net-10-million-passwords-10000.txt`
  in SecLists (github.com/danielmiessler/SecLists, MIT licence, commit
  0247dfd46495df842868b2ab6a2cce0c75709215; the data is Mark Burnett's
  ten-million-password set, which he released to the public domain).
  One entry was left out under the repository's vocabulary rule. 22 KB.
- **Reused:** HMAC-SHA-256 (CommonCrypto's `CCHmac`) of each password
  under a 32-byte key from `SecRandomCopyBytes` made for this one check
  and wiped when it ends; logins with equal values share a password.
  Only login ids and reasons are kept (`SecurityReport`), never a
  password or a hash. The lower-case and "leet" copies made for the
  list comparison are wiped right after it, and the estimate reads the
  password in place (security review L4).
- **Kept:** in memory only, and shown only while the manager is
  unlocked (`report_still_valid`; security review L5: it never outlives
  the unlock it was made in); dropped when it locks, the unlock runs
  out, or any login changes. With "every time" there is no unlock window,
  so it lasts a minute from the authentication that made it. Nothing is
  written.
- **Shown:** counts ("1 weak · 2 reused · 4 checked"), a switch **Show
  only weak and reused** that filters the list, and "weak" and "reused"
  on each row.
- **No breach check over the network.** Asking a service such as Have I
  Been Pwned, even with k-anonymity, tells it when and how often this
  Mac checks passwords and which hash prefixes it holds; decision 5
  (nothing leaves the Mac unless the user asks) and the threat model
  ("never sent to any server") rule it out. A bundled list catches the
  passwords attackers try first without any request.

### Imports: Chrome, Firefox, Safari (8A)

`model::passwords::import::csv_exports` tells a CSV export by its header
(names compared without case, any order, unknown columns ignored):
Bitwarden (`type`, `login_uri`, `login_username`, `login_password`),
Firefox (`url`, `username`, `password`, `httpRealm`,
`formActionOrigin`), Safari and the Passwords app (`Title`, `URL`,
`Username`, `Password`), Chrome and other Chromium browsers (`name`,
`url`, `username`, `password`). Every format goes through
`ParsedImport::add_login`: the same entry limit, user-name limits,
https-only mapping, repeat detection, plan (never overwriting), container
choice, unlock before writing, and the "delete the file" warning.
Firefox rows with an `httpRealm` are HTTP authentication logins, counted
as not logins. The menu item is now **Import Passwords…**.

### Export (8A)

1. **Export Passwords…** warns first that the file is not encrypted,
   holds every password in plain text, should be kept out of synced
   folders, imported and deleted (until then Spotlight may index its
   contents; security review L7), and not opened in a spreadsheet. When
   a user name starts with `=`, `+`, `-`, `@`, a tab or a carriage return
   (it would run as a formula there), the warning says so in a line of
   its own (security review L6).
2. A save panel starting in Downloads (not Documents or the Desktop,
   which iCloud may sync), named `wong-passwords.csv`.
3. A **fresh unlock** (`LockGate::with_fresh_access`): asked every time,
   even inside the unlock window; refused while another prompt is on
   screen; a lock during the prompt refuses it.
4. Bitwarden's CSV columns (`folder,favorite,type,name,notes,fields,
   reprompt,login_uri,login_username,login_password,login_totp`), every
   field quoted, CRLF rows, passwords and user names unchanged (so they
   read back exactly); the `name` column, which wong makes up from the
   site, gets a leading `'` when it would start like a formula
   (`model::passwords::export`); a test reads an export back through the
   importer and gets every site, name and password (commas, quotes, line
   breaks, non-ASCII). Damaged and unreadable items are left out and
   counted. wong's own switches (container, all containers, subdomains,
   auto-fill) have no column and are not kept.
5. `services::passwords::export_file::write_private`: a file the user
   agreed to replace is removed first; the new one is created with
   `O_CREAT | O_EXCL` and mode 0600 (no symbolic link followed), synced,
   and excluded from backups (`NSURLIsExcludedFromBackupKey`). The text
   is made in one buffer sized for the worst case, so it never grows and
   leaves no copies behind (security review L4), and is wiped from
   memory when dropped. Nothing of it is logged; the crash
   journal says "passwords exported".

### Testing (phase 2)

Unit tests cover the generator (shape, settings, unbiased draws,
rejection, entropy, every site-rule case, the fallback), the
`passwordrules` and pattern parsers, the auto-fill table (every rule,
both ways), the weak and reused checks, each importer with fake
fixtures (quotes, line breaks, BOM, extra and reordered columns, HTTP
authentication rows), the export round trip, the private file (0600,
replaced permissions, no symbolic link followed, backup exclusion), the
fresh and the prompt-less lock, format 3 and its migration, and the page
messages. The Keychain round trip (ignored by default) also proves that
turning auto-fill on in the attributes damages the item.

Debug builds only, besides the phase 1 switches:
`--wong-test-panel-answer=<file>` answers Settings > Passwords' open and
save panels with the path written in that file (the system's panels draw
in a process of their own that input posted to wong cannot reach), and
the reasons auto-fill skipped a page are written to standard error
(reasons only, never a site, a name or a password). In every build, an
argument starting with `-` is never opened as an address
(`model::launch_arguments`; a Cocoa `-Name value` switch takes its value
with it), so neither a test switch nor `-AppleLanguages '(en)'` can
become a search sent to the search engine (security review L1; a debug
build did that once during the phase 2 GUI check).

### Not chosen (phase 2)

- Breach checks over the network (see above).
- Auto-fill into subframes, even same-origin ones: the main frame only.
- Auto-fill after a navigation another page started: wong cannot tell a
  script from a click there.
- Storing the auto-fill choice outside the item (defaults): another
  program could turn it on without breaking any binding.

### Security review (phase 2)

An independent review of phase 2 ("merge after fixes") asked for these
changes, each its own commit:

| Finding | Fix |
|---|---|
| H1 auto-fill honoured "also subdomains", so a sibling subdomain someone else controls could reload itself and receive the parent's login | auto-fill only on the exact origin the login was saved on (`Skip::NotExactOrigin`); subdomains stay for fills the user chooses |
| M1 rule 5 looked at the last hop only (a reflected script reloading its page, a landing page sending the tab on) | a sticky taint per tab: another origin's navigation or a cross-origin redirect sets it, the page's later navigations, reloads and back or forward keep it, only wong's own load clears it; fresh tabs start tainted |
| M2 hostile lengths in `passwordrules` and patterns overflowed an allocation or froze the generator | every such length cut to 128; an unbounded maximum is the longer of the minimum and the user's length |
| M3 loads a page asked for were marked as wong's own | only `load_on_wongs_behalf` notes a load (30 s, used only by an allowed navigation); the starter is `Unknown | Own | Page(origin)` and `Unknown` taints |
| L1 test switches became addresses in release builds | in every build an argument starting with `-` is a switch (`model::launch_arguments`), a Cocoa `-Name value` switch takes its value |
| L2 readable groups lost entropy under `maxlength` | groups only while they reach 80 bits, otherwise random letters and digits; any password under 80 bits is noted |
| L3 the form-action guard read clobberable properties | getters from `HTMLFormElement.prototype` and `Element.prototype` taken at injection; the ADR says the guard covers scriptless markup only |
| L4 password copies were not wiped | the weak check wipes its copies and reads in place; the export is built in one buffer that never grows |
| L5 the weak and reused report outlived the unlock | shown only while unlocked (a minute with "every time") |
| L6 formula injection in the export | the made-up `name` column is neutralised; a warning line when a user name starts like a formula; passwords and user names stay raw |
| L7 Spotlight could index the export | the warning says so |
| Info: the debug panel answer logged its path | it no longer does |
| Info: a pending generated password waited for the next capture | a timer drops it after its 30 minutes |

Checked in the app after the fixes (2026-11-19): auto-fill on the exact
origin; a link from another site, then a reload: both skipped; the same
address typed: filled; a `target=_blank` link and Open Link in New Tab
from another site: skipped (the new tab's starter was unknown); a form
posting elsewhere with an `<input name="action">` clobber: skipped; a
hostile `passwordrules` and pattern page: no crash, no hang, a 128-
character password, refused by the field's own pattern with the dialog;
a copy of the bundled release binary started with `-AppleLanguages
'(en)'`: one empty New Tab, no search. A subdomain refused could be shown
by the model's tests only: the test certificate is accepted for
`127.0.0.1` and `localhost`, which have no subdomains.

## Later changes (2026-11-20)

- The Edit… dialog's rows now read "Containers: Offer in every
  container and private windows" and "Subdomains: Also offer on sites
  under {host}"; "All containers" remains the tag in the list.
- Hardening after the 2026-11-20 audit, no change in what the user sees:
  - `passwords.js` reads ancestors through prototype getters captured at
    load, so a form control named `hidden`, `inert` or `getAttribute`
    cannot change the visibility walk; the scale check has its own
    `MINIMUM_SCALE`.
  - Wiping covers spare capacity (`secret::wipe_vec`, used by
    `wipe_string` and `Secret`'s drop), the lowercase copy of the
    strength check, every refused CSV import (fields grow through
    `push_wiping`, which wipes the buffer it leaves) and refused otpauth
    links.
  - A form action's scheme is read as browsers read it (C0 controls,
    tab and newline removed), origins accept only valid IPv6 literals,
    and stored numbers are read from ASCII digits only.
