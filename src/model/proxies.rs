//! Proxies per container (project decision 60a, ADR 0037).
//!
//! Each container's data store, and the shared store that workspaces
//! without a container use, can send its traffic through a proxy of its
//! own: an HTTP proxy that tunnels with `CONNECT`, or a SOCKS5 proxy.
//! A proxy set for one store never affects another: a workspace for a
//! private network can go through its router while every other workspace
//! connects directly.
//!
//! This module holds the setting and the rules it must pass; it is pure
//! Rust and tested. What is stored where:
//!
//! - the kind, server, port, user name and excluded domains are kept with
//!   the containers in the settings (`containers::Container::proxy` and
//!   `containers::Containers::shared_proxy`);
//! - the password is kept in the macOS Keychain
//!   (`services::proxy_configuration`), never in the settings, and only
//!   whether one exists is noted here ([`Proxy::has_password`]).
//!
//! Network.framework builds the actual configuration
//! (`services::proxy_configuration`). It never falls back to a direct
//! connection when the proxy cannot be reached, so a page in a proxied
//! container fails rather than leaking around the proxy.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

/// Longest user name or password a SOCKS5 proxy can receive (RFC 1929
/// gives each one byte of length). HTTP proxies get the same limit so one
/// rule covers both.
pub const MAXIMUM_CREDENTIAL_BYTES: usize = 255;

/// Longest host name DNS allows (RFC 1035), without the final dot.
const MAXIMUM_HOST_NAME_BYTES: usize = 253;

/// Longest label of a host name (RFC 1035).
const MAXIMUM_LABEL_BYTES: usize = 63;

/// How a store reaches its proxy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProxyKind {
    /// An HTTP/1.1 proxy that opens a tunnel for every connection with
    /// `CONNECT host:port`. The proxy sees the names of the sites, not
    /// what is sent inside an https tunnel.
    #[serde(rename = "http-connect")]
    HttpConnect,
    /// A SOCKS5 proxy (RFC 1928).
    #[serde(rename = "socks5")]
    Socks5,
}

impl ProxyKind {
    /// The kinds in the order the proxy dialog lists them, after "None".
    pub const ALL: [ProxyKind; 2] = [ProxyKind::HttpConnect, ProxyKind::Socks5];

    /// The short name in the summary Settings shows beside a container.
    /// Protocol names, the same in every language.
    pub fn short_name(self) -> &'static str {
        match self {
            ProxyKind::HttpConnect => "HTTP",
            ProxyKind::Socks5 => "SOCKS5",
        }
    }
}

/// A store's proxy, as stored in the settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proxy {
    /// How the store talks to the proxy.
    pub kind: ProxyKind,
    /// A host name or an IP address, lower case; IPv6 without brackets.
    pub host: String,
    /// Never 0.
    pub port: u16,
    /// Empty when the proxy takes no sign-in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
    /// Whether a password for this proxy is in the Keychain. The
    /// password itself is never stored here; the flag spares a Keychain
    /// read for the many proxies that have none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_password: bool,
    /// Domains that connect directly instead (each covers its
    /// subdomains), lower case, without a leading dot.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded_domains: Vec<String>,
    /// Only names under [`OVERLAY_MATCH_DOMAINS`] (`.i2p`, `.ygg`) go
    /// through this proxy; every other site connects directly (Yankı,
    /// 2026-11-18: an I2P proxy cannot reach the ordinary web, yet the
    /// container's cookies should still serve both).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only_overlay_networks: bool,
}

/// The domains a proxy set to [`Proxy::only_overlay_networks`] is used
/// for, as Network.framework match domains (a suffix of the host name).
/// Yggdrasil's numeric addresses cannot be named this way, so they connect
/// directly under that setting.
pub const OVERLAY_MATCH_DOMAINS: [&str; 2] = ["i2p", "ygg"];

impl Proxy {
    /// What Settings shows beside a store with this proxy, such as
    /// `SOCKS5 127.0.0.1:4447` or `HTTP [fd00::1]:8080`.
    pub fn summary(&self) -> String {
        let summary = format!("{} {}", self.kind.short_name(), self.address());
        if self.only_overlay_networks {
            format!("{summary} · .i2p .ygg")
        } else {
            summary
        }
    }

    /// `host:port`, with brackets around an IPv6 address.
    pub fn address(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// Whether `host` is left out of the proxy by an excluded domain.
    ///
    /// Network.framework matches an excluded domain as a suffix of the
    /// host name. This check matches any suffix too, not only whole
    /// labels, so it never calls a host proxied that Network.framework
    /// may connect to directly: wong relaxes its plain http rule only for
    /// hosts that surely go through the proxy (`https_only`).
    pub fn excludes(&self, host: &str) -> bool {
        let host = normalized_host(host);
        self.excluded_domains
            .iter()
            .any(|domain| host.ends_with(domain.as_str()))
    }

    /// Whether `host` surely goes through this proxy: not excluded and,
    /// when the proxy is only for overlay networks, a name under one of
    /// [`OVERLAY_MATCH_DOMAINS`] as a whole label (`forum.i2p`, not
    /// `noti2p` or a numeric address).
    pub fn carries(&self, host: &str) -> bool {
        if self.excludes(host) {
            return false;
        }
        if !self.only_overlay_networks {
            return true;
        }
        let host = normalized_host(host);
        OVERLAY_MATCH_DOMAINS
            .iter()
            .any(|domain| host.ends_with(&format!(".{domain}")))
    }

    /// Drops a stored proxy that would not pass [`validate`] (a settings
    /// file edited by hand, or written by a later version), so nothing
    /// unchecked reaches Network.framework.
    pub fn cleaned(mut self) -> Option<Proxy> {
        self.host = parse_host(&self.host)?;
        if self.port == 0 || !is_valid_credential(&self.username) {
            return None;
        }
        if self.username.is_empty() {
            self.has_password = false;
        }
        let mut domains = Vec::new();
        for domain in &self.excluded_domains {
            let domain = parse_excluded_domain(domain)?;
            if !domains.contains(&domain) {
                domains.push(domain);
            }
        }
        self.excluded_domains = domains;
        Some(self)
    }
}

/// What the proxy dialog read from its fields, before any check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProxyDraft {
    /// `None` for "no proxy".
    pub kind: Option<ProxyKind>,
    /// As typed; [`validate`] trims and checks it.
    pub host: String,
    /// As typed: a number from 1 to 65535 to pass.
    pub port: String,
    /// As typed; trimmed by [`validate`].
    pub username: String,
    /// As typed, spaces included; it goes to the Keychain, never the settings.
    pub password: String,
    /// Separated by commas, spaces or new lines.
    pub excluded_domains: String,
    /// See [`Proxy::only_overlay_networks`].
    pub only_overlay_networks: bool,
}

impl ProxyDraft {
    /// The dialog's starting point for a store with `proxy` and its
    /// saved `password`.
    pub fn from_proxy(proxy: Option<&Proxy>, password: &str) -> ProxyDraft {
        let Some(proxy) = proxy else {
            return ProxyDraft::default();
        };
        ProxyDraft {
            kind: Some(proxy.kind),
            host: proxy.host.clone(),
            port: proxy.port.to_string(),
            username: proxy.username.clone(),
            password: password.to_string(),
            excluded_domains: proxy.excluded_domains.join(", "),
            only_overlay_networks: proxy.only_overlay_networks,
        }
    }
}

/// A draft that passed [`validate`]: the setting to store, and the
/// password for the Keychain (`None`: remove any saved password).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidProxy {
    /// `None` for "no proxy".
    pub proxy: Option<Proxy>,
    /// The password to keep in the Keychain; `None` removes a saved one.
    pub password: Option<String>,
}

/// Why a draft was refused; the dialog says which and comes back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyProblem {
    HostMissing,
    /// Not a host name (letters, digits, hyphens and dots) or an IP
    /// address.
    HostMalformed,
    /// Not a whole number from 1 to 65535.
    PortMalformed,
    /// Longer than [`MAXIMUM_CREDENTIAL_BYTES`] or holding control
    /// characters.
    UsernameMalformed,
    PasswordMalformed,
    /// A password needs a user name to go with it.
    PasswordWithoutUsername,
    /// The excluded domain that is not a domain or an address.
    ExcludedDomainMalformed(String),
}

/// Checks what the user typed. "No proxy" always passes, whatever the
/// other fields hold, and removes any saved password.
pub fn validate(draft: &ProxyDraft) -> Result<ValidProxy, ProxyProblem> {
    let Some(kind) = draft.kind else {
        return Ok(ValidProxy {
            proxy: None,
            password: None,
        });
    };
    if draft.host.trim().is_empty() {
        return Err(ProxyProblem::HostMissing);
    }
    let host = parse_host(&draft.host).ok_or(ProxyProblem::HostMalformed)?;
    let port = parse_port(&draft.port).ok_or(ProxyProblem::PortMalformed)?;
    let username = draft.username.trim().to_string();
    if !is_valid_credential(&username) {
        return Err(ProxyProblem::UsernameMalformed);
    }
    // A password is taken as typed: spaces may belong to it.
    let password = draft.password.clone();
    if !is_valid_credential(&password) {
        return Err(ProxyProblem::PasswordMalformed);
    }
    if username.is_empty() && !password.is_empty() {
        return Err(ProxyProblem::PasswordWithoutUsername);
    }
    let excluded_domains = parse_excluded_domains(&draft.excluded_domains)?;
    let has_password = !password.is_empty();
    Ok(ValidProxy {
        proxy: Some(Proxy {
            kind,
            host,
            port,
            username,
            has_password,
            excluded_domains,
            only_overlay_networks: draft.only_overlay_networks,
        }),
        password: has_password.then_some(password),
    })
}

/// A host as it is compared: trimmed, lower case, without the brackets
/// of an IPv6 address and without the dot that may end a full name.
fn normalized_host(host: &str) -> String {
    let host = host.trim().trim_end_matches('.');
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    host.to_ascii_lowercase()
}

/// The proxy server as it is stored: an IPv4 or IPv6 address, or a host
/// name of ASCII letters, digits and hyphens in dot-separated labels.
/// Anything else (spaces, a scheme, a path, a port in the host field) is
/// refused, so the field can only ever name a server.
fn parse_host(typed: &str) -> Option<String> {
    let host = normalized_host(typed);
    if host.parse::<Ipv4Addr>().is_ok() || host.parse::<Ipv6Addr>().is_ok() {
        return Some(host);
    }
    is_host_name(&host).then_some(host)
}

/// A DNS host name: at most 253 bytes, labels of 1 to 63 ASCII letters,
/// digits and hyphens that neither start nor end with a hyphen. All
/// digits in every label is an IPv4 address in an unusual spelling and is
/// refused (`127.1`).
fn is_host_name(host: &str) -> bool {
    if host.is_empty() || host.len() > MAXIMUM_HOST_NAME_BYTES {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    let labels_are_valid = labels.iter().all(|label| {
        (1..=MAXIMUM_LABEL_BYTES).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    });
    let looks_numeric = labels
        .iter()
        .all(|label| label.bytes().all(|byte| byte.is_ascii_digit()));
    labels_are_valid && !looks_numeric
}

/// A port as typed: digits only (no sign or spaces inside), 1 to 65535.
fn parse_port(typed: &str) -> Option<u16> {
    let typed = typed.trim();
    if typed.is_empty() || !typed.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    typed.parse::<u16>().ok().filter(|port| *port > 0)
}

/// Fits a SOCKS5 field and holds no control characters (no line breaks
/// that could end up in an HTTP header, no NUL that would cut the C
/// string Network.framework receives).
fn is_valid_credential(value: &str) -> bool {
    value.len() <= MAXIMUM_CREDENTIAL_BYTES && !value.chars().any(char::is_control)
}

/// The excluded domains from one line of text. `*.example.com`,
/// `.example.com` and `example.com` all mean the domain and its
/// subdomains. Repeated entries are kept once.
fn parse_excluded_domains(typed: &str) -> Result<Vec<String>, ProxyProblem> {
    let mut domains = Vec::new();
    for entry in typed
        .split(|character: char| character == ',' || character.is_whitespace())
        .filter(|entry| !entry.is_empty())
    {
        let domain = parse_excluded_domain(entry)
            .ok_or_else(|| ProxyProblem::ExcludedDomainMalformed(entry.to_string()))?;
        if !domains.contains(&domain) {
            domains.push(domain);
        }
    }
    Ok(domains)
}

/// One excluded domain, without the `*.` or `.` some people write in
/// front: every entry covers its subdomains anyway.
fn parse_excluded_domain(entry: &str) -> Option<String> {
    let trimmed = entry.trim();
    let without_wildcard = trimmed
        .strip_prefix("*.")
        .or_else(|| trimmed.strip_prefix('.'))
        .unwrap_or(trimmed);
    parse_host(without_wildcard)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(kind: Option<ProxyKind>, host: &str, port: &str) -> ProxyDraft {
        ProxyDraft {
            kind,
            host: host.to_string(),
            port: port.to_string(),
            ..ProxyDraft::default()
        }
    }

    fn socks(host: &str, port: &str) -> ProxyDraft {
        draft(Some(ProxyKind::Socks5), host, port)
    }

    #[test]
    fn no_proxy_always_passes_and_drops_the_password() {
        let mut typed = draft(None, "not a host", "x");
        typed.password = "secret".to_string();
        assert_eq!(
            validate(&typed),
            Ok(ValidProxy {
                proxy: None,
                password: None
            })
        );
    }

    #[test]
    fn a_plain_socks_proxy_is_stored_without_credentials() {
        let valid = validate(&socks(" 127.0.0.1 ", "4447")).unwrap();
        let proxy = valid.proxy.unwrap();
        assert_eq!(proxy.host, "127.0.0.1");
        assert_eq!(proxy.port, 4447);
        assert!(proxy.username.is_empty());
        assert!(!proxy.has_password);
        assert_eq!(valid.password, None);
        assert_eq!(proxy.summary(), "SOCKS5 127.0.0.1:4447");
    }

    #[test]
    fn host_names_and_addresses_are_accepted() {
        for (typed, stored) in [
            ("proxy.example.com", "proxy.example.com"),
            ("Proxy.Example.COM.", "proxy.example.com"),
            ("router", "router"),
            ("my-proxy-1.lan", "my-proxy-1.lan"),
            ("10.0.0.1", "10.0.0.1"),
            ("::1", "::1"),
            ("[FD00::1]", "fd00::1"),
        ] {
            let proxy = validate(&socks(typed, "1080")).unwrap().proxy.unwrap();
            assert_eq!(proxy.host, stored, "{typed}");
        }
    }

    #[test]
    fn hosts_with_other_characters_are_refused() {
        assert_eq!(
            validate(&socks("  ", "1080")),
            Err(ProxyProblem::HostMissing)
        );
        for typed in [
            "http://proxy.example",
            "proxy.example:8080",
            "proxy example",
            "proxy/example",
            "-proxy.example",
            "proxy-.example",
            "proxy..example",
            "çiçek.example",
            "proxy_1.example",
            "127.1",
            "1.2.3.4.5",
            "[::1",
            "user@proxy.example",
        ] {
            assert_eq!(
                validate(&socks(typed, "1080")),
                Err(ProxyProblem::HostMalformed),
                "{typed}"
            );
        }
        let too_long_label = format!("{}.example", "a".repeat(64));
        assert_eq!(
            validate(&socks(&too_long_label, "1080")),
            Err(ProxyProblem::HostMalformed)
        );
        let too_long_name = vec!["abcdefghi"; 26].join(".");
        assert!(too_long_name.len() > 253);
        assert_eq!(
            validate(&socks(&too_long_name, "1080")),
            Err(ProxyProblem::HostMalformed)
        );
    }

    #[test]
    fn ports_run_from_one_to_65535() {
        for good in ["1", "80", " 8080 ", "65535"] {
            assert!(validate(&socks("proxy.example", good)).is_ok(), "{good}");
        }
        for bad in [
            "",
            "0",
            "65536",
            "99999999999",
            "-1",
            "+80",
            "80a",
            "8 0",
            "0x50",
        ] {
            assert_eq!(
                validate(&socks("proxy.example", bad)),
                Err(ProxyProblem::PortMalformed),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn credentials_are_checked_and_the_password_kept_apart() {
        let mut typed = draft(Some(ProxyKind::HttpConnect), "proxy.example", "3128");
        typed.username = " alice ".to_string();
        typed.password = " pass word ".to_string();
        let valid = validate(&typed).unwrap();
        let proxy = valid.proxy.unwrap();
        assert_eq!(proxy.username, "alice");
        assert!(proxy.has_password);
        assert_eq!(valid.password.as_deref(), Some(" pass word "));
        // The password never reaches the stored JSON.
        let json = serde_json::to_string(&proxy).unwrap();
        assert!(!json.contains("pass word"), "{json}");

        typed.username = String::new();
        assert_eq!(validate(&typed), Err(ProxyProblem::PasswordWithoutUsername));
        typed.username = "alice\r\nX-Header: 1".to_string();
        assert_eq!(validate(&typed), Err(ProxyProblem::UsernameMalformed));
        typed.username = "a".repeat(256);
        assert_eq!(validate(&typed), Err(ProxyProblem::UsernameMalformed));
        typed.username = "alice".to_string();
        typed.password = "nul\0".to_string();
        assert_eq!(validate(&typed), Err(ProxyProblem::PasswordMalformed));
        typed.password = "p".repeat(256);
        assert_eq!(validate(&typed), Err(ProxyProblem::PasswordMalformed));
    }

    #[test]
    fn excluded_domains_are_read_from_one_line() {
        let mut typed = socks("127.0.0.1", "9050");
        typed.excluded_domains =
            "Example.com, *.intranet.lan  .corp.example\nexample.com,,10.0.0.1".to_string();
        let proxy = validate(&typed).unwrap().proxy.unwrap();
        assert_eq!(
            proxy.excluded_domains,
            vec!["example.com", "intranet.lan", "corp.example", "10.0.0.1"]
        );
        typed.excluded_domains = "good.example, bad_domain".to_string();
        assert_eq!(
            validate(&typed),
            Err(ProxyProblem::ExcludedDomainMalformed(
                "bad_domain".to_string()
            ))
        );
    }

    #[test]
    fn excluded_domains_cover_every_suffix() {
        let mut typed = socks("127.0.0.1", "9050");
        typed.excluded_domains = "example.com".to_string();
        let proxy = validate(&typed).unwrap().proxy.unwrap();
        for host in [
            "example.com",
            "www.example.com",
            "EXAMPLE.COM.",
            "notexample.com",
        ] {
            assert!(proxy.excludes(host), "{host}");
        }
        for host in ["example.org", "example.com.evil", "com"] {
            assert!(!proxy.excludes(host), "{host}");
        }
    }

    #[test]
    fn summaries_bracket_ipv6_addresses() {
        let proxy = validate(&draft(Some(ProxyKind::HttpConnect), "fd00::1", "8080"))
            .unwrap()
            .proxy
            .unwrap();
        assert_eq!(proxy.summary(), "HTTP [fd00::1]:8080");
    }

    #[test]
    fn a_draft_shows_the_stored_proxy() {
        let mut typed = socks("proxy.example", "1080");
        typed.username = "alice".to_string();
        typed.password = "secret".to_string();
        typed.excluded_domains = "a.example, b.example".to_string();
        let proxy = validate(&typed).unwrap().proxy.unwrap();
        assert_eq!(ProxyDraft::from_proxy(Some(&proxy), "secret"), typed);
        assert_eq!(ProxyDraft::from_proxy(None, ""), ProxyDraft::default());
    }

    #[test]
    fn stored_proxies_that_fail_the_rules_are_dropped() {
        let stored = r#"{"kind":"socks5","host":"bad host","port":1080}"#;
        let proxy: Proxy = serde_json::from_str(stored).unwrap();
        assert_eq!(proxy.cleaned(), None);
        let stored = r#"{"kind":"socks5","host":"ok.example","port":0}"#;
        let proxy: Proxy = serde_json::from_str(stored).unwrap();
        assert_eq!(proxy.cleaned(), None);
        let stored = r#"{"kind":"http-connect","host":"OK.example","port":3128,
            "has_password":true,"excluded_domains":["*.a.example","a.example"]}"#;
        let proxy: Proxy = serde_json::from_str(stored).unwrap();
        let cleaned = proxy.cleaned().unwrap();
        assert_eq!(cleaned.host, "ok.example");
        assert!(!cleaned.has_password, "no password without a user name");
        assert_eq!(cleaned.excluded_domains, vec!["a.example"]);
    }

    #[test]
    fn an_overlay_only_proxy_carries_only_i2p_and_ygg_names() {
        let mut typed = socks("127.0.0.1", "4447");
        typed.only_overlay_networks = true;
        let proxy = validate(&typed).unwrap().proxy.unwrap();
        assert!(proxy.only_overlay_networks);
        for host in ["excodes.i2p", "forum.I2P", "site.ygg", "a.b.ygg."] {
            assert!(proxy.carries(host), "{host}");
        }
        for host in [
            "youtube.com",
            "i2p",
            "noti2p",
            "example.i2p.com",
            "200::1",
            "[200::1]",
        ] {
            assert!(!proxy.carries(host), "{host}");
        }
        assert!(proxy.summary().ends_with(" · .i2p .ygg"));
    }

    #[test]
    fn a_full_proxy_carries_every_host_it_does_not_exclude() {
        let mut typed = socks("127.0.0.1", "4447");
        typed.excluded_domains = "example.com".to_string();
        let proxy = validate(&typed).unwrap().proxy.unwrap();
        assert!(!proxy.only_overlay_networks);
        assert!(proxy.carries("youtube.com"));
        assert!(proxy.carries("excodes.i2p"));
        assert!(!proxy.carries("www.example.com"));
    }

    #[test]
    fn settings_saved_before_the_option_load_as_a_full_proxy() {
        let json = r#"{"kind":"http-connect","host":"127.0.0.1","port":4444}"#;
        let proxy: Proxy = serde_json::from_str(json).unwrap();
        assert!(!proxy.only_overlay_networks);
        assert!(
            !serde_json::to_string(&proxy)
                .unwrap()
                .contains("only_overlay")
        );
    }
}
