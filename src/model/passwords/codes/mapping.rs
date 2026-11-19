//! Which saved login an imported code belongs to (ADR 0049, "Imports").
//!
//! A Bitwarden item carries its code with its login, so nothing needs
//! guessing there. Google Authenticator's export knows only an issuer
//! (`GitHub`) and an account (`alice@example.com`); wong proposes the login
//! they point to and the user confirms every proposal before anything is
//! saved. The rule never guesses silently:
//!
//! - the **issuer** names a login's site *strongly* when it names the
//!   host's registrable label, the label left of the public suffix
//!   ([`registrable_label`]: `github` in `api.github.com`, `example` in
//!   `shop.example.co.uk`), compared in lower case with letters and digits
//!   only (`GitHub` → `github.com`, `Google` → `accounts.google.com`), or
//!   when an issuer written as a domain (`example.com`) is the host's
//!   registrable domain; it names it *weakly* when it only equals another
//!   label of the host (`accounts`, `google` in `google.evil.example`), is
//!   contained in the registrable label, or is a domain with the same
//!   label under another suffix (`github.com` and `github.io`). A weak
//!   match is never proposed on its own (security review L1);
//! - the **account** points to a login when it equals the login's user
//!   name, ignoring case;
//! - a login the issuer names strongly and whose user name does not
//!   differ from the account (or one of them has none) is a **match**;
//! - one match is proposed; several are **ambiguous** and the user picks
//!   one; with only weak issuer matches or the account to go on, the
//!   candidates are ambiguous even when there is one, since nothing ties
//!   the code to that site firmly enough;
//! - a login that already has a code is never proposed for another
//!   (it is not overwritten), and two codes proposed for the same login
//!   both become ambiguous;
//! - nothing found: **unmatched**, which the user may attach to any login
//!   by hand or skip.

use super::CodeEntry;
use crate::model::passwords::login::{LoginId, LoginMetadata};

/// What wong proposes for one imported code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Proposal {
    /// One login, proposed (the user still confirms).
    Match(LoginId),
    /// Several possible logins, or one that only the account name points
    /// to: the user must pick.
    Ambiguous(Vec<LoginId>),
    /// The login it points to already has a code: left alone.
    HasCode(LoginId),
    /// No login found: skipped unless the user attaches it.
    Unmatched,
}

/// The issuer in lower case, letters and digits only.
fn token(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// Public suffixes of two labels that the registrable-label rule knows.
/// wong carries no public suffix list (ADR 0048, 4A rules it out), so this
/// short, built-in list covers the common country second levels; for any
/// other host the last label is taken as the suffix. A host under an
/// unknown two-part suffix (`example.ac.jp`) then names `ac` as its
/// registrable label, which matches no issuer: the code goes to the user
/// as unmatched or ambiguous, never to a wrong login.
const TWO_PART_SUFFIXES: [&str; 24] = [
    "co.uk", "org.uk", "ac.uk", "gov.uk", "com.tr", "org.tr", "gov.tr", "edu.tr", "com.au",
    "net.au", "org.au", "co.nz", "co.jp", "ne.jp", "co.kr", "com.br", "com.cn", "com.mx", "co.in",
    "co.za", "com.sg", "com.hk", "co.il", "com.ar",
];

/// The label left of the public suffix (`github` in `api.github.com`,
/// `example` in `www.example.co.uk`), and its index among the host's
/// labels. A one-label host (`localhost`) is its own registrable label; an
/// IP address has none.
pub fn registrable_label(login: &LoginMetadata) -> Option<(usize, String)> {
    if login.origin.host_is_ip_address() {
        return None;
    }
    let labels: Vec<&str> = login.origin.host().split('.').collect();
    let count = labels.len();
    let last_two = (count >= 2).then(|| format!("{}.{}", labels[count - 2], labels[count - 1]));
    let index = match count {
        0 => return None,
        1 => 0,
        _ if count >= 3
            && last_two.is_some_and(|suffix| TWO_PART_SUFFIXES.contains(&suffix.as_str())) =>
        {
            count - 3
        }
        _ => count - 2,
    };
    Some((index, labels[index].to_string()))
}

/// How firmly an issuer names a login's site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IssuerMatch {
    /// It does not.
    None,
    /// Another label of the host, part of the registrable label, or the
    /// same label under another suffix: never proposed on its own.
    Weak,
    /// The registrable label (or, written as a domain, the registrable
    /// domain).
    Strong,
}

/// How firmly `issuer` names `login`'s host.
pub fn issuer_match(issuer: &str, login: &LoginMetadata) -> IssuerMatch {
    let issuer = issuer.trim().to_ascii_lowercase();
    let Some((index, registrable)) = registrable_label(login) else {
        return IssuerMatch::None;
    };
    let host = login.origin.host();
    let labels: Vec<&str> = host.split('.').collect();
    let registrable_domain = labels[index..].join(".");
    if issuer.contains('.') {
        if issuer == registrable_domain {
            return IssuerMatch::Strong;
        }
        let first = issuer.split('.').next().unwrap_or_default();
        let named = host == issuer
            || host.ends_with(&format!(".{issuer}"))
            || token(first) == token(&registrable);
        return if named {
            IssuerMatch::Weak
        } else {
            IssuerMatch::None
        };
    }
    let wanted = token(&issuer);
    if wanted.is_empty() {
        return IssuerMatch::None;
    }
    if wanted == token(&registrable) {
        return IssuerMatch::Strong;
    }
    // Labels left of the registrable one (`accounts` in
    // `accounts.google.com`) and partial names; never the suffix's labels.
    let in_subdomain = labels[..index].iter().any(|label| token(label) == wanted);
    let partial = wanted.len() >= 3 && token(&registrable).contains(&wanted);
    if in_subdomain || partial {
        IssuerMatch::Weak
    } else {
        IssuerMatch::None
    }
}

/// Whether the code's account and the login's user name are the same.
fn same_account(account: &str, login: &LoginMetadata) -> bool {
    !account.is_empty() && account.trim().eq_ignore_ascii_case(login.username.trim())
}

/// Whether the code and the login have names that could be compared and
/// differ.
fn accounts_conflict(account: &str, login: &LoginMetadata) -> bool {
    !account.trim().is_empty() && !login.username.trim().is_empty() && !same_account(account, login)
}

/// The proposal for one code with `issuer` and `account` among `logins`;
/// `has_code` says which logins have a code already.
pub fn propose(
    issuer: &str,
    account: &str,
    logins: &[LoginMetadata],
    has_code: impl Fn(&LoginId) -> bool,
) -> Proposal {
    let named = |strength: IssuerMatch| -> Vec<&LoginMetadata> {
        logins
            .iter()
            .filter(|login| issuer_match(issuer, login) == strength)
            .filter(|login| !accounts_conflict(account, login))
            .collect()
    };
    let strong = named(IssuerMatch::Strong);
    if let [only] = strong.as_slice() {
        return if has_code(&only.id) {
            Proposal::HasCode(only.id.clone())
        } else {
            Proposal::Match(only.id.clone())
        };
    }
    let candidates: Vec<&LoginMetadata> = if strong.is_empty() {
        let mut weak = named(IssuerMatch::Weak);
        for login in logins.iter().filter(|login| same_account(account, login)) {
            if !weak.iter().any(|seen| seen.id == login.id) {
                weak.push(login);
            }
        }
        weak
    } else {
        strong
    };
    if candidates.is_empty() {
        Proposal::Unmatched
    } else {
        Proposal::Ambiguous(candidates.iter().map(|login| login.id.clone()).collect())
    }
}

/// What the confirmation of a new code warns about (security review L2):
/// the tab its QR code was read from shows another site than the login's,
/// or its issuer does not name the login's site.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SiteCheck {
    pub tab_elsewhere: bool,
    pub issuer_elsewhere: bool,
}

/// Checks a code with `issuer`, about to be added to `login`. `tab` is
/// `None` when the code was not read from a tab, and `Some(None)` when the
/// tab had no web origin (it is then elsewhere).
pub fn check_site(
    login: &LoginMetadata,
    issuer: &str,
    tab: Option<Option<&crate::model::passwords::origin::Origin>>,
) -> SiteCheck {
    let tab_elsewhere = tab.is_some_and(|origin| {
        !origin
            .is_some_and(|origin| crate::model::passwords::matching::origin_matches(login, origin))
    });
    let issuer_elsewhere =
        !issuer.trim().is_empty() && issuer_match(issuer, login) != IssuerMatch::Strong;
    SiteCheck {
        tab_elsewhere,
        issuer_elsewhere,
    }
}

/// The proposals for every code of an import, in order. Two codes that
/// would go to the same login are both made ambiguous.
pub fn propose_all(
    entries: &[CodeEntry],
    logins: &[LoginMetadata],
    has_code: impl Fn(&LoginId) -> bool,
) -> Vec<Proposal> {
    let mut proposals: Vec<Proposal> = entries
        .iter()
        .map(|entry| propose(&entry.issuer, &entry.account, logins, &has_code))
        .collect();
    let matched: Vec<LoginId> = proposals
        .iter()
        .filter_map(|proposal| match proposal {
            Proposal::Match(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    for proposal in &mut proposals {
        if let Proposal::Match(id) = proposal
            && matched.iter().filter(|other| *other == id).count() > 1
        {
            *proposal = Proposal::Ambiguous(vec![id.clone()]);
        }
    }
    proposals
}

/// What the user decided for one code: the login to attach it to, or
/// nothing.
pub type Choice = Option<LoginId>;

/// The choice wong starts the confirmation with: the proposed login for a
/// match, nothing for everything else (the user picks).
pub fn initial_choice(proposal: &Proposal) -> Choice {
    match proposal {
        Proposal::Match(id) => Some(id.clone()),
        _ => None,
    }
}

/// Which codes to save after the user's `choices`: the ones attached to a
/// login that has no code yet and is chosen once. Returns the pairs
/// (index into the entries, login) and how many were left out because the
/// login already has a code or was chosen twice.
pub fn plan_attachments(
    choices: &[Choice],
    has_code: impl Fn(&LoginId) -> bool,
) -> (Vec<(usize, LoginId)>, usize) {
    let mut attach = Vec::new();
    let mut left_out = 0;
    for (index, choice) in choices.iter().enumerate() {
        let Some(login) = choice else {
            continue;
        };
        let chosen_twice = choices
            .iter()
            .filter(|other| other.as_ref() == Some(login))
            .count()
            > 1;
        if has_code(login) || chosen_twice {
            left_out += 1;
        } else {
            attach.push((index, login.clone()));
        }
    }
    (attach, left_out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::passwords::codes::{CodeKey, CodeParameters};
    use crate::model::passwords::origin::Origin;

    fn login(byte: u8, address: &str, username: &str) -> LoginMetadata {
        LoginMetadata::new(
            LoginId::from_random_bytes([byte; 16]),
            Origin::parse(address).unwrap(),
            username,
            "",
            1,
        )
    }

    fn logins() -> Vec<LoginMetadata> {
        vec![
            login(1, "https://github.com", "alice"),
            login(2, "https://accounts.google.com", "alice@gmail.com"),
            login(3, "https://example.com", "bob"),
            login(4, "https://example.com", "carol"),
            login(5, "https://shop.example.org", ""),
        ]
    }

    fn id(byte: u8) -> LoginId {
        LoginId::from_random_bytes([byte; 16])
    }

    fn none(_: &LoginId) -> bool {
        false
    }

    #[test]
    fn issuer_and_account_together_match() {
        let logins = logins();
        assert_eq!(
            propose("GitHub", "alice", &logins, none),
            Proposal::Match(id(1))
        );
        assert_eq!(
            propose("Google", "Alice@Gmail.com", &logins, none),
            Proposal::Match(id(2))
        );
        assert_eq!(
            propose("example.com", "carol", &logins, none),
            Proposal::Match(id(4))
        );
    }

    #[test]
    fn an_issuer_alone_matches_when_no_names_conflict() {
        let logins = logins();
        assert_eq!(propose("GitHub", "", &logins, none), Proposal::Match(id(1)));
        assert_eq!(
            propose("Example Shop", "x", &logins, none),
            Proposal::Unmatched
        );
        // A subdomain label is a weak match: the user picks.
        assert_eq!(
            propose("shop", "anyone", &logins, none),
            Proposal::Ambiguous(vec![id(5)])
        );
        // A different account on the same site is not that login.
        assert_eq!(
            propose("GitHub", "mallory", &logins, none),
            Proposal::Unmatched
        );
    }

    #[test]
    fn several_candidates_are_ambiguous() {
        let logins = logins();
        assert_eq!(
            propose("Example", "", &logins, none),
            Proposal::Ambiguous(vec![id(3), id(4), id(5)])
        );
    }

    #[test]
    fn an_account_alone_is_never_a_match() {
        let logins = logins();
        assert_eq!(
            propose("", "bob", &logins, none),
            Proposal::Ambiguous(vec![id(3)])
        );
        assert_eq!(
            propose("Unknown Co", "alice", &logins, none),
            Proposal::Ambiguous(vec![id(1)])
        );
        assert_eq!(propose("", "", &logins, none), Proposal::Unmatched);
    }

    #[test]
    fn a_login_with_a_code_is_not_given_another() {
        let logins = logins();
        let has = |login: &LoginId| *login == id(1);
        assert_eq!(
            propose("GitHub", "alice", &logins, has),
            Proposal::HasCode(id(1))
        );
    }

    /// Security review L1: only the registrable label names a site
    /// firmly; every other label, a partial name or another suffix is
    /// left to the user.
    #[test]
    fn only_the_registrable_label_is_a_match() {
        let logins = vec![
            login(1, "https://google.evil.example", "alice"),
            login(2, "https://accounts.google.example-login.net", "alice"),
        ];
        assert_eq!(
            propose("Google", "alice", &logins, none),
            Proposal::Ambiguous(vec![id(1), id(2)])
        );
        let google = vec![login(3, "https://accounts.google.com", "alice")];
        assert_eq!(
            propose("Google", "alice", &google, none),
            Proposal::Match(id(3))
        );
        for generic in ["accounts", "login", "com"] {
            let found = propose(generic, "", &google, none);
            assert!(!matches!(found, Proposal::Match(_)), "{generic}: {found:?}");
        }
        assert_eq!(propose("com", "", &google, none), Proposal::Unmatched);
        let io = vec![login(4, "https://github.io", "alice")];
        assert_eq!(
            propose("github.com", "alice", &io, none),
            Proposal::Ambiguous(vec![id(4)])
        );
        let api = vec![login(5, "https://api.github.com", "alice")];
        assert_eq!(
            propose("github.com", "alice", &api, none),
            Proposal::Match(id(5))
        );
        let uk = vec![login(6, "https://www.example.co.uk", "")];
        assert_eq!(propose("Example", "", &uk, none), Proposal::Match(id(6)));
        assert_eq!(propose("co", "", &uk, none), Proposal::Unmatched);
        let local = vec![login(7, "https://localhost:8453", "erin")];
        assert_eq!(
            propose("localhost", "erin", &local, none),
            Proposal::Match(id(7))
        );
        let ip = vec![login(8, "https://127.0.0.1", "erin")];
        assert_eq!(
            propose("127", "erin", &ip, none),
            Proposal::Ambiguous(vec![id(8)]),
            "an address only by the account"
        );
    }

    /// Security review L2: a code read from a tab of another site, or
    /// named for another site, is said before it is saved.
    #[test]
    fn a_code_from_elsewhere_is_flagged() {
        use crate::model::passwords::origin::Origin;
        let github = login(1, "https://github.com", "alice");
        let same = Origin::parse("https://github.com").unwrap();
        let other = Origin::parse("https://evil.example").unwrap();
        assert_eq!(
            check_site(&github, "GitHub", Some(Some(&same))),
            SiteCheck::default()
        );
        assert_eq!(check_site(&github, "GitHub", None), SiteCheck::default());
        assert!(check_site(&github, "GitHub", Some(Some(&other))).tab_elsewhere);
        assert!(check_site(&github, "GitHub", Some(None)).tab_elsewhere);
        assert!(check_site(&github, "Evil", None).issuer_elsewhere);
        assert!(
            !check_site(&github, "", None).issuer_elsewhere,
            "no issuer, nothing to compare"
        );
        let mut covering = login(2, "https://example.com", "alice");
        covering.subdomains = true;
        let sub = Origin::parse("https://accounts.example.com").unwrap();
        assert!(!check_site(&covering, "Example", Some(Some(&sub))).tab_elsewhere);
    }

    #[test]
    fn registrable_labels_follow_the_short_suffix_list() {
        let label =
            |address: &str| registrable_label(&login(1, address, "")).map(|(_, label)| label);
        assert_eq!(label("https://api.github.com").as_deref(), Some("github"));
        assert_eq!(
            label("https://www.example.co.uk").as_deref(),
            Some("example")
        );
        assert_eq!(
            label("https://shop.example.com.tr").as_deref(),
            Some("example")
        );
        assert_eq!(label("https://co.uk").as_deref(), Some("co"));
        assert_eq!(label("https://localhost").as_deref(), Some("localhost"));
        assert_eq!(label("https://10.0.0.1"), None);
    }

    #[test]
    fn look_alike_issuers_do_not_match() {
        let logins = vec![login(1, "https://github.com.evil.example", "alice")];
        assert_eq!(
            propose("github.com", "alice", &logins, none),
            Proposal::Ambiguous(vec![id(1)])
        );
        let logins = vec![login(1, "https://xn--gthub-zsa.com", "alice")];
        assert_eq!(propose("GitHub", "", &logins, none), Proposal::Unmatched);
    }

    fn entry(issuer: &str, account: &str) -> CodeEntry {
        CodeEntry {
            issuer: issuer.to_string(),
            account: account.to_string(),
            parameters: CodeParameters::STEAM,
            key: CodeKey::new(vec![1; 20]).unwrap(),
        }
    }

    #[test]
    fn two_codes_for_one_login_are_both_ambiguous() {
        let logins = logins();
        let proposals = propose_all(
            &[
                entry("GitHub", "alice"),
                entry("GitHub", ""),
                entry("Google", ""),
            ],
            &logins,
            none,
        );
        assert_eq!(
            proposals,
            [
                Proposal::Ambiguous(vec![id(1)]),
                Proposal::Ambiguous(vec![id(1)]),
                Proposal::Match(id(2)),
            ]
        );
        let choices: Vec<Choice> = proposals.iter().map(initial_choice).collect();
        assert_eq!(choices, [None, None, Some(id(2))]);
    }

    #[test]
    fn the_plan_never_overwrites_or_doubles() {
        let has = |login: &LoginId| *login == id(5);
        let choices = vec![Some(id(1)), None, Some(id(5)), Some(id(3)), Some(id(3))];
        let (attach, left_out) = plan_attachments(&choices, has);
        assert_eq!(attach, [(0, id(1))]);
        assert_eq!(left_out, 3);
    }
}
