# 0036: The feature round

Date: 2026-11-15
Status: accepted (project decision 57)

Five features the owner asked for, each with its security default decided
beforehand: where a choice had a safer and a more convenient side, the
safer one was taken. One section per feature: what it does, why the
default is the safer one, what is stored and where, and what was not
tried.

## Plain http: wong's own rule, with "Open Anyway"

**Before.** The packaged app had no rule of its own: macOS refused plain
`http://` sites (App Transport Security) and the tab said so (ADR 0033,
decision 54). A development build, a bare binary without an `Info.plist`,
loaded every http page. The system's rule also has holes a browser should
not have: it does not apply to addresses given as numbers or to names
without a dot, so `http://8.8.8.8/` opened in the packaged app without a
word.

**Now.** wong decides, in the same way in both builds
(`model/https_only.rs`, asked from `decide_navigation`). A navigation of
a tab's own page to plain http is cancelled before a request is sent,
unless the host is allowed. The tab then shows "This site has no secure
connection" with the address, what plain http means, and **Open Anyway**.

Allowed without asking, because no certificate anyone trusts can be had
for them and they do not leave the local network:

| Kind | Hosts |
|------|-------|
| This Mac by name | `localhost`, `*.localhost` |
| Bonjour names | `*.local` |
| IPv4 loopback | `127.0.0.0/8` |
| IPv4 private networks | `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` |
| IPv4 link-local | `169.254.0.0/16` |
| IPv6 loopback | `::1` |
| IPv6 unique local | `fc00::/7` |
| IPv6 link-local | `fe80::/10` |

An IPv4 address written inside an IPv6 one (`::ffff:192.168.1.1`) counts
as the IPv4 address. Not in the list, and so refused until allowed: names
of one word (`http://router/`), carrier-grade NAT addresses
(`100.64.0.0/10`), `0.0.0.0`, IPv4 addresses in unusual spellings
(`0x7f.1`, `2130706433`), and every public address.

**Open Anyway** allows that one host (any port; not its subdomains, not
its parent domain) for the running session and loads the address. The
list is kept in memory only: one for all standard windows, which ends
when wong quits, and one for each private window, which ends with the
window and knows nothing of the others. Nothing is written to disk, so
there is nothing to list in Settings and nothing to forget; quitting is
the way to take an allowance back.

**Why these defaults.**

- *Session only, not remembered.* A remembered exception would be a list
  of the insecure sites a person uses, kept on disk, and it would make an
  attack on the network easier later: once `example.com` is allowed for
  good, anything that can answer for it over http gets shown without a
  question. Asking once per session costs one click.
- *Per host, not per site.* Allowing `old.example` says nothing about
  `shop.old.example`. Measured: `http://neverssl.com/`, once allowed,
  sent the tab on to a subdomain of its own, and that navigation was
  refused and asked about again.
- *The link cannot be used by a page.* "Open Anyway" is a link to
  `wong://action/open-anyway`. The window answers it only when it is a
  click on a link, made in the frame of the same tab, while that tab
  shows wong's own explanation page for an address the rule refuses. A
  website cannot allow itself by navigating there, and a page in another
  tab cannot do it for it. The address carries no host: what is allowed
  is the host of the page that was refused in that tab.
- *Downloads count.* A link that would download over plain http from a
  host that is not allowed is refused in the same way, with the
  explanation in the tab.

**What stays WebKit's.** "Upgrade known hosts to HTTPS" stays on. Plain
http requests *inside* a page (pictures, scripts, frames) are not decided
by this rule; WebKit's mixed-content rules keep them out of secure pages.
On an http page that was let through they load, as on any http page.

**The system rule.** `packaging/Info.plist` now has
`NSAppTransportSecurity` > `NSAllowsArbitraryLoadsInWebContent`, so macOS
no longer refuses what wong lets through. The key covers web content
only; wong's own requests (live folders, GitHub) were https-only by their
own code and stay so.

**The explanation page is not a visit.** The page is HTML wong makes,
loaded with the refused address as its base, so the address field keeps
showing what was asked for. WebKit asks the navigation policy about that
load as well, with the same http address. The window marks the tab when
it loads the page, and the tab's next question, if it is for the same
scheme, host and port, is let through as the generated page; the mark is
used up by that one question and dropped at the next commit.

**The symbol in the address field.** An http page that was let through
shows the warning triangle (decision 56d) as before. The explanation
page shows it too, since its address is the http one.

**Measured (2026-11-15, development build unless said otherwise).**

- `http://old.example/page?x=1`: the explanation, dark and light; loading
  the same address a second time is refused again.
- `http://127.0.0.1:8799/`: loads at once, with the triangle.
- A second, private window asked for the address just allowed in the
  standard window: refused there.
- With a copy of the development binary in a throwaway bundle carrying
  the new `Info.plist` (its own bundle identifier): `http://neverssl.com/`
  was refused, loaded after Open Anyway, and its move to a subdomain was
  refused.

**Not tried.**

- The real packaged app (`scripts/bundle.sh`), a server redirect from
  https to http, a pop-up window or a ⌘-clicked link to an http address,
  an http download link, and a website navigating to the action address.
  The last one is guarded in code and by review only.
- Whether a host on WebKit's upgrade list, asked for as `http://`, is
  seen by the policy as http (and so refused before WebKit can upgrade
  it) or already as https. Typed addresses without a scheme are not
  affected: they are opened as https.
- "Open Anyway" was pressed by a script in a temporary hook, never with
  the mouse or keyboard.
