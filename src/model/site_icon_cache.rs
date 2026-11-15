//! The rules of the site icon cache on disk (decision 55, ADR 0034 step
//! S5): which sites may have their icon kept, what the file is called and
//! which files have to go.
//!
//! An icon on disk says "this site was open here", so the cache holds
//! icons only for sites whose addresses wong already keeps on disk for
//! another reason: bookmarks, and the tabs saved in the session (pinned
//! tabs are among them). History is not such a reason, and private
//! windows keep nothing. When no bookmark and no saved tab is on a site
//! any more, its icon is removed.
//!
//! A file is named by a hash of the site's host, never by the host, so
//! whatever a host looks like it cannot name a path outside the cache's
//! folder.
//!
//! Pure and tested; `services::site_icon_store` does the file work.

use std::collections::BTreeSet;

use super::sha256;

/// Hexadecimal digits of the host's hash used in a file name: 128 bits,
/// far beyond any chance of two hosts sharing a name.
const KEY_LENGTH: usize = 32;

/// What every file in the cache ends with: icons are stored as PNG only.
pub const FILE_EXTENSION: &str = "png";

/// The longest host a name can be made from (the limit of the domain name
/// system); anything longer is not a host.
const MAXIMUM_HOST_LENGTH: usize = 253;

/// The largest side of a stored icon, in pixels: enough for a 32 point
/// icon on a Retina display, the largest wong shows.
pub const MAXIMUM_ICON_PIXELS: usize = 64;

/// The largest file the cache writes or reads. A 64 pixel PNG is a few
/// kilobytes; anything near this is not an icon wong stored.
pub const MAXIMUM_FILE_BYTES: usize = 64 * 1024;

/// The host of a web address, lower case, without user name or port, as
/// the cache knows a site. `None` for anything that is not `http` or
/// `https` (wong's own pages and local files have no site icon).
pub fn host_of(address: &str) -> Option<String> {
    let address = address.trim();
    let rest = strip_prefix_ignoring_case(address, "https://")
        .or_else(|| strip_prefix_ignoring_case(address, "http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_and_port = authority.rsplit('@').next()?;
    let host = match host_and_port.strip_prefix('[') {
        // An IPv6 address keeps its brackets and its colons.
        Some(bracketed) => {
            let end = bracketed.find(']')?;
            &host_and_port[..end + 2]
        }
        None => host_and_port.split(':').next()?,
    };
    normalized_host(host)
}

/// `host` as the cache compares hosts: lower case, without a trailing
/// dot. `None` when it is empty or too long to be a host.
pub fn normalized_host(host: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.').to_lowercase();
    (!host.is_empty() && host.len() <= MAXIMUM_HOST_LENGTH).then_some(host)
}

fn strip_prefix_ignoring_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let start = text.get(..prefix.len())?;
    start
        .eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// The name of the file that holds `host`'s icon: the start of the SHA-256
/// of the normalised host, in hexadecimal, and `.png`. The name is made of
/// hexadecimal digits and one dot whatever the host contains. `None` when
/// `host` is not a host.
pub fn file_name(host: &str) -> Option<String> {
    let host = normalized_host(host)?;
    let hash = sha256::hex_digest(host.as_bytes());
    Some(format!("{}.{FILE_EXTENSION}", &hash[..KEY_LENGTH]))
}

/// The hosts whose icons may be on disk: the sites of `bookmarks` and of
/// the tabs saved in the session (`session_tabs`, pinned tabs included).
/// Both are lists of addresses that are on disk already.
pub fn cacheable_hosts<'a>(
    bookmarks: impl IntoIterator<Item = &'a str>,
    session_tabs: impl IntoIterator<Item = &'a str>,
) -> BTreeSet<String> {
    bookmarks
        .into_iter()
        .chain(session_tabs)
        .filter_map(host_of)
        .collect()
}

/// Whether `host`'s icon may be written to disk, given the hosts from
/// [`cacheable_hosts`].
pub fn may_cache(host: &str, cacheable: &BTreeSet<String>) -> bool {
    normalized_host(host).is_some_and(|host| cacheable.contains(&host))
}

/// The files in the cache's folder that have to be removed: every file
/// (`present`, by name) that is not the icon of one of the `cacheable`
/// hosts. That covers icons of sites no bookmark or saved tab uses any
/// more, and anything else that found its way into the folder.
pub fn stale_files(present: &[String], cacheable: &BTreeSet<String>) -> Vec<String> {
    let wanted: BTreeSet<String> = cacheable
        .iter()
        .filter_map(|host| file_name(host))
        .collect();
    present
        .iter()
        .filter(|name| !wanted.contains(*name))
        .cloned()
        .collect()
}

/// Whether `bytes` begin like a PNG file: the only format the cache
/// stores, checked again whenever a file is read back.
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// Whether `bytes` are something the cache may write or hand out: a PNG
/// of at most [`MAXIMUM_FILE_BYTES`].
pub fn is_storable(bytes: &[u8]) -> bool {
    is_png(bytes) && bytes.len() <= MAXIMUM_FILE_BYTES
}

/// The side, in pixels, an icon is stored at: its own largest side, at
/// most [`MAXIMUM_ICON_PIXELS`] and at least one pixel. Small icons are
/// not blown up; large ones are scaled down.
pub fn stored_side(largest_side: usize) -> usize {
    largest_side.clamp(1, MAXIMUM_ICON_PIXELS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosts(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|host| (*host).to_string()).collect()
    }

    #[test]
    fn hosts_are_read_from_web_addresses_only() {
        assert_eq!(
            host_of("https://www.Example.org/a?b#c").as_deref(),
            Some("www.example.org")
        );
        assert_eq!(
            host_of("HTTP://user:secret@example.org:8080/").as_deref(),
            Some("example.org")
        );
        assert_eq!(
            host_of("https://example.org.").as_deref(),
            Some("example.org")
        );
        assert_eq!(host_of("https://[::1]:8080/x").as_deref(), Some("[::1]"));
        assert_eq!(host_of("wong://start/"), None);
        assert_eq!(host_of("file:///Users/someone/page.html"), None);
        assert_eq!(host_of("https:///nothing"), None);
        assert_eq!(host_of("example.org"), None);
    }

    #[test]
    fn a_file_name_is_a_hash_and_never_a_path() {
        let name = file_name("example.org").unwrap();
        assert_eq!(name, "bfabc37432958b063360d3ad6461c9c4.png");
        for host in [
            "../../../etc/passwd",
            "../..",
            "a/b",
            "a\\b",
            "evil.example/../../x",
            ".hidden",
            "host\0name",
        ] {
            let name = file_name(host).unwrap();
            let (key, extension) = name.split_once('.').unwrap();
            assert_eq!(extension, FILE_EXTENSION);
            assert_eq!(key.len(), KEY_LENGTH);
            assert!(key.chars().all(|digit| digit.is_ascii_hexdigit()));
        }
        // Dots alone are no host at all.
        assert_eq!(file_name(".."), None);
    }

    #[test]
    fn the_same_host_has_one_name_however_it_is_written() {
        assert_eq!(file_name("Example.ORG."), file_name("example.org"));
        assert_ne!(file_name("example.org"), file_name("www.example.org"));
        assert_eq!(file_name(""), None);
        assert_eq!(file_name(" . "), None);
        assert_eq!(file_name(&"a".repeat(254)), None);
    }

    #[test]
    fn only_bookmarks_and_saved_tabs_make_a_host_cacheable() {
        let cacheable = cacheable_hosts(
            ["https://docs.example.org/guide", "wong://bookmarks/"],
            ["https://mail.example.com/inbox", "file:///tmp/a.html"],
        );
        assert_eq!(cacheable, hosts(&["docs.example.org", "mail.example.com"]));
        assert!(may_cache("docs.example.org", &cacheable));
        assert!(may_cache("Mail.Example.com.", &cacheable));
        // A site that was only visited is in neither list.
        assert!(!may_cache("visited.example.net", &cacheable));
        // Another host of a cacheable site is still another host.
        assert!(!may_cache("example.org", &cacheable));
        assert!(!may_cache("", &cacheable));
    }

    #[test]
    fn nothing_is_cacheable_without_bookmarks_and_saved_tabs() {
        let none: [&str; 0] = [];
        let cacheable = cacheable_hosts(none, none);
        assert!(cacheable.is_empty());
        assert!(!may_cache("example.org", &cacheable));
    }

    #[test]
    fn pruning_removes_what_no_bookmark_or_tab_uses() {
        let kept = file_name("kept.example.org").unwrap();
        let closed = file_name("closed.example.org").unwrap();
        let present = vec![
            kept.clone(),
            closed.clone(),
            "notes.txt".to_string(),
            ".partial".to_string(),
        ];
        assert_eq!(
            stale_files(&present, &hosts(&["kept.example.org", "new.example.org"])),
            [
                closed.clone(),
                "notes.txt".to_string(),
                ".partial".to_string()
            ]
        );
        // With nothing cacheable every file goes.
        assert_eq!(stale_files(&present, &BTreeSet::new()), present);
        assert!(stale_files(&[], &hosts(&["kept.example.org"])).is_empty());
    }

    #[test]
    fn only_small_png_files_are_stored() {
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        assert!(is_storable(&png));
        assert!(!is_storable(b"GIF89a"));
        assert!(!is_storable(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"));
        assert!(!is_storable(b""));
        let mut large = png.clone();
        large.resize(MAXIMUM_FILE_BYTES + 1, 0);
        assert!(!is_storable(&large));
    }

    #[test]
    fn icons_are_stored_at_their_own_size_up_to_the_cap() {
        assert_eq!(stored_side(16), 16);
        assert_eq!(stored_side(64), 64);
        assert_eq!(stored_side(512), MAXIMUM_ICON_PIXELS);
        assert_eq!(stored_side(0), 1);
    }
}
