//! wong's own https-only rule (project decision 57, ADR 0036 "Plain
//! http").
//!
//! A tab's page (a main-frame navigation) is opened over plain `http://`
//! only when its host is allowed:
//!
//! - **always**, without asking, for hosts that cannot have a certificate
//!   anyone trusts and that never leave the local network: `localhost`
//!   and names under `.localhost`, names under `.local` (Bonjour), and
//!   addresses in the loopback, private-network and link-local ranges
//!   listed at [`is_local_host`];
//! - **for the running session**, after the user chose "Open Anyway" on
//!   the page that explains the refusal ([`SessionHosts`]).
//!
//! Everything else is refused before a request is sent. Requests inside a
//! page (pictures, scripts, frames) are not decided here: WebKit's
//! mixed-content rules keep plain http out of secure pages.
//!
//! The rule looks at the address as it was asked for. It is pure and
//! tested; the window controller asks it in its navigation policy and
//! keeps one [`SessionHosts`] for all standard windows and one for each
//! private window, in memory only.

use std::collections::HashSet;
use std::net::{Ipv4Addr, Ipv6Addr};

/// What to do with a navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpVerdict {
    /// Not this rule's business (not plain http, or not the tab's own
    /// page), or the host is allowed.
    Proceed,
    /// Cancel the navigation and explain, offering "Open Anyway".
    Refuse,
}

/// The hosts the user allowed over plain http with "Open Anyway". Kept in
/// memory only: the list ends with the session (or with its private
/// window) and is never written anywhere.
#[derive(Debug, Default)]
pub struct SessionHosts {
    hosts: HashSet<String>,
}

impl SessionHosts {
    /// Allows `host` (any port) until this list goes away.
    pub fn allow(&mut self, host: &str) {
        let host = normalized(host);
        if !host.is_empty() {
            self.hosts.insert(host);
        }
    }

    /// Whether the user allowed exactly this host. A subdomain or the
    /// parent domain is another host and is asked about on its own.
    pub fn allows(&self, host: &str) -> bool {
        self.hosts.contains(&normalized(host))
    }
}

/// Decides a navigation to `scheme://host` in a tab. `is_main_frame` says
/// whether it replaces the tab's page (frames inside a page are left to
/// WebKit's mixed-content rules); `allowed` is the list of the window's
/// browsing mode.
pub fn decide(
    scheme: &str,
    host: Option<&str>,
    is_main_frame: bool,
    allowed: &SessionHosts,
) -> HttpVerdict {
    if !is_main_frame || !scheme.eq_ignore_ascii_case("http") {
        return HttpVerdict::Proceed;
    }
    match host {
        Some(host) if is_local_host(host) || allowed.allows(host) => HttpVerdict::Proceed,
        // An http address without a host goes nowhere; refusing it is the
        // answer that cannot be wrong.
        _ => HttpVerdict::Refuse,
    }
}

/// Whether `host` is on this Mac or its local network, where plain http
/// is opened without asking (routers, printers, development servers):
///
/// | Kind | Hosts |
/// |------|-------|
/// | This Mac by name | `localhost`, `*.localhost` (RFC 6761) |
/// | Bonjour names | `*.local` (RFC 6762) |
/// | IPv4 loopback | `127.0.0.0/8` |
/// | IPv4 private networks | `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` (RFC 1918) |
/// | IPv4 link-local | `169.254.0.0/16` (RFC 3927) |
/// | IPv6 loopback | `::1` |
/// | IPv6 unique local | `fc00::/7` (RFC 4193) |
/// | IPv6 link-local | `fe80::/10` (RFC 4291) |
///
/// IPv4 addresses written inside IPv6 (`::ffff:192.168.1.1`) count as the
/// IPv4 address. Only the usual dotted form of an IPv4 address is read;
/// `0x7f.1` or `2130706433` are not taken for local addresses. Not
/// included, and so asked about: names of one word without a dot
/// (`router`), carrier-grade NAT addresses (`100.64.0.0/10`), `0.0.0.0`
/// and every public address.
pub fn is_local_host(host: &str) -> bool {
    let host = normalized(host);
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") {
        return true;
    }
    if let Some(address) = parse_ipv4(&host) {
        return is_local_ipv4(address);
    }
    match host.parse::<Ipv6Addr>() {
        Ok(address) => is_local_ipv6(address),
        Err(_) => false,
    }
}

/// A host as it is compared: lower case, without the brackets around an
/// IPv6 address and without the dot that may end a full name.
fn normalized(host: &str) -> String {
    let host = host.trim().trim_end_matches('.');
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    host.to_ascii_lowercase()
}

/// An IPv4 address in its usual form: four decimal numbers without
/// leading zeros. The standard library's parser is stricter than URL
/// parsers in the same way, which is what is wanted here: a form it does
/// not read is not waved through as local.
fn parse_ipv4(host: &str) -> Option<Ipv4Addr> {
    host.parse().ok()
}

fn is_local_ipv4(address: Ipv4Addr) -> bool {
    address.is_loopback() || address.is_private() || address.is_link_local()
}

fn is_local_ipv6(address: Ipv6Addr) -> bool {
    if let Some(inner) = address.to_ipv4_mapped() {
        return is_local_ipv4(inner);
    }
    let first = address.segments()[0];
    let is_unique_local = first & 0xfe00 == 0xfc00;
    let is_link_local = first & 0xffc0 == 0xfe80;
    address.is_loopback() || is_unique_local || is_link_local
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nobody() -> SessionHosts {
        SessionHosts::default()
    }

    #[test]
    fn plain_http_to_a_public_host_is_refused() {
        assert_eq!(
            decide("http", Some("old.example"), true, &nobody()),
            HttpVerdict::Refuse
        );
        assert_eq!(
            decide("HTTP", Some("8.8.8.8"), true, &nobody()),
            HttpVerdict::Refuse
        );
        assert_eq!(decide("http", None, true, &nobody()), HttpVerdict::Refuse);
        assert_eq!(
            decide("http", Some(""), true, &nobody()),
            HttpVerdict::Refuse
        );
    }

    #[test]
    fn other_schemes_and_frames_are_not_this_rules_business() {
        for scheme in ["https", "file", "wong", "about", "data"] {
            assert_eq!(
                decide(scheme, Some("old.example"), true, &nobody()),
                HttpVerdict::Proceed,
                "{scheme}"
            );
        }
        assert_eq!(
            decide("http", Some("old.example"), false, &nobody()),
            HttpVerdict::Proceed
        );
    }

    #[test]
    fn open_anyway_allows_exactly_that_host() {
        let mut allowed = nobody();
        allowed.allow("Old.Example.");
        assert_eq!(
            decide("http", Some("old.example"), true, &allowed),
            HttpVerdict::Proceed
        );
        for other in ["www.old.example", "example", "notold.example"] {
            assert_eq!(
                decide("http", Some(other), true, &allowed),
                HttpVerdict::Refuse,
                "{other}"
            );
        }
    }

    #[test]
    fn two_lists_know_nothing_of_each_other() {
        let mut standard = nobody();
        let private = nobody();
        standard.allow("old.example");
        assert!(standard.allows("old.example"));
        assert!(!private.allows("old.example"));
    }

    #[test]
    fn an_empty_host_is_never_remembered() {
        let mut allowed = nobody();
        allowed.allow(" . ");
        assert!(!allowed.allows(""));
        assert_eq!(
            decide("http", Some(""), true, &allowed),
            HttpVerdict::Refuse
        );
    }

    #[test]
    fn this_mac_and_bonjour_names_are_local() {
        for host in [
            "localhost",
            "LOCALHOST",
            "localhost.",
            "app.localhost",
            "printer.local",
            "Studio-Mac.local.",
        ] {
            assert!(is_local_host(host), "{host}");
        }
        for host in [
            "localhost.example.com",
            "notlocalhost",
            "local",
            "mylocal",
            "example.local.com",
            "router",
        ] {
            assert!(!is_local_host(host), "{host}");
        }
    }

    #[test]
    fn ipv4_ranges_end_where_the_rfcs_say() {
        for host in [
            "127.0.0.1",
            "127.255.255.254",
            "10.0.0.1",
            "10.255.255.255",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.1",
            "192.168.255.255",
            "169.254.1.1",
        ] {
            assert!(is_local_host(host), "{host}");
        }
        for host in [
            "126.255.255.255",
            "128.0.0.1",
            "9.255.255.255",
            "11.0.0.0",
            "172.15.255.255",
            "172.32.0.0",
            "192.167.255.255",
            "192.169.0.0",
            "169.253.255.255",
            "169.255.0.0",
            "100.64.0.1",
            "0.0.0.0",
            "8.8.8.8",
        ] {
            assert!(!is_local_host(host), "{host}");
        }
    }

    #[test]
    fn unusual_ipv4_spellings_are_not_taken_for_local() {
        for host in [
            "0x7f.0.0.1",
            "2130706433",
            "127.1",
            "010.0.0.1",
            "192.168.1",
        ] {
            assert!(!is_local_host(host), "{host}");
        }
    }

    #[test]
    fn ipv6_loopback_unique_local_and_link_local_are_local() {
        for host in [
            "::1",
            "[::1]",
            "fc00::1",
            "fdab:cdef:1234::1",
            "fe80::1",
            "[FE80::abcd]",
            "febf::1",
            "::ffff:192.168.1.1",
            "::ffff:127.0.0.1",
        ] {
            assert!(is_local_host(host), "{host}");
        }
        for host in [
            "::",
            "2001:db8::1",
            "fec0::1",
            "fbff::1",
            "fe00::1",
            "::ffff:8.8.8.8",
            "[2606:4700::1111]",
        ] {
            assert!(!is_local_host(host), "{host}");
        }
    }
}
