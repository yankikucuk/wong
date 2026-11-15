//! Turns whatever the user typed into the address field into a URL to load.
//!
//! This module is pure Rust with no AppKit dependency so it can be unit tested
//! without a running application. The rules follow what people expect from
//! Safari's unified field: anything that looks like an address is opened,
//! everything else becomes a search on the chosen engine (DuckDuckGo by
//! default, decisions 7 and 32 in the project rules).
//!
//! Local files open too (decision 48): `file://` addresses, and paths that
//! start with `/` or `~/`, which become `file://` addresses. They are never
//! turned into a search, so a file's path is not sent anywhere.

use crate::model::search_engine::SearchEngines;

/// Schemes the address field opens as-is (`wong://` is wong's own pages,
/// `file://` local files). Other schemes (`javascript:`, custom app
/// schemes) are deliberately treated as search text so a pasted string can
/// never run script.
const ALLOWED_SCHEMES: [&str; 5] = ["https://", "http://", "about:", "wong://", "file://"];

/// Resolves address field input into the URL string the web view should load.
///
/// Returns `None` for empty or whitespace-only input.
///
/// ```text
/// "apple.com"            -> "https://apple.com"
/// "localhost:8080/app"   -> "http://localhost:8080/app"
/// "rust ownership rules" -> "https://duckduckgo.com/?q=rust%20ownership%20rules"
/// "w rust"               -> the engine with the keyword "w", searching for "rust"
/// ```
pub fn resolve(input: &str, engines: &SearchEngines) -> Option<String> {
    let home = std::env::var("HOME").ok();
    resolve_with_home(input, engines, home.as_deref())
}

/// `resolve`, with the home folder `~/` stands for passed in (tests).
fn resolve_with_home(input: &str, engines: &SearchEngines, home: Option<&str>) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(path) = local_path(trimmed, home) {
        return Some(file_address(&path));
    }

    let lowercase = trimmed.to_ascii_lowercase();
    if ALLOWED_SCHEMES
        .iter()
        .any(|scheme| lowercase.starts_with(scheme))
    {
        return Some(trimmed.to_string());
    }

    if trimmed.contains(char::is_whitespace) {
        return Some(engines.plan(trimmed).url);
    }

    let host = host_part(trimmed);
    if is_local_host(host) {
        return Some(format!("http://{trimmed}"));
    }
    if looks_like_domain(host) {
        return Some(format!("https://{trimmed}"));
    }

    Some(engines.plan(trimmed).url)
}

/// The absolute path a typed `/path` or `~/path` means, if it is one.
fn local_path(input: &str, home: Option<&str>) -> Option<String> {
    if input.starts_with('/') && !input.starts_with("//") {
        return Some(input.to_string());
    }
    let rest = input.strip_prefix("~/")?;
    let home = home?.trim_end_matches('/');
    Some(format!("{home}/{rest}"))
}

/// A `file://` address for an absolute `path`, with every byte outside
/// RFC 3986's unreserved set and `/` percent-encoded.
pub fn file_address(path: &str) -> String {
    let encoded: String = path
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect();
    format!("file://{encoded}")
}

/// Whether `input` would open as an address rather than become a search
/// (the same rules as `resolve`). The address field skips command
/// suggestions for addresses.
pub fn looks_like_address(input: &str) -> bool {
    let trimmed = input.trim();
    if trimmed.starts_with('/') || trimmed.starts_with("~/") {
        return true;
    }
    if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
        return false;
    }
    let lowercase = trimmed.to_ascii_lowercase();
    if ALLOWED_SCHEMES
        .iter()
        .any(|scheme| lowercase.starts_with(scheme))
    {
        return true;
    }
    let host = host_part(trimmed);
    is_local_host(host) || looks_like_domain(host)
}

/// Returns the host (with an optional port) of a scheme-less address, that is
/// everything before the first `/`, `?` or `#`.
fn host_part(address: &str) -> &str {
    address.split(['/', '?', '#']).next().unwrap_or(address)
}

/// Splits `host:port` and returns only the host. A port must be all digits;
/// otherwise the whole string is returned so it fails the domain check.
fn strip_port(host_with_port: &str) -> &str {
    match host_with_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => host_with_port,
    }
}

/// Local development hosts are opened over plain HTTP because they rarely
/// have certificates.
fn is_local_host(host_with_port: &str) -> bool {
    let host = strip_port(host_with_port);
    host.eq_ignore_ascii_case("localhost") || is_ipv4(host)
}

fn is_ipv4(host: &str) -> bool {
    let octets: Vec<&str> = host.split('.').collect();
    octets.len() == 4 && octets.iter().all(|octet| octet.parse::<u8>().is_ok())
}

/// A domain needs at least one dot, labels made of letters, digits and
/// hyphens, and an alphabetic top-level label of two or more characters.
/// Non-ASCII letters are allowed so internationalised domains (`çiçek.com.tr`)
/// open directly.
fn looks_like_domain(host_with_port: &str) -> bool {
    let host = strip_port(host_with_port);
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }

    let labels_are_valid = labels.iter().all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_alphanumeric() || c == '-')
    });
    let top_level = labels.last().copied().unwrap_or_default();
    let top_level_is_valid =
        top_level.chars().count() >= 2 && top_level.chars().all(char::is_alphabetic);

    labels_are_valid && top_level_is_valid
}

/// How the address field shows `address` while it is not being edited
/// (decision 43, like Arc and Safari): web pages by their host without
/// "www.", everything else (wong's own pages, `about:`) in full. Clicking
/// the field shows the full address again.
pub fn display_form(address: &str) -> String {
    if let Some(path) = address.strip_prefix("file://") {
        return file_name(path);
    }
    let Some(rest) = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))
    else {
        return address.to_string();
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('@')
        .next()
        .unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    if host.is_empty() {
        address.to_string()
    } else {
        host.to_string()
    }
}

/// The last part of a `file://` address's path, percent-decoded: what the
/// address field shows for a local file.
fn file_name(path: &str) -> String {
    let last = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    let bytes = last.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes.get(index + 1..index + 3).and_then(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        });
        match (bytes[index], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    let name = String::from_utf8_lossy(&decoded).into_owned();
    if name.is_empty() {
        "/".to_string()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn web_addresses_show_their_host() {
        use super::display_form;
        assert_eq!(
            display_form("https://www.example.com/a/b?c#d"),
            "example.com"
        );
        assert_eq!(display_form("http://news.example.org"), "news.example.org");
        assert_eq!(
            display_form("https://user@host.example:8443/x"),
            "host.example:8443"
        );
        assert_eq!(display_form("wong://history"), "wong://history");
        assert_eq!(display_form("about:blank"), "about:blank");
        assert_eq!(display_form(""), "");
    }

    use super::*;

    const SEARCH_URL_PREFIX: &str = "https://duckduckgo.com/?q=";

    fn resolve(input: &str) -> Option<String> {
        super::resolve(input, &SearchEngines::default())
    }

    #[test]
    fn empty_input_resolves_to_nothing() {
        assert_eq!(resolve(""), None);
        assert_eq!(resolve("   "), None);
    }

    #[test]
    fn full_urls_are_kept() {
        assert_eq!(
            resolve("https://apple.com/mac"),
            Some("https://apple.com/mac".into())
        );
        assert_eq!(
            resolve("HTTP://example.org"),
            Some("HTTP://example.org".into())
        );
        assert_eq!(resolve("about:blank"), Some("about:blank".into()));
        assert_eq!(resolve("wong://history"), Some("wong://history".into()));
    }

    #[test]
    fn bare_domains_get_https() {
        assert_eq!(resolve("apple.com"), Some("https://apple.com".into()));
        assert_eq!(
            resolve("news.ycombinator.com/item?id=1"),
            Some("https://news.ycombinator.com/item?id=1".into())
        );
        assert_eq!(
            resolve("example.com:8443"),
            Some("https://example.com:8443".into())
        );
        assert_eq!(resolve("çiçek.com.tr"), Some("https://çiçek.com.tr".into()));
    }

    #[test]
    fn local_hosts_get_http() {
        assert_eq!(resolve("localhost"), Some("http://localhost".into()));
        assert_eq!(
            resolve("localhost:3000/app"),
            Some("http://localhost:3000/app".into())
        );
        assert_eq!(
            resolve("192.168.1.10:8080"),
            Some("http://192.168.1.10:8080".into())
        );
    }

    #[test]
    fn free_text_becomes_a_search() {
        assert_eq!(
            resolve("rust ownership"),
            Some("https://duckduckgo.com/?q=rust%20ownership".into())
        );
        assert_eq!(
            resolve("wong"),
            Some("https://duckduckgo.com/?q=wong".into())
        );
        assert_eq!(resolve("1.5"), Some("https://duckduckgo.com/?q=1.5".into()));
        assert_eq!(
            resolve("a&b=c"),
            Some("https://duckduckgo.com/?q=a%26b%3Dc".into())
        );
    }

    #[test]
    fn dangerous_schemes_are_searched_not_opened() {
        let resolved = resolve("javascript:alert(1)").unwrap();
        assert!(resolved.starts_with(SEARCH_URL_PREFIX));
    }

    #[test]
    fn a_keyword_before_the_words_picks_its_engine() {
        let mut engines = SearchEngines::default();
        engines
            .add("Wiki", "https://wiki.example/?search=%s", "w")
            .expect("a valid engine");
        assert_eq!(
            super::resolve("w tab sleeping", &engines),
            Some("https://wiki.example/?search=tab%20sleeping".into())
        );
        // An address stays an address, and one word stays a search.
        assert_eq!(
            super::resolve("w.example", &engines),
            Some("https://w.example".into())
        );
        assert_eq!(
            super::resolve("w", &engines),
            Some(format!("{SEARCH_URL_PREFIX}w"))
        );
    }

    #[test]
    fn local_files_open_and_are_never_searched() {
        let engine = &SearchEngines::default();
        assert_eq!(
            resolve("file:///Users/a/notes.html"),
            Some("file:///Users/a/notes.html".into())
        );
        assert_eq!(
            resolve_with_home("/Users/a/My Notes/ü.json", engine, None),
            Some("file:///Users/a/My%20Notes/%C3%BC.json".into())
        );
        assert_eq!(
            resolve_with_home("~/Desktop/a.html", engine, Some("/Users/a/")),
            Some("file:///Users/a/Desktop/a.html".into())
        );
        // Without a home folder `~/` cannot be a path, and stays a search.
        assert!(
            resolve_with_home("~/x", engine, None)
                .unwrap()
                .starts_with(SEARCH_URL_PREFIX)
        );
        assert!(looks_like_address("/tmp/a.json"));
    }

    #[test]
    fn local_files_show_their_name() {
        assert_eq!(
            display_form("file:///Users/a/My%20Notes/%C3%BC.json"),
            "ü.json"
        );
        assert_eq!(display_form("file:///"), "/");
    }

    #[test]
    fn turkish_text_is_encoded_as_utf8() {
        assert_eq!(
            resolve("ığ ş").unwrap(),
            "https://duckduckgo.com/?q=%C4%B1%C4%9F%20%C5%9F"
        );
    }

    #[test]
    fn addresses_are_told_from_searches() {
        assert!(looks_like_address("apple.com"));
        assert!(looks_like_address("https://x"));
        assert!(looks_like_address("localhost:8080"));
        assert!(!looks_like_address("new tab"));
        assert!(!looks_like_address("settings"));
        assert!(!looks_like_address("   "));
    }
}
