# 0037: A proxy per container

Date: 2026-11-18
Status: accepted (project decision 60 a, c and e)

The owner asked for each container ("profile") to be able to go through a
proxy of its own, for workspaces without a container to have one too,
for plain http sites of the overlay networks I2P and Yggdrasil to open
without the warning when a proxy carries them, and for the cookie
separation of ADR 0015 to be checked for real.

## The setting

- **Per store, never shared.** Every container's `WKWebsiteDataStore`
  (ADR 0015) and the shared store, which workspaces without a container
  use, can have a proxy. Setting one changes no other store. Private
  windows keep their own in-memory stores and never use a proxy,
  including the shared one's (decision 60 names the shared store only;
  see "Open questions").
- **Kinds:** none, an HTTP proxy that tunnels with `CONNECT`, or SOCKS5.
  Fields: server (host name or IP address), port, optional user name and
  password, optional excluded domains (each covers its subdomains).
- **Where it is kept.** Kind, server, port, user name and excluded
  domains live with the containers in the settings (`Containers` key:
  `Container::proxy`, `Containers::shared_proxy`). Files from before load
  unchanged (serde defaults) and nothing is written while no proxy is
  set. The password goes to the macOS Keychain (service
  `com.playerberry.wong.proxy`, account = container id or `shared`); the
  settings only say whether one exists (`has_password`), which spares a
  Keychain read for the proxies without one. Deleting a container or
  choosing "None" removes its password. Nothing logs a setting.
- **Checks** (`model/proxies.rs`, unit tested): the server is an IPv4 or
  IPv6 address or a DNS name of ASCII letters, digits and hyphens (no
  scheme, port, path or spaces; `127.1` refused); the port is 1 to
  65535; user name and password are at most 255 bytes (SOCKS5's limit)
  without control characters; a password needs a user name; every
  excluded domain passes the server rule (`*.example.com` and
  `.example.com` are read as `example.com`). A stored setting that fails
  them is dropped when read, so nothing unchecked reaches
  Network.framework.

## Into WebKit

`WKWebsiteDataStore.proxyConfigurations` (macOS 14) takes
Network.framework `nw_proxy_config_t` objects. objc2 has no binding for
Network.framework, so `services/proxy_configuration.rs` declares the six C
functions it calls (`nw_endpoint_create_host`,
`nw_proxy_config_create_http_connect`, `nw_proxy_config_create_socksv5`,
`nw_proxy_config_set_username_and_password`,
`nw_proxy_config_set_failover_allowed`,
`nw_proxy_config_add_excluded_domain`) and sets the property with
`msg_send!`. The objects are OS objects, Objective-C objects at run
time: the `+1` results are taken into `Retained`, which releases them,
and the configuration goes into an `NSArray`. No crate was added.

- **No failover.** Network.framework's default is kept and written down:
  when the proxy cannot be reached, the page fails ("Can't open this
  page") instead of connecting around it.
- **When it is applied.** When a container's store is made, when a
  standard window takes the shared store, and again for every store
  already made when the user saves a change. Each container now has one
  store object for the whole run (`web_view_configuration`), so a change
  reaches every open tab of that container.
- **Connections already open keep their route.** Measured: after a proxy
  was set for a container, a page of a site loaded before the change
  still went over the old direct connection (the HTTP/2 connection to
  example.com carried the new request: its byte count grew, the proxy
  saw nothing); new sites went through the proxy at once. The direct
  connection closed after about three minutes idle, and the next load
  went through the proxy. Public API cannot close a store's connections,
  so after a change to a store in use, wong says so and offers **Restart
  wong** (`app/relaunch.rs`: a small shell waits for the process to end
  and starts the app again; the session comes back as at any launch; if
  the quit is cancelled, it gives up after a minute).

## Settings

Settings > Containers: each container row has a short secondary label
when it has a proxy (`SOCKS5 127.0.0.1:4447`, `HTTP [fd00::1]:8080`) and
a **Proxy…** chip beside Delete; a row "No container (shared)" has the
same for the shared store; a note says that a proxy carries its own
row's traffic only, that pages fail rather than go around it, and that
passwords are in the Keychain. **Proxy…** opens a system alert with
wong's dialog fields (`ui/dialogs/proxy_dialog.rs`, `design::dialog`):
type, server, port, user name, password, excluded domains. While the type
is "None", the other fields are dimmed. A refused entry brings the dialog
back with what was typed and the reason; a password the Keychain refuses
does the same and changes nothing.

## Plain http on overlay networks (decision 60c)

`model/https_only.rs` (`is_overlay_network_host`,
`is_proxied_overlay_host`, unit tested). In a store with a proxy, plain
http pages open without the refusal page and without the warning symbol
when the host is

| Network | Hosts |
|---------|-------|
| I2P | names under `.i2p` (`.b32.i2p` included) |
| Yggdrasil | names under `.ygg`, addresses in `200::/7` |

These networks encrypt end to end themselves and their sites rarely have
https. Not exempt: the same hosts in a store without a proxy (their name
would go to the ordinary DNS), hosts the proxy excludes (matched as any
suffix, as Network.framework does, so wong never calls a host proxied
that may connect directly), `i2p` or `ygg` alone, and every other http
site, which keeps decisions 54 and 57. The tab's store decides, read from
the web view's configuration (container by its identifier, shared store
by having none, private stores never), and only for http addresses.

## What was checked (2026-11-18)

Debug build, throwaway `HOME`, three Python helpers (a cookie login site,
a logging HTTP CONNECT proxy, a logging SOCKS5 proxy with user and
password), two test containers created for the run and deleted after it
(their stores were removed at the next launch), GUI driven with the
keyboard and mouse.

- **Per store routing.** Container A with an HTTP CONNECT proxy:
  www.python.org and the pages it pulled in (4 hosts), `wongtest.i2p:80`
  and `[200::1]:80` were tunnelled; `example.org`, excluded, was not.
  The shared store with SOCKS5 and a password from the Keychain:
  www.rust-lang.org and `wongtest.ygg:80`, authenticated. Container B
  without a proxy: www.debian.org loaded, no proxy saw it. A private
  window: www.kernel.org went to neither proxy. `127.0.0.1` never went
  through either proxy (Network.framework leaves loopback alone).
- **SOCKS5 sends host names.** Every SOCKS5 request used address type
  DOMAIN (`0x03`), names that cannot resolve on this Mac (`.ygg`)
  included: the proxy resolves them. Whether the system also asked its
  own DNS in parallel could not be seen (mDNSResponder's log holds no
  names without admin rights).
- **CONNECT to an IPv6 address** is sent without brackets
  (`CONNECT 200::1:80`), unlike RFC 9110's `[200::1]:80`. The test proxy
  split on the last colon; a strict proxy may refuse it.
- **No failover.** With the CONNECT proxy stopped, www.openbsd.org in
  container A failed with "Could not connect to the server" and was not
  loaded directly.
- **The http exception.** `http://wongtest.i2p/` in container A before it
  had a proxy and in container B: the refusal page. In A with the proxy
  and `http://wongtest.ygg/` in the shared store with SOCKS5: the page,
  no warning symbol in the address field; a local http page in the same
  window still showed the symbol.
- **The dialog.** Each refusal was seen: a server with a space, port
  99999, a password without a user name, `bad_domain` in the excluded
  list, a Keychain that could not be reached. Saving showed the summary
  label; opening it again showed the saved values with the password
  from the Keychain; "None" dimmed the fields, removed the setting and
  the Keychain item. English and Turkish were looked at. **Restart wong**
  started a new process with the same session.

## Cookie separation (decision 60e)

Checked with the cookie site on `http://127.0.0.1:18780` (server-side
sessions; a login makes a new session and sets its cookie):

| Step | Request seen by the site |
|------|---------------------------|
| B logs in as bob | new session `ada4…` |
| A logs in as alice | new session `5d8f…` (no cookie sent) |
| Main (shared store) opens `/` | no cookie: signed out |
| A opens `/`, reloads | `5d8f…` alice, twice |
| B opens `/`, reloads | `ada4…` bob, twice |
| A reloads, opens `/` in a new tab | `5d8f…` alice, twice |
| B logs in again as bob2 | new session `c395…` |
| A opens `/` | `5d8f…` alice |
| B opens `/` | `c395…` bob2 |
| quit, launch, each workspace opens `/` | B bob2, A alice, Main signed out |

No cookie crossed a container, switching never signed anyone out, and
both logins survived a restart. Nothing needed fixing. Not covered:
Glance, pop-up windows, a tab moved between workspaces (it reloads in
the other container by design, ADR 0015) and site routing.

## Open questions

- Should a private window use the shared store's proxy? Today it does
  not (decision 60 speaks of the shared store only). A user who sets a
  default proxy for privacy may expect private windows to use it too.
- The address field opens `name.i2p` typed without a scheme as https,
  which I2P sites rarely serve; typing `http://` works. Opening overlay
  names as http when the current workspace has a proxy is possible.
