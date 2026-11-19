//! Which saved login an imported code belongs to (ADR 0049, "Imports").
//!
//! A Bitwarden item carries its code with its login, so nothing needs
//! guessing there. Google Authenticator's export knows only an issuer
//! (`GitHub`) and an account (`alice@example.com`); wong proposes the login
//! they point to and the user confirms every proposal before anything is
//! saved. The rule never guesses silently:
//!
//! - the **issuer** points to a login when it names the login's host: the
//!   issuer, in lower case with only its letters and digits, equals one of
//!   the host's labels (`GitHub` → `github.com`, `Google` →
//!   `accounts.google.com`), or the issuer is itself the host or a parent
//!   of it (`example.com`);
//! - the **account** points to a login when it equals the login's user
//!   name, ignoring case;
//! - a login both point to is a **match**; when the issuer points to a
//!   login and the code or the login has no name to compare, that is a
//!   match too; two names that differ are not;
//! - one match is proposed; several are **ambiguous** and the user picks
//!   one; with only the account to go on (no issuer, or one that names no
//!   saved host) the candidates are ambiguous even when there is one,
//!   since nothing ties the code to that site;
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

/// Whether `issuer` names `login`'s host.
pub fn issuer_names_host(issuer: &str, login: &LoginMetadata) -> bool {
    let host = login.origin.host();
    let issuer = issuer.trim().to_ascii_lowercase();
    if issuer.contains('.') {
        return host == issuer || host.ends_with(&format!(".{issuer}"));
    }
    let wanted = token(&issuer);
    !wanted.is_empty() && host.split('.').any(|label| token(label) == wanted)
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
    let by_issuer: Vec<&LoginMetadata> = logins
        .iter()
        .filter(|login| issuer_names_host(issuer, login))
        .filter(|login| !accounts_conflict(account, login))
        .collect();
    let candidates: Vec<&LoginMetadata> = if by_issuer.is_empty() {
        logins
            .iter()
            .filter(|login| same_account(account, login))
            .collect()
    } else {
        by_issuer.clone()
    };
    let ids: Vec<LoginId> = candidates.iter().map(|login| login.id.clone()).collect();
    match (by_issuer.len(), ids.as_slice()) {
        (_, []) => Proposal::Unmatched,
        (1, [only]) if has_code(only) => Proposal::HasCode(only.clone()),
        (1, [only]) => Proposal::Match(only.clone()),
        _ => Proposal::Ambiguous(ids),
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
        assert_eq!(
            propose("shop", "anyone", &logins, none),
            Proposal::Match(id(5))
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
