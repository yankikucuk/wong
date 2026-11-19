//! Which saved logins a page may be offered (project decision 80, 4A and
//! 5A; ADR 0048, "Matching and filling").
//!
//! The rule is deliberately narrow, because the one thing a password
//! manager must never do is hand a password to the wrong site:
//!
//! - the page is https;
//! - the login was saved on exactly the page's origin (scheme, host,
//!   port), or it has "also subdomains" and the page's host lies under
//!   the saved host, on the same scheme and port. The rule only goes
//!   down from the saved host, never up to a parent, so no public suffix
//!   list is needed to keep `evil.github.io` away from `you.github.io`;
//! - the window sees the login: its container's own logins and the
//!   all-containers ones (`LoginMetadata::visible_in`).

use super::login::{LoginMetadata, Place};
use super::origin::Origin;

/// Whether `login` may be offered on a page of `page` in a window in
/// `place`.
pub fn login_matches(login: &LoginMetadata, page: &Origin, place: &Place) -> bool {
    page.is_https() && login.visible_in(place) && origin_matches(login, page)
}

/// The site part of [`login_matches`]: exact origin, or a subdomain when
/// the login allows it.
pub fn origin_matches(login: &LoginMetadata, page: &Origin) -> bool {
    let saved = &login.origin;
    if saved == page {
        return true;
    }
    login.subdomains
        && subdomains_allowed(saved)
        && saved.scheme() == page.scheme()
        && saved.port() == page.port()
        && page
            .host()
            .strip_suffix(saved.host())
            .is_some_and(|prefix| prefix.len() > 1 && prefix.ends_with('.'))
}

/// Whether a login saved on `origin` can also cover subdomains: not for IP
/// addresses (they have none) and not for one-label hosts (`localhost`,
/// or a top-level name a typo could produce).
pub fn subdomains_allowed(origin: &Origin) -> bool {
    !origin.host_is_ip_address() && origin.host().contains('.')
}

/// The logins of `logins` that match, most recently used first, then by
/// user name.
pub fn matching_logins<'a>(
    logins: &'a [LoginMetadata],
    page: &Origin,
    place: &Place,
) -> Vec<&'a LoginMetadata> {
    let mut matches: Vec<&LoginMetadata> = logins
        .iter()
        .filter(|login| login_matches(login, page, place))
        .collect();
    matches.sort_by(|left, right| {
        right
            .last_used
            .cmp(&left.last_used)
            .then_with(|| left.username.cmp(&right.username))
    });
    matches
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::passwords::login::LoginId;

    fn origin(address: &str) -> Origin {
        Origin::parse(address).unwrap()
    }

    fn login(address: &str) -> LoginMetadata {
        LoginMetadata::new(
            LoginId::from_random_bytes([1; 16]),
            origin(address),
            "alice",
            "",
            1,
        )
    }

    fn with_subdomains(address: &str) -> LoginMetadata {
        let mut login = login(address);
        login.subdomains = true;
        login
    }

    fn offered(login: &LoginMetadata, page: &str) -> bool {
        login_matches(login, &origin(page), &Place::Shared)
    }

    #[test]
    fn the_exact_origin_matches() {
        let saved = login("https://example.com/login");
        assert!(offered(&saved, "https://example.com/elsewhere?x=1"));
        assert!(offered(&saved, "https://EXAMPLE.com:443/"));
    }

    #[test]
    fn phishing_look_alikes_get_nothing() {
        let saved = login("https://paypal.com");
        for page in [
            "https://paypa1.com",
            "https://paypal.co",
            "https://paypal.com.evil.example",
            "https://evilpaypal.com",
            "https://paypal-com.example",
            "https://xn--pypal-4ve.com",
            "https://p\u{430}ypal.com",
            "https://paypal.com@evil.example",
        ] {
            assert!(!offered(&saved, page), "{page}");
        }
    }

    #[test]
    fn a_different_port_or_scheme_is_another_site() {
        let saved = login("https://example.com");
        assert!(!offered(&saved, "https://example.com:8443"));
        assert!(!offered(&saved, "http://example.com"));
        let on_port = login("https://example.com:8443");
        assert!(offered(&on_port, "https://example.com:8443/"));
        assert!(!offered(&on_port, "https://example.com/"));
    }

    #[test]
    fn plain_http_pages_never_match_even_a_saved_http_origin() {
        let mut saved = login("https://example.com");
        saved.origin = origin("http://example.com");
        assert!(!offered(&saved, "http://example.com"));
    }

    #[test]
    fn subdomains_match_only_when_allowed_and_only_downwards() {
        assert!(!offered(
            &login("https://example.com"),
            "https://www.example.com"
        ));
        let wide = with_subdomains("https://example.com");
        assert!(offered(&wide, "https://www.example.com"));
        assert!(offered(&wide, "https://a.b.example.com"));
        assert!(offered(&wide, "https://example.com"));
        assert!(!offered(&wide, "https://badexample.com"));
        assert!(!offered(&wide, "https://example.com.evil.example"));
        assert!(!offered(&wide, "https://www.example.com:8443"));
        assert!(!offered(&wide, "http://www.example.com"));

        let child = with_subdomains("https://accounts.example.com");
        assert!(offered(&child, "https://eu.accounts.example.com"));
        assert!(!offered(&child, "https://example.com"));
        assert!(!offered(&child, "https://mail.example.com"));
    }

    #[test]
    fn shared_hosting_neighbours_stay_apart() {
        let mine = with_subdomains("https://me.github.io");
        assert!(!offered(&mine, "https://evil.github.io"));
        assert!(!offered(&mine, "https://github.io"));
        assert!(offered(&mine, "https://docs.me.github.io"));
    }

    #[test]
    fn ip_addresses_and_single_labels_have_no_subdomains() {
        let ip = with_subdomains("https://10.0.0.1");
        assert!(!offered(&ip, "https://1.10.0.0.1"));
        assert!(offered(&ip, "https://10.0.0.1"));
        let single = with_subdomains("https://intranet");
        assert!(!offered(&single, "https://a.intranet"));
    }

    #[test]
    fn idn_hosts_compare_in_punycode() {
        let saved = login("https://bücher.example");
        assert!(offered(&saved, "https://xn--bcher-kva.example/"));
        assert!(!offered(&saved, "https://bucher.example/"));
    }

    #[test]
    fn the_container_scope_is_respected() {
        let mut work = login("https://example.com");
        work.container = "work".to_string();
        let page = origin("https://example.com");
        assert!(login_matches(
            &work,
            &page,
            &Place::Container("work".to_string())
        ));
        assert!(!login_matches(
            &work,
            &page,
            &Place::Container("home".to_string())
        ));
        assert!(!login_matches(&work, &page, &Place::Shared));
        assert!(!login_matches(&work, &page, &Place::Private));
        work.all_containers = true;
        assert!(login_matches(
            &work,
            &page,
            &Place::Container("home".to_string())
        ));
        assert!(login_matches(&work, &page, &Place::Private));
    }

    #[test]
    fn private_windows_may_fill_from_shared_logins() {
        let shared = login("https://example.com");
        assert!(login_matches(
            &shared,
            &origin("https://example.com"),
            &Place::Private
        ));
    }

    #[test]
    fn matches_are_ordered_by_last_use() {
        let mut older = login("https://example.com");
        older.username = "zed".to_string();
        older.last_used = Some(10);
        let mut newer = login("https://example.com");
        newer.username = "amy".to_string();
        newer.last_used = Some(20);
        let mut never = login("https://example.com");
        never.username = "bob".to_string();
        let other = login("https://other.example");
        let logins = vec![older, never, other, newer];
        let names: Vec<&str> =
            matching_logins(&logins, &origin("https://example.com"), &Place::Shared)
                .iter()
                .map(|login| login.username.as_str())
                .collect();
        assert_eq!(names, ["amy", "zed", "bob"]);
    }
}
