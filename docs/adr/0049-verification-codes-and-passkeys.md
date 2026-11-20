# 0049: Two-step verification codes, and what wong says about passkeys

Date: 2026-11-19
Status: built (project decision 82, answers 1C 2A 3B 4C 5C 6B 7A 8A, with
decisions 83 and 84). Its independent security review found no Critical
or High issue; M1 (decision 84), L1 to L8 and the orphan-code note are
fixed (see "Security review").
Phase 3 of the password manager whose threat model, storage, lock and
fill rules are [ADR 0048](0048-password-manager.md). Every guarantee of
ADR 0048 holds unchanged; this record says what phase 3 adds and how it
keeps them.

## Context

A site that asks for a second step usually takes a time-based code
(TOTP, RFC 6238) from an authenticator app. Keeping the code beside its
password makes signing in one step shorter, and is what Bitwarden,
1Password and Apple's Passwords app offer. It also weakens two-step
verification: whoever unlocks wong gets both factors ("1.5-factor"). The
decision page put that trade-off to the owner; decision 82 answered with
a separate code lock (4C), and decision 83 settled the one exception.

Passkeys (WebAuthn) are a separate question: WebKit answers them itself,
in the app's process, only for an app that holds Apple's web-browser
public-key-credential entitlement (WebKit's
`WebAuthenticatorCoordinatorProxy`; webkit.org bugs 220559 and 237380).
wong does not hold it yet.

## Decision

### What is supported (8A)

TOTP with HMAC-SHA-1, SHA-256 or SHA-512, 6 to 8 digits, any period from
1 to 300 seconds, and Steam Guard codes (five characters of
`23456789BCDFGHJKMNPQRTVWXY`, SHA-1, 30 seconds). Counter-based codes
(HOTP) are not supported. A key must have at least 80 bits; under 128
wong warns before saving (RFC 4226 asks for 128, but issuers still hand
out 80-bit secrets). Anything outside that is refused and counted, never
guessed (`model::passwords::codes`).

### The engine

`codes::totp`, written from RFC 4226 (dynamic truncation) and RFC 6238
(time steps). The time step is `floor(t / period)` of the **wall clock**:
a code is valid for the server's idea of the time, so a monotonic clock
would be wrong here (the lock still uses one, ADR 0048). The countdown is
`period - t mod period`. The HMAC is the system's: CommonCrypto's
`CCHmac` through FFI (`services::passwords::hmac`), which the weak and
reused check already used for SHA-256; no crate was added. Tests: the RFC
6238 Appendix B vectors for all three hashes, RFC 4226 Appendix D through
a period of one second, RFC 2202 and RFC 4231 HMAC vectors, and the
public Steam vector of Bitwarden's open source SDK (checked independently
with Python's `hmac`; the SDK's code, which is GPL, was read for facts
only and not copied).

### Parsing

`codes::uri::parse` takes `otpauth://totp/Issuer:account?secret=…&issuer=…&algorithm=…&digits=…&period=…`
(scheme, type, parameter and algorithm names in any case; label and
values percent-decoded, `+` a space in values), `steam://SECRET`, a bare
Base32 secret (SHA-1, 6 digits, 30 seconds), and so Bitwarden's
`login.totp`, which is any of them. Base32 (`codes::base32`, RFC 4648)
accepts either case, spaces and dashes between groups and trailing `=`;
any other character, padding inside, an impossible length or non-zero
left-over bits is refused, because a mistyped secret makes wrong codes
the user would discover only at the next sign-in. Refused: `hotp`, other
algorithms, digits or periods out of range, a missing or short secret, a
parameter given twice (which would count?), names with control
characters or longer than 256 characters, more than 32 parameters, input
over 4 KiB.

**Google Authenticator** exports `otpauth-migration://offline?data=…`,
Base64 of a protobuf message whose schema Google does not publish (the
community's `otpauth-migration.proto`). `codes::migration` reads it with
a small protobuf reader of its own: every length is checked against what
is left, varints stop at ten bytes (the tenth may carry one bit), groups
and unknown wire types are refused, field number 0 is refused, a known
field with the wrong wire type refuses the payload, unknown fields are
stepped over, nesting goes one level deep only, the URI is at most
16 KiB and a payload at most 100 entries. A broken message is refused
whole; an entry wong does not support (HOTP, MD5, an unknown type or
digit count, a short secret, a field given twice, a name that is not
clean UTF-8) is skipped and counted. Google's export has no period: 30
seconds. Tests include every truncation and single-byte change of a
valid payload and two thousand pseudo-random inputs.

### Storage (3B)

One generic-password item per code, in the **same Keychain service** as
the logins (so a debug build's `com.playerberry.wong.passwords.dev.<exe>`
covers codes too), account `code.<login id>`: a login has at most one
code, found without listing anything else. The login listing skips code
items; the code listing reads only them. A phase 1 or 2 build reads a
code item's account as no login id and lists it as unreadable (left
alone), so going back to an older build shows "N items could not be
read" until phase 3 is installed again.

The secret (`codes::record::encode_secret`) is the authority:

```json
{"version":1,"login_id":"…","origin":"https://example.com","container":"",
 "issuer":"Example","label":"alice@example.com","algorithm":"SHA1",
 "digits":6,"period":30,"kind":"totp","secret":"BASE32…"}
```

The generic attribute repeats what Settings lists without reading any
secret: `{v, login_id, issuer, label, algorithm, digits, period, kind,
created}` (the login id must be the account's). Every read (fill, copy,
the copy after a fill, export) first checks the **login's** own binding
(`LoginStore::verify_binding`: its attributes against its secret, ADR
0048 M5), then the **code's**: the secret's login id, origin and container
must be the login's as listed, and its issuer, account and parameters the
code item's attributes (`codes::record::binding_holds`). Any difference is
`Damaged`: never used, a fixed sentence (no site or name) to the crash
journal and standard error, and "code damaged" in Settings. So another
program that changes an attribute cannot move a code to another site,
container or login, nor change how it is computed. Only the creation
time is not bound.

Deleting a login deletes its code first; if the code cannot be deleted,
the login stays too, so no code is left without its login. A code can be
deleted alone (Settings, after the gate). Private windows never write:
adding a code is not offered there.

**Orphan codes.** A code item whose login no longer exists (removed by an
older build, by another program, or left by a failed delete) is never
used: every read needs the login. Settings > Passwords > Verification
codes says how many there are, with **Remove**, which asks, then the lock
gate, then deletes only those items (`codes::record::orphans`, worked out
again after the unlock). wong does not remove them on its own: it never
deletes items it did not just write (ADR 0048), and an orphan may be the
half of a login that a restore or a newer build will bring back.

### The lock (4C) and the exception (decision 83)

Settings > Passwords > Verification codes: **Ask every time** (the
default) or **Same as passwords**. The rule is `codes::access`, pure and
tested:

| Read | Ask every time | Same as passwords |
|---|---|---|
| fill (code menu, ⌘\\) | fresh authentication (`with_fresh_access`), even while unlocked | the passwords' gate |
| copy (Settings) | fresh | the passwords' gate |
| shown in the menu before a choice | never shown (countdown only) | only while unlocked, never a prompt |
| export | covered by the export's own fresh authentication | same |
| copy right after a password fill | covered by the fill's own prompt (`FillGrant`); after a fill through an open unlock window, one fresh authentication for the code (decision 84) | covered by that fill (`FillGrant`) |

A fresh authentication for a code also unlocks passwords for their
timeout, as any authentication does. Weakening the code lock (to "same
as passwords") asks for a fresh authentication; making it stricter needs
nothing. Turning the copy after a password fill back on (off to on) asks
for a fresh authentication too, since it then puts codes on the
pasteboard without a prompt (`enabling_copy_needs_authentication`;
security review L6); turning it off needs nothing.

**Decisions 83 and 84, the copy after a fill.** At most one
authentication per fill, and the code never reaches the pasteboard
without an authentication from that same fill (decision 84, answering
security review M1). The gate says how a fill went through
(`LockGate::with_access_noting_prompt`: `Prompted` or `OpenWindow`), and
`codes::access::copy_authority` decides, tested for all four cases:

| the password fill | ask every time | same as passwords |
|---|---|---|
| prompted and passed | `FillGrant`: no further prompt | `FillGrant` |
| went through an open unlock window | no grant: one fresh authentication for the code, then the copy | `FillGrant` (the copy follows the password lock) |

When that fresh authentication is cancelled or fails, the password stays
filled, only the copy is skipped, and the page bar says **Code not
copied** (a note, not an error). Auto-fill, private windows and the
switch off still never copy. Under decision 83 alone a fill through an
open window also copied without a prompt, so an unlocked wong handed out
both factors to whoever sat at it; decision 84 closes that.

The grant itself: only
`PasswordManager::with_password_for_fill` issues one, after its gate let
that fill through; it names the login and the fill operation; it is not
`Clone` and is moved into the fill's completion block (taken out of a
`Cell` the first time WebKit calls it), so it is used once; it is
refused for another login, once a newer fill was let through, and after
10 seconds (`GRANT_LIFETIME`; a clock that went backwards refuses too).
It reads only that login's code, only to put it on the pasteboard. It
opens no window: it unlocks nothing, is not stored, and nothing else
accepts it.

### Delivery (5C)

**Code fields** (`isCodeField` in `passwords.js`):

1. `autocomplete="one-time-code"` on a text, tel, number or (so marked)
   password field; or
2. a bounded guess: a text, tel or number field with no other
   `autocomplete` purpose, `maxlength` unset or from 5 to 10 (one whole
   code, not one of six one-digit boxes), whose name or id, split into
   words (`loginOTP` and `login-otp` both read `login_otp`), contains
   `otp`, `totp`, `mfa`, `2fa`, `one_time_code|password|pin`,
   `verification_code`, `auth_code`, `authentication_code`,
   `security_code`, `two_factor` or `dogrulama(_kodu)`, and whose form has
   no visible password field (that is a login form, whose text field is a
   user name).

Nothing else is guessed: split boxes, a field named only `code` or
`token`, and fields labelled some other way get no code menu. A code
field is never taken for a user name field by a password fill.

**The code menu** opens under exactly the password menu's rules: the
user's own trusted click or ↓ on the field, or ⌘\\ (Edit > Fill
Password) when the field focused last is a code field; a generation per
request; items disabled for the 400 ms grace; the tab on screen; the
frame's origin from `WKFrameInfo` only (https, same origin as the top
page); the container rules of `matching` (exact origin, or "also
subdomains"). It lists the matching logins that have a code ("Verification
code for alice", the site and the seconds left, counting down once a
second while the menu is open; under "same as passwords" while unlocked
the code itself), then "Add Code for …" for matching logins without one
(not in private windows). Choosing a code asks the code lock, then calls
`wongPasswordsFillCode(expectedOrigin, expectedTop, code)` in that frame
and the `wong-passwords` world with the code as an argument; the script
checks `location.origin`, `self.origin` and the top origin live, that the
field is still a fillable code field, and that the code fits its
`maxlength`. A code fill writes nothing (no last use).

**The copy after a password fill**: when a fill the user chose succeeds
(the script answered "filled") and the login has a code, the code goes to
the pasteboard as passwords do (this Mac only, `ConcealedType` and
`TransientType`, cleared after 60 seconds or when wong quits, unless
something else was copied since), and the page bar says **Code copied**
for five seconds. On by default; Settings switches it off. Never in a
private window (nothing is written there; the pasteboard is kept out too,
to stay on the safe side), and never on auto-fill after a page load,
which is not a user action (`codes::access::auto_copy`, tested as a
table; the auto-fill path has no grant at all).

**Settings** has **Copy Code** per code (under the code lock).

### Adding codes (6B, 7A)

From **Add Code…** on a login in Settings (**Replace…** when it has one)
or **Add Code for …** in a code field's menu (`ui::verification_codes`).
Sources: the setup key or `otpauth://` link typed into the dialog; a QR
image file (`NSOpenPanel`); a QR image on the pasteboard; the QR code in
the current tab, a snapshot of wong's own web view
(`takeSnapshotWithConfiguration`; from Settings the tab on screen in the
front standard window, never a private one). The snapshot is taken at
one pixel per point (`snapshotWidth` is the view's width divided by the
display's scale; measured: a 1,244-point view gave 1,244 by 950 pixels,
4.7 MB as TIFF), so a large Retina window stays under the 40 MB limit
(security review L4). QR codes are read by Vision's
`VNDetectBarcodesRequest`, on this Mac, called through the Objective-C
runtime as LocalAuthentication is; no ScreenCaptureKit and no Screen
Recording permission (7B was not chosen). Before anything decodes a
picture, its size is read from its header with ImageIO
(`CGImageSourceCopyPropertiesAtIndex`): over 8,192 pixels a side or
40 MB is refused with a sentence. Vision then runs on a thread of its own
and answers on the main thread (security review L3). The pasteboard has
no size query, so its picture is checked right after it is read. Exactly
one code must be found; none or several are said in a dialog. The texts
typed or read from QR codes are wiped once parsed (L8).

wong then shows the issuer, the account, how the code is made, the login
and host, a warning under 128 bits and when it replaces a code, and saves
only after the user confirms and the lock gate lets it through. For a
code read from the current tab it also names the tab's host and says the
picture includes frames other sites embed there; it warns when the tab's
address is not on the login's site (`matching::origin_matches`) and, for
every source, when the issuer does not name the login's site firmly
(`mapping::check_site`; security review L2). With a warning the dialog
shows the warning icon.

### Imports and export (6B)

- **Bitwarden** JSON `login.totp` and CSV `login_totp`: a code travels
  with its login and is attached to the login made from it, or to the
  same login already saved (same site, user name and password) when that
  one has no code yet. A code is never put over one that is there; a code
  wong cannot read is counted ("not supported"), and its login imported
  without it. The import dialog says how many logins come with a code and
  how many of those are under 128 bits.
- **Google Authenticator**: **Import Codes…** reads one export QR code at
  a time (a picture of it or its pasted link). `codes::mapping` proposes a
  login for each code only when the issuer names the login's
  **registrable label** firmly: the label left of the public suffix (the
  last label, or the last two when they are one of a short built-in list
  of two-part suffixes: `co.uk`, `com.tr`, `com.au` and so on; wong carries
  no public suffix list), compared in lower case with letters and digits
  only (`GitHub` and `api.github.com`), or, for an issuer written as a
  domain, the registrable domain itself; and the account does not differ
  from the user name. Any other label (`accounts`, or `google` in
  `google.evil.example`), a partial name, or the same label under another
  suffix (`github.com` and `github.io`) is weak: such logins, like those
  only the account points to, are "choose" even when there is one;
  suffix labels (`com`) name nothing (security review L1). Several firm
  matches are "choose"; a login with a code is not proposed; two codes
  proposed for one login both become "choose". The user sees every line
  with a pop-up (Skip or any login) before anything is saved, with a key
  under 128 bits marked on its line (L5); unmatched codes can be attached
  by hand. Saving asks the lock gate; logins with a code or chosen twice
  are left out and counted. The export's Base64 data is wiped once
  decoded (L8).
- **Export**: `login_totp` holds the code as an `otpauth` URI with every
  parameter written out (`steam://` for Steam, as Bitwarden writes it),
  which wong and Bitwarden read back the same (tested as a round trip).
  The warning before the export says the file holds the verification
  secrets too, so whoever reads it has both factors (L7).

### Passkeys (1C, interim; 2A)

wong cannot answer WebAuthn without Apple's entitlement, and must not
override `navigator.credentials` in the page world: a script there is
visible to the page and its own scripts, could be raced or replaced by
them, and would put wong's answers where the page reads them, against
ADR 0048's isolated content world. What wong does, with public API only:
the isolated world reads `autocomplete` tokens; a field asking for a
passkey (`webauthn`, the conditional-mediation hint) puts the line "This
field asks for a passkey: wong cannot use passkeys yet" at the top of the
field menu when it opens. A page that calls `navigator.credentials`
without such a field gets WebKit's own error, which wong cannot see.
Settings > Passwords says "Passkeys need an Apple entitlement wong does
not have yet."; README and KNOWN-ISSUES say the same.

The entitlement path (decision 82, 1C): the Account Holder of the Apple
developer account requests `com.apple.developer.web-browser.public-key-credential`
with Apple's form; macOS requests have been pending for months (Apple
developer forums threads 829169 and 852550). When it is granted: a
Developer ID provisioning profile with the entitlement, embedded by
`scripts/bundle.sh`; WebKit then shows macOS's own passkey sheet (iCloud
Keychain passkeys, a phone over QR, security keys). The same profile
would also allow item-level Touch ID in the Keychain (ADR 0048, "Can the
item carry Touch ID itself?").

**2A:** wong is not a system-wide credential provider: that is an
AutoFill credential provider extension (Swift, a separate process and
review), not built. **6C is deferred** (decision 83): Apple's credential
exchange between password managers needs such an extension.

## Not chosen

- One item for login and code (3A): a code could not be locked or deleted
  apart from its password.
- Codes under the passwords' lock only (4A) or always asking (4B without
  a setting).
- Reading the whole screen for QR codes (7B): needs Screen Recording.
- HOTP, MD5, other digit counts (8B would have been SHA-1 only).
- A page-world `navigator.credentials` shim, for the reasons above.

## Testing

Unit tests (928 in all at first, 940 after the review fixes; 82 more
than phase 2, in `codes`, the store, the manager and the UI helpers):
the RFC vectors; Base32; every parser, with hostile and malformed input and every prefix of a valid URI; the protobuf decoder,
fuzz-style; the record's binding, every changed attribute damaging it;
the lock table; the grant (other login, older fill, too late, clock
backwards); the auto-copy table; the manager's doors with a counting
authenticator (two codes under "ask every time" are two prompts; the copy
after a fill is none); the mapping; the Bitwarden import with codes; the
export round trip. The Keychain round trip (ignored by default) adds a
code item to the debug service: listed apart, read back, damaged by a
changed period, deleted.

The GUI check used the local https page of phases 1 and 2 (a
self-signed certificate on 127.0.0.1 and localhost, port 8453, accepted
only by the debug-only pin), the debug-only test authenticator, the
debug-only panel answer for the image file, and a throwaway HOME whose
`Library/Keychains` points at the real one.

## Found while building

- A raw ⌘\\ key event posted to wong's pid did not reach the menu's key
  equivalent in the GUI check; the same command pressed as Edit > Fill
  Password through accessibility opened the code menu. The real key was
  confirmed by the owner in phase 1 (decision 81 note); not changed.

## Security review

An independent review of phase 3 found no Critical or High issue. The
Medium finding, the Low findings and the note, each its own commit:

| Finding | Fix |
|---|---|
| M1 the copy after a fill through an open unlock window put the code on the pasteboard with no authentication of that fill, even under "ask every time" | decision 84 (a): a fill that prompted carries the grant; one that went through an open window asks once for the code; cancelled, only the copy is skipped ("Code not copied") |
| L1 the Google mapping matched any host label | firm only on the registrable label (short two-part suffix list) or registrable domain; other labels, partial names and other suffixes are "choose" |
| L2 "current tab" was not tied to the login's site | the confirmation names the tab's host, says embedded frames are in the picture, warns when the tab or the issuer is not the login's site |
| L3 no pixel cap, Vision on the main thread | ImageIO header read first, over 8,192 pixels a side refused; Vision on its own thread |
| L4 Retina snapshots passed 40 MB | snapshot at one pixel per point |
| L5 no short-key note in the Google import | marked on the line |
| L6 turning the copy back on needed nothing | a fresh authentication |
| L7 the export warning did not mention codes | it does |
| L8 typed keys, QR texts and migration data not wiped | wiped once parsed |
| Note: orphan code items | listed in Settings, removed by the user after the gate |

Checked in the app after the fixes (2026-11-19, a debug build with its
own Keychain service, test authenticator, local https page): the tab
warning (a QR on `127.0.0.1` added to a `localhost` login: both warnings,
warning icon); a 10,000 by 10,000 pixel PNG refused at once with the
sentence; snapshots of a 1,244-point view at 1,244 by 950 pixels, three
of three read; a Google import line "short key: 80 bits"; the copy switch
asking only when turned back on; an orphan code listed and removed. In
the first GUI run after the L4 change, the very first tab read found no
QR code (its size was not logged then); five later reads of the same
page all found it.

Decision 84 checked in the app (2026-11-19, the test authenticator's log
counting prompts; a debug-only `--wong-test-authenticator-refuse-file=`
makes it refuse, as a cancelled Touch ID): locked, then a fill: one
prompt ("fill your password"), the code copied, concealed; unlocked, then
a fill: one prompt ("copy a verification code"), the code copied;
the same with the prompt refused: the password filled, the clipboard
unchanged, "Code not copied" in the page bar.

## Later changes (2026-11-20)

- A refused otpauth link wipes everything it decoded on every error path
  (`codes/uri.rs`), not only for a repeated parameter.
- The Google Authenticator import's mapping pop-ups keep logins whose
  "host · user name" titles repeat (`design::popup::add_item`), so a code
  is attached to the login chosen.
