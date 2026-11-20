//! Web origins as the password manager compares them: scheme, host and
//! port, nothing else (ADR 0048, "Matching and filling").
//!
//! An [`Origin`] is always normalised: the scheme and host in lower case,
//! a Unicode host in its ASCII (punycode) form, a trailing dot dropped,
//! and the port written out even when it is the scheme's default. Two
//! origins are the same site only when all three parts are equal, so
//! comparing them is plain equality.
//!
//! Origins come from two places: WebKit's `WKSecurityOrigin` of the frame
//! that sent a message ([`Origin::from_parts`]), and addresses read from
//! an import file ([`Origin::parse`]). Neither trusts its input: anything
//! that does not look like a host name or an IP address is refused.

use super::punycode;

/// The longest host name DNS allows.
const HOST_LIMIT: usize = 253;
/// The longest label of a host name DNS allows.
const LABEL_LIMIT: usize = 63;

/// A web origin: scheme, host and port.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Origin {
    scheme: String,
    host: String,
    port: u16,
}

impl Origin {
    /// The origin of `scheme`, `host` and `port` (`0` or `None` for the
    /// scheme's default port, as `WKSecurityOrigin.port` reports it), or
    /// `None` when a part is not well formed.
    pub fn from_parts(scheme: &str, host: &str, port: Option<u16>) -> Option<Origin> {
        let scheme = normalize_scheme(scheme)?;
        let host = normalize_host(host)?;
        let port = match port {
            Some(port) if port != 0 => port,
            _ => default_port(&scheme)?,
        };
        Some(Origin { scheme, host, port })
    }

    /// The origin of an absolute address (`https://user@Example.com:443/a`
    /// gives `https://example.com`), or `None` when it is not one.
    pub fn parse(address: &str) -> Option<Origin> {
        let address = address.trim();
        if address.chars().any(|character| character.is_control()) {
            return None;
        }
        let (scheme, rest) = address.split_once("://")?;
        let authority_end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        // Credentials in an address are never part of its origin.
        let host_and_port = authority
            .rsplit_once('@')
            .map_or(authority, |(_, after)| after);
        let (host, port) = split_host_and_port(host_and_port)?;
        Origin::from_parts(scheme, host, port)
    }

    /// The scheme in lower case.
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    /// The host in lower case ASCII; IPv6 addresses in brackets.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The port, written out even when it is the scheme's default.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Whether this is an https origin, the only kind logins are saved for
    /// and filled into.
    pub fn is_https(&self) -> bool {
        self.scheme == "https"
    }

    /// Whether the port is the scheme's default one.
    pub fn has_default_port(&self) -> bool {
        default_port(&self.scheme) == Some(self.port)
    }

    /// The host as people read it in wong's interface: the ASCII host,
    /// with the port when it is not the default one (`example.com`,
    /// `example.com:8443`). Hosts stay in punycode on purpose, so a
    /// look-alike name cannot pass for the real one.
    pub fn display_host(&self) -> String {
        if self.has_default_port() {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// The origin as the web writes it: `https://example.com`, with the
    /// port only when it is not the default.
    pub fn serialized(&self) -> String {
        format!("{}://{}", self.scheme, self.display_host())
    }

    /// Whether the host is an IP address rather than a name.
    pub fn host_is_ip_address(&self) -> bool {
        is_ip_address(&self.host)
    }
}

/// The default port of the schemes the password manager knows.
pub fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "https" => Some(443),
        "http" => Some(80),
        _ => None,
    }
}

/// The scheme in lower case, or `None` when it is not a URL scheme.
fn normalize_scheme(scheme: &str) -> Option<String> {
    let scheme = scheme.trim().to_ascii_lowercase();
    let mut characters = scheme.chars();
    let first_is_letter = characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase());
    let rest_is_valid = characters.all(|character| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || "+.-".contains(character)
    });
    (first_is_letter && rest_is_valid).then_some(scheme)
}

/// Splits `host:port` (`[::1]:8443` for IPv6). An empty port is the
/// default one.
fn split_host_and_port(host_and_port: &str) -> Option<(&str, Option<u16>)> {
    if host_and_port.starts_with('[') {
        let closing = host_and_port.find(']')?;
        let (host, rest) = host_and_port.split_at(closing + 1);
        return match rest.strip_prefix(':') {
            Some(port) => Some((host, parse_port(port)?)),
            None if rest.is_empty() => Some((host, None)),
            None => None,
        };
    }
    match host_and_port.rsplit_once(':') {
        Some((host, port)) => Some((host, parse_port(port)?)),
        None => Some((host_and_port, None)),
    }
}

/// A port written in an address: `None` inside for an empty one (the
/// default), `None` outside for one that is not a port number.
fn parse_port(port: &str) -> Option<Option<u16>> {
    if port.is_empty() {
        return Some(None);
    }
    if !port.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    match port.parse::<u16>() {
        Ok(0) | Err(_) => None,
        Ok(port) => Some(Some(port)),
    }
}

/// A host in the form origins are compared in, or `None` when it is not a
/// host name or IP address. IPv6 addresses come back in brackets, with or
/// without them on the way in (`WKSecurityOrigin` leaves them out).
fn normalize_host(host: &str) -> Option<String> {
    let host = host.trim();
    if host.starts_with('[') || host.contains(':') {
        return normalize_ipv6(host);
    }
    let lowered = host.to_lowercase();
    let lowered = lowered.strip_suffix('.').unwrap_or(&lowered);
    if lowered.is_empty() || lowered.len() > HOST_LIMIT * 4 {
        return None;
    }
    let mut labels = Vec::new();
    for label in lowered.split('.') {
        labels.push(normalize_label(label)?);
    }
    let joined = labels.join(".");
    (joined.len() <= HOST_LIMIT).then_some(joined)
}

/// One label of a host name: ASCII letters, digits, `-` and `_` (seen in
/// real hosts), or Unicode turned into `xn--` punycode.
fn normalize_label(label: &str) -> Option<String> {
    if label.is_empty() {
        return None;
    }
    let ascii = if label.is_ascii() {
        label.to_string()
    } else {
        if label
            .chars()
            .any(|character| !character.is_alphanumeric() && character != '-')
        {
            return None;
        }
        format!("xn--{}", punycode::encode(label)?)
    };
    let well_formed = ascii.len() <= LABEL_LIMIT
        && ascii.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        });
    well_formed.then_some(ascii)
}

/// The longest IPv6 address text: eight groups with an IPv4 tail.
const IPV6_TEXT_LIMIT: usize = 45;

/// An IPv6 address in brackets and lower case, written as it came, or
/// `None` when it is not a valid IPv6 literal (`std::net::Ipv6Addr`
/// decides; an IPv4 tail such as `::ffff:192.0.2.1` is valid). Checking
/// only the characters let junk through: `https://::1` split as host `:`
/// and port 1, and became host `[:]`.
fn normalize_ipv6(host: &str) -> Option<String> {
    let inner = host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(host);
    let well_formed = inner.len() <= IPV6_TEXT_LIMIT && inner.parse::<std::net::Ipv6Addr>().is_ok();
    well_formed.then(|| format!("[{}]", inner.to_ascii_lowercase()))
}

/// Whether `host` (normalised) is an IPv4 address in dotted form or an
/// IPv6 address in brackets.
fn is_ip_address(host: &str) -> bool {
    if host.starts_with('[') {
        return true;
    }
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() == 4
        && labels.iter().all(|label| {
            !label.is_empty() && label.chars().all(|character| character.is_ascii_digit())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(address: &str) -> Origin {
        Origin::parse(address).unwrap_or_else(|| panic!("{address} should parse"))
    }

    #[test]
    fn addresses_reduce_to_scheme_host_and_port() {
        let parsed = origin("HTTPS://User:Secret@Example.COM./login?next=/#top");
        assert_eq!(parsed.scheme(), "https");
        assert_eq!(parsed.host(), "example.com");
        assert_eq!(parsed.port(), 443);
        assert_eq!(parsed.serialized(), "https://example.com");
    }

    #[test]
    fn the_default_port_is_written_out_and_others_are_kept() {
        assert_eq!(
            origin("https://example.com:443/"),
            origin("https://example.com/")
        );
        assert_ne!(
            origin("https://example.com:8443/"),
            origin("https://example.com/")
        );
        assert_eq!(
            origin("https://example.com:8443").display_host(),
            "example.com:8443"
        );
        assert_eq!(origin("https://example.com:").port(), 443);
    }

    #[test]
    fn parts_from_webkit_take_zero_as_the_default_port() {
        let from_webkit = Origin::from_parts("https", "Example.com", Some(0)).unwrap();
        assert_eq!(from_webkit, origin("https://example.com"));
        let ipv6 = Origin::from_parts("https", "::1", Some(8443)).unwrap();
        assert_eq!(ipv6.host(), "[::1]");
        assert_eq!(ipv6, origin("https://[::1]:8443/"));
        assert!(ipv6.host_is_ip_address());
    }

    #[test]
    fn only_valid_ipv6_literals_are_hosts() {
        for (address, host) in [
            ("https://[::1]/", "[::1]"),
            ("https://[2001:DB8::A]:8443/", "[2001:db8::a]"),
            ("https://[0:0:0:0:0:0:0:1]/", "[0:0:0:0:0:0:0:1]"),
            ("https://[::ffff:192.0.2.1]/", "[::ffff:192.0.2.1]"),
        ] {
            assert_eq!(origin(address).host(), host, "{address}");
        }
        assert_eq!(
            Origin::from_parts("https", "fe80::1", None).map(|origin| origin.host().to_string()),
            Some("[fe80::1]".to_string())
        );
        for address in [
            "https://::1/",
            "https://[:]/",
            "https://[]/",
            "https://[::1::2]/",
            "https://[1:2:3:4:5:6:7:8:9]/",
            "https://[12345::1]/",
            "https://[::1.2.3]/",
            "https://[...]/",
            "https://[fe80::1%25en0]/",
        ] {
            assert_eq!(Origin::parse(address), None, "{address}");
        }
        for host in [":", "::1::", "1.2.3.4:5", "[::1"] {
            assert_eq!(Origin::from_parts("https", host, None), None, "{host}");
        }
    }

    #[test]
    fn unicode_hosts_become_punycode() {
        let unicode = origin("https://Bücher.example/");
        assert_eq!(unicode.host(), "xn--bcher-kva.example");
        assert_eq!(unicode, origin("https://xn--bcher-kva.example"));
    }

    #[test]
    fn a_look_alike_host_is_another_host() {
        let real = origin("https://apple.com");
        let fake = origin("https://\u{430}pple.com");
        assert_eq!(fake.host(), "xn--pple-43d.com");
        assert_ne!(real, fake);
    }

    #[test]
    fn malformed_addresses_are_refused() {
        for address in [
            "example.com",
            "https://",
            "https://exa mple.com/",
            "https://example.com:99999/",
            "https://example.com:0/",
            "https://example.com:443x/",
            "https://exa%6dple.com/",
            "https://a..b/",
            "https://[::1/",
            "https://[::1]x/",
            "https://exam\u{0}ple.com/",
            "1https://example.com/",
            "https://bad\u{2044}slash.example/",
        ] {
            assert_eq!(Origin::parse(address), None, "{address}");
        }
    }

    #[test]
    fn a_backslash_ends_the_host_as_in_browsers() {
        assert_eq!(
            origin("https://example.com\\@evil.example/").host(),
            "example.com"
        );
    }

    #[test]
    fn credentials_never_become_the_host() {
        assert_eq!(
            origin("https://bank.example@evil.example/").host(),
            "evil.example"
        );
    }

    #[test]
    fn only_https_counts_as_https() {
        assert!(origin("https://example.com").is_https());
        assert!(!origin("http://example.com").is_https());
        assert_eq!(origin("http://example.com").port(), 80);
        assert_eq!(
            Origin::parse("ftp://example.com"),
            None,
            "no default port known"
        );
        assert!(Origin::parse("ftp://example.com:21").is_some());
    }

    #[test]
    fn ip_addresses_are_recognised() {
        assert!(origin("https://192.168.1.1").host_is_ip_address());
        assert!(!origin("https://1.example.com").host_is_ip_address());
    }
}
