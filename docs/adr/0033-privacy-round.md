# 0033: The privacy round

Date: 2026-11-15
Status: accepted (project decisions 52 to 54)

The owner asked for security and privacy questions to be decided on the
user's behalf, always towards the safer and more private option. This round
closes the privacy and security findings left from the decision 46 audits
(`docs/KNOWN-ISSUES.md`) and settles two open questions.

## Decisions

- **No passwords are kept.** wong stores no site passwords. A password
  store inside a browser is a valuable target, macOS offers third-party
  WKWebView browsers no public way to use the system's password AutoFill,
  and the Passwords app or a dedicated manager does the job with more care
  than a first version here could. To be looked at again only if Apple
  opens such an API.
- **No update checks.** wong never contacts a server to look for a new
  version. This was already part of the privacy baseline; it is now a
  decision of its own.
- **A site's first download asks.** WebKit turns a navigation into a
  download when the page says so, which let any page save files without a
  word. Now `ask_before_download` (`page_requests.rs`) runs before either
  download policy is answered: a remembered answer decides at once,
  otherwise a sheet asks "Allow downloads from <site>?" with "Remember my
  decision" already ticked. While the sheet is open, further downloads
  from the window are refused instead of queueing more sheets. The site
  asked about is the page the tab shows (the back-forward list's current
  item, which stays the committed page while a download link loads); a
  tab with no website yet is asked about the file's own site. Private
  windows and pages without a web origin are asked every time.
- **Answers belong to an origin.** Camera, microphone, location and
  download answers are stored per scheme, host and port
  (`model/site_permissions.rs`), no longer per host. Entries from before
  are rewritten on first read to the https origin of their host, which
  never widens them: those capabilities only ever worked on secure pages.
  An old `example.com` entry used to cover `www.example.com` too; that
  host is now asked again.
- **Internal page trust belongs to one tab and one address.** The mark
  that lets wong itself open a `wong://` page used to be one flag per
  window, used up by the next internal navigation of any tab. It is now
  kept per tab with the address it was given for
  (`TrustedInternalLoads`), and a navigation that does not match leaves it
  alone. The `api/` routes additionally require the asking web view to be
  showing an internal page. Web extensions cannot open internal pages
  through `tabs.create` or `windows.create`.
- **Late password fields are seen.** The insecure-page check now returns
  a promise that settles when a password field appears, so forms built
  after the page loaded turn the badge red too. No message channel is
  needed: WebKit ends the call when the page goes away.
- **Boosts and Zaps stay out of private windows.** The style element they
  add can be read by the site. In a private window that would carry a
  mark from normal browsing into a session meant to have none, so private
  tabs get neither the document-start script nor later restyling.
- **The user agent follows the installed Safari.** The version in
  `Version/… Safari/605.1.15` is read from Safari's bundle on disk at
  launch and used only when it looks like a version number; `27.0` is the
  fallback. A fixed number would drift from the crowd wong hides in.
- **Reader pages carry no `<meta>`.** Readability keeps `<meta
  http-equiv="refresh">` found inside an article, and no content policy
  stops a refresh. The extraction now takes the article as an element,
  removes every `<meta>` and only then writes the HTML out.
- **Plain http stays refused in the packaged app (decision 54).** Measured
  on 2026-11-15: the packaged app answers a public http-only site with
  App Transport Security's error, while a development build (a bare
  binary without an Info.plist) loads it. The refusal is the safer
  behaviour and is kept; the tab now explains it ("This site has no
  secure connection") instead of showing the system's wording. Opening
  such a site anyway would mean switching the system rule off for web
  content and building an own per-site exception, which is a product
  choice left to the owner.

  *Changed by decision 57 (ADR 0036, "Plain http"):* the owner made that
  choice. wong now has its own https-only rule, the same in both builds,
  with "Open Anyway" for one host and one session; the system rule is
  switched off for web content only.

## Measured

All on 2026-11-15 with a development build, a throwaway home folder and
local test pages:

- A web page could neither navigate to `wong://history/` nor fetch
  `wong://history/api/data`; the new tab page still loads its data.
- The server saw `Version/27.0.1 Safari/605.1.15`, the installed Safari.
- A password field added 1.5 s after load turned the badge red.
- A page that started a download on its own got the question; nothing was
  saved before an answer.
- Readability kept two `<meta http-equiv="refresh">` elements of a test
  article; none were left after the removal step (run under jsdom).
- Third-party cookies: a cookie set first-party on one local host was
  sent back first-party, and not sent when the same host was loaded as an
  image by a page on another host. The result was the same in the shared
  store and inside a container store, so tracking prevention holds in
  containers.

## Not done

- The download question, the camera and location questions and the
  private-window Boost rule were not clicked through by hand.
- Password fields inside shadow roots are not seen (`KNOWN-ISSUES.md`).
- Local addresses over plain http were not tried in the packaged app
  (`KNOWN-ISSUES.md`). Since ADR 0036 they are allowed by wong's own
  rule, which does not depend on the build.

## Later changes (2026-11-20)

- **"No passwords are kept" was reversed** by decision 80: wong has a
  built-in password manager since 2026-11-19 (ADR 0048), with two-step
  verification codes (ADR 0049). Logins are kept in the macOS Keychain on
  this Mac only, behind wong's own lock, and are never sent anywhere.
  Passkeys are still not supported. The other decisions of this record
  stand.
