//! What the bar offers after a login form was submitted (project decision
//! 80, 5A and 6A; ADR 0048, "Save or update").
//!
//! [`decide`] is the whole rule, pure: it gets the submission, the logins
//! the store lists, the "Never" list and a way to compare the typed
//! password with a stored one, and says whether to offer Save, Update or
//! nothing. The comparison reads a stored password inside wong only; it
//! shows nothing, so it does not go through the lock.

use super::login::{LoginId, LoginMetadata, Place};
use super::never_list::NeverList;
use super::origin::Origin;
use super::secret::Secret;

/// A login form the user submitted, as the frame's origin and the
/// script's report give it.
#[derive(Debug)]
pub struct Submission {
    /// From `WKScriptMessage.frameInfo`, never from the page.
    pub origin: Origin,
    /// As typed; trimmed before it is compared.
    pub username: String,
    /// As typed; empty when the field was.
    pub password: Secret,
    /// Where the form posts, when it says (`<form action>`); `None` for
    /// script-driven logins.
    pub action: Option<String>,
    /// The password is the one wong generated and filled into this form
    /// (a pending offer, ADR 0048 "Phase 2: the generator"). The "Never"
    /// list does not silence it: the user asked for a new password here,
    /// and without the bar it would be lost.
    pub generated: bool,
}

/// What the bar does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// "Save password for <host>?"
    Save,
    /// "Update password?" for the login with this id.
    Update(LoginId),
    /// No bar, and why.
    Nothing(Quiet),
}

/// Why no bar shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quiet {
    /// Private windows never save (6A).
    PrivateWindow,
    /// Only https pages are saved from.
    NotHttps,
    /// The form posts its password over plain http.
    InsecureAction,
    /// Nothing typed in the password field.
    EmptyPassword,
    /// The user said "Never" for this site in this container.
    NeverForSite,
    /// That login is saved already, with this password.
    AlreadySaved,
}

/// The offer for `submission` made in `place`. `logins` is what the store
/// lists, `never` the "Never" list, and `same_password` tells whether a
/// stored login's password equals the one typed (`false` when it cannot
/// be read, so the user is asked rather than left with a stale one).
pub fn decide(
    submission: &Submission,
    place: &Place,
    logins: &[LoginMetadata],
    never: &NeverList,
    mut same_password: impl FnMut(&LoginMetadata) -> bool,
) -> Offer {
    let Some(container) = place.container_key() else {
        return Offer::Nothing(Quiet::PrivateWindow);
    };
    if !submission.origin.is_https() {
        return Offer::Nothing(Quiet::NotHttps);
    }
    if posts_over_plain_http(submission.action.as_deref()) {
        return Offer::Nothing(Quiet::InsecureAction);
    }
    if submission.password.is_empty() {
        return Offer::Nothing(Quiet::EmptyPassword);
    }
    if !submission.generated && never.contains(container, &submission.origin) {
        return Offer::Nothing(Quiet::NeverForSite);
    }
    match existing_login(submission, place, logins) {
        Some(login) if same_password(login) => Offer::Nothing(Quiet::AlreadySaved),
        Some(login) => Offer::Update(login.id.clone()),
        None => Offer::Save,
    }
}

/// The saved login the submission is for: same origin, same user name,
/// seen in this place. One saved in this very container is preferred over
/// an all-containers one.
fn existing_login<'a>(
    submission: &Submission,
    place: &Place,
    logins: &'a [LoginMetadata],
) -> Option<&'a LoginMetadata> {
    let username = submission.username.trim();
    let candidates: Vec<&LoginMetadata> = logins
        .iter()
        .filter(|login| {
            login.origin == submission.origin
                && login.username == username
                && login.visible_in(place)
        })
        .collect();
    candidates
        .iter()
        .find(|login| login.saved_in(place))
        .or_else(|| candidates.first())
        .copied()
}

/// Whether a form's action sends to a plain `http:` address.
///
/// The scheme is read the way a browser's URL parser reads it (WHATWG
/// URL): leading C0 control characters and spaces are dropped, and ASCII
/// tab, line feed and carriage return are removed wherever they are, so
/// `"\u{1}http:"` and `"ht\ttp:"` both post over http. Leading Unicode
/// white space is dropped too, as before: a browser would read such an
/// action as a relative address, and treating it as http only keeps
/// quiet where it need not, never the other way round.
fn posts_over_plain_http(action: Option<&str>) -> bool {
    action.is_some_and(|action| {
        let scheme: String = action
            .trim_start_matches(|character: char| character <= ' ' || character.is_whitespace())
            .chars()
            .filter(|character| !matches!(character, '\t' | '\n' | '\r'))
            .take(5)
            .collect();
        scheme.eq_ignore_ascii_case("http:")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(address: &str) -> Origin {
        Origin::parse(address).unwrap()
    }

    fn submission(address: &str, username: &str, password: &str) -> Submission {
        Submission {
            origin: origin(address),
            username: username.to_string(),
            password: Secret::new(password.to_string()),
            action: None,
            generated: false,
        }
    }

    fn saved(byte: u8, address: &str, username: &str, container: &str) -> LoginMetadata {
        LoginMetadata::new(
            LoginId::from_random_bytes([byte; 16]),
            origin(address),
            username,
            container,
            1,
        )
    }

    fn never_same(_: &LoginMetadata) -> bool {
        false
    }

    #[test]
    fn a_new_login_is_offered_for_saving() {
        let offer = decide(
            &submission("https://example.com", "alice", "fake-pass"),
            &Place::Shared,
            &[],
            &NeverList::default(),
            never_same,
        );
        assert_eq!(offer, Offer::Save);
    }

    #[test]
    fn private_windows_never_offer() {
        let offer = decide(
            &submission("https://example.com", "alice", "fake-pass"),
            &Place::Private,
            &[],
            &NeverList::default(),
            never_same,
        );
        assert_eq!(offer, Offer::Nothing(Quiet::PrivateWindow));
    }

    #[test]
    fn http_pages_empty_passwords_and_http_actions_are_quiet() {
        let never = NeverList::default();
        let plain = decide(
            &submission("http://example.com", "alice", "fake-pass"),
            &Place::Shared,
            &[],
            &never,
            never_same,
        );
        assert_eq!(plain, Offer::Nothing(Quiet::NotHttps));
        let empty = decide(
            &submission("https://example.com", "alice", ""),
            &Place::Shared,
            &[],
            &never,
            never_same,
        );
        assert_eq!(empty, Offer::Nothing(Quiet::EmptyPassword));
        let mut posting = submission("https://example.com", "alice", "fake-pass");
        posting.action = Some(" HTTP://collector.example/login".to_string());
        let posted = decide(&posting, &Place::Shared, &[], &never, never_same);
        assert_eq!(posted, Offer::Nothing(Quiet::InsecureAction));
        posting.action = Some("/login".to_string());
        assert_eq!(
            decide(&posting, &Place::Shared, &[], &never, never_same),
            Offer::Save
        );
    }

    #[test]
    fn an_action_is_read_for_http_as_a_browser_reads_it() {
        for action in [
            "http://collector.example/login",
            " HTTP://collector.example/login",
            "\u{1}http://collector.example/login",
            "\u{0}\u{1f} \thttp://collector.example/login",
            "ht\ttp://collector.example/login",
            "h\nt\rtp\t:collector.example",
            "\n\r\tHtTp:\t//collector.example",
            "\u{a0}http://collector.example/login",
        ] {
            assert!(posts_over_plain_http(Some(action)), "{action:?}");
        }
        for action in [
            "https://example.com/login",
            "ht\ttps://example.com/login",
            "/login",
            "http",
            "ht\u{1}tp://collector.example/login",
            "",
        ] {
            assert!(!posts_over_plain_http(Some(action)), "{action:?}");
        }
        assert!(!posts_over_plain_http(None));
    }

    #[test]
    fn never_silences_the_site_in_its_container_only() {
        let mut never = NeverList::default();
        never.add("work", &origin("https://example.com"));
        let typed = submission("https://example.com", "alice", "fake-pass");
        assert_eq!(
            decide(
                &typed,
                &Place::Container("work".to_string()),
                &[],
                &never,
                never_same
            ),
            Offer::Nothing(Quiet::NeverForSite)
        );
        assert_eq!(
            decide(&typed, &Place::Shared, &[], &never, never_same),
            Offer::Save
        );
    }

    #[test]
    fn a_generated_password_is_offered_even_on_a_never_site() {
        let mut never = NeverList::default();
        never.add("", &origin("https://example.com"));
        let mut generated = submission("https://example.com", "alice", "fake-generated");
        generated.generated = true;
        assert_eq!(
            decide(&generated, &Place::Shared, &[], &never, never_same),
            Offer::Save
        );
        assert_eq!(
            decide(&generated, &Place::Private, &[], &never, never_same),
            Offer::Nothing(Quiet::PrivateWindow),
            "but never in a private window"
        );
    }

    #[test]
    fn a_changed_password_offers_an_update() {
        let existing = saved(1, "https://example.com", "alice", "");
        let offer = decide(
            &submission("https://example.com", "alice", "fake-new"),
            &Place::Shared,
            std::slice::from_ref(&existing),
            &NeverList::default(),
            never_same,
        );
        assert_eq!(offer, Offer::Update(existing.id));
    }

    #[test]
    fn the_same_password_again_offers_nothing() {
        let existing = saved(1, "https://example.com", "alice", "");
        let offer = decide(
            &submission("https://example.com", "alice", "fake-pass"),
            &Place::Shared,
            &[existing],
            &NeverList::default(),
            |_| true,
        );
        assert_eq!(offer, Offer::Nothing(Quiet::AlreadySaved));
    }

    #[test]
    fn another_user_name_or_site_is_a_new_login() {
        let existing = saved(1, "https://example.com", "alice", "");
        let logins = [existing];
        let never = NeverList::default();
        for typed in [
            submission("https://example.com", "bob", "fake-pass"),
            submission("https://www.example.com", "alice", "fake-pass"),
            submission("https://example.com:8443", "alice", "fake-pass"),
        ] {
            assert_eq!(
                decide(&typed, &Place::Shared, &logins, &never, never_same),
                Offer::Save
            );
        }
    }

    #[test]
    fn a_login_of_another_container_is_not_updated() {
        let work = saved(1, "https://example.com", "alice", "work");
        let offer = decide(
            &submission("https://example.com", "alice", "fake-new"),
            &Place::Container("home".to_string()),
            &[work],
            &NeverList::default(),
            never_same,
        );
        assert_eq!(offer, Offer::Save);
    }

    #[test]
    fn the_containers_own_login_wins_over_an_all_containers_one() {
        let mut everywhere = saved(1, "https://example.com", "alice", "");
        everywhere.all_containers = true;
        let own = saved(2, "https://example.com", "alice", "work");
        let place = Place::Container("work".to_string());
        let offer = decide(
            &submission("https://example.com", "alice", "fake-new"),
            &place,
            &[everywhere.clone(), own.clone()],
            &NeverList::default(),
            never_same,
        );
        assert_eq!(offer, Offer::Update(own.id));
        let only_everywhere = decide(
            &submission("https://example.com", "alice", "fake-new"),
            &place,
            &[everywhere.clone()],
            &NeverList::default(),
            never_same,
        );
        assert_eq!(only_everywhere, Offer::Update(everywhere.id));
    }

    #[test]
    fn user_names_are_compared_trimmed() {
        let existing = saved(1, "https://example.com", "alice", "");
        let offer = decide(
            &submission("https://example.com", "  alice ", "fake-new"),
            &Place::Shared,
            std::slice::from_ref(&existing),
            &NeverList::default(),
            never_same,
        );
        assert_eq!(offer, Offer::Update(existing.id));
    }
}
