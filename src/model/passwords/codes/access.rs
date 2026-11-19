//! Which authentication a code read needs (decision 82, 4C), and the one
//! exception: the copy right after a password fill (decision 83). ADR
//! 0049, "The lock".
//!
//! Keeping a code next to its password weakens two-step verification:
//! whoever unlocks wong gets both. Decision 82 answers with a separate
//! lock, a setting with two values:
//!
//! - **Ask every time** (the default): every code read asks for a fresh
//!   authentication, even while passwords are unlocked;
//! - **Same as passwords**: codes follow the passwords' lock and its
//!   timeout.
//!
//! The exception (decision 83): the automatic copy after a password fill
//! never asks a second time. The user's choice of the login and the
//! password's own authentication cover it, for **that login's code only,
//! within that same fill**. It is modelled as a [`FillGrant`]: issued only
//! after the gate let a password fill through, naming the login and the
//! fill operation, used up when it is redeemed (it is moved, not copied),
//! and worthless after [`GRANT_LIFETIME`]. It cannot be stored for later,
//! widened to another login, or turned into an unlock: it opens no window
//! for anything else.

use std::time::{Duration, Instant};

use crate::model::passwords::login::{LoginId, Place};

/// The code lock setting (decision 82, 4C).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeLock {
    /// A fresh Touch ID (or the Mac's password) for every code read.
    AskEveryTime,
    /// The passwords' lock and timeout.
    SameAsPasswords,
}

impl CodeLock {
    /// Decision 82, 4C: ask every time unless the user chose otherwise.
    pub const DEFAULT: CodeLock = CodeLock::AskEveryTime;

    /// The choices Settings offers, the stricter first.
    pub const CHOICES: [CodeLock; 2] = [CodeLock::AskEveryTime, CodeLock::SameAsPasswords];

    /// The setting's stored text.
    pub fn code(self) -> &'static str {
        match self {
            CodeLock::AskEveryTime => "every-time",
            CodeLock::SameAsPasswords => "same-as-passwords",
        }
    }

    /// A stored text read back; anything else is `None`, and the caller
    /// uses [`Self::DEFAULT`].
    pub fn from_code(code: &str) -> Option<CodeLock> {
        CodeLock::CHOICES
            .into_iter()
            .find(|choice| choice.code() == code)
    }

    /// Whether moving from `self` to `other` weakens the lock, which then
    /// needs a fresh authentication first (as a longer password timeout
    /// does, security review L10).
    pub fn weakened_by(self, other: CodeLock) -> bool {
        self == CodeLock::AskEveryTime && other == CodeLock::SameAsPasswords
    }
}

/// Whether changing the "copy the code after a password fill" switch from
/// `from` to `to` needs a fresh authentication first: turning it on puts
/// codes on the pasteboard without a prompt, so it weakens the lock like a
/// longer timeout does (security review L6). Turning it off needs nothing.
pub fn enabling_copy_needs_authentication(from: bool, to: bool) -> bool {
    !from && to
}

/// Why a code is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeRead {
    /// Filled into a one-time-code field the user chose it for.
    Fill,
    /// Copied from Settings.
    Copy,
    /// Shown in the field menu before the user chose anything.
    ShowInMenu,
    /// Written into an export, which asked for a fresh authentication of
    /// its own (ADR 0048, "Export").
    Export,
    /// Copied right after a password fill of the same login (decision 83);
    /// needs a [`FillGrant`].
    AfterPasswordFill,
}

/// What the gate must do before a code is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authentication {
    /// Ask now, even while unlocked (`LockGate::with_fresh_access`).
    Fresh,
    /// The passwords' lock: ask only when it is locked.
    Usual,
    /// Only when the passwords' lock is open now; never ask.
    IfUnlocked,
    /// Not at all: the code is not read for this.
    Never,
    /// Covered by an authentication made for this one operation: the
    /// export's fresh one, or the password fill's [`FillGrant`].
    AlreadyGiven,
}

/// The authentication `read` needs under `lock`.
pub fn authentication_for(lock: CodeLock, read: CodeRead) -> Authentication {
    match (read, lock) {
        (CodeRead::AfterPasswordFill | CodeRead::Export, _) => Authentication::AlreadyGiven,
        (CodeRead::Fill | CodeRead::Copy, CodeLock::AskEveryTime) => Authentication::Fresh,
        (CodeRead::Fill | CodeRead::Copy, CodeLock::SameAsPasswords) => Authentication::Usual,
        // Showing a code before any choice must not prompt; under "ask
        // every time" it is not shown at all, only its countdown.
        (CodeRead::ShowInMenu, CodeLock::AskEveryTime) => Authentication::Never,
        (CodeRead::ShowInMenu, CodeLock::SameAsPasswords) => Authentication::IfUnlocked,
    }
}

/// How long a [`FillGrant`] counts after its password fill was let
/// through: long enough for the page script to answer the fill, far too
/// short to be anything but that fill's own copy.
pub const GRANT_LIFETIME: Duration = Duration::from_secs(10);

/// The right to read one login's code once, without asking, because the
/// user just chose that login and the gate let its password fill through
/// (decision 83). Not `Clone`: redeeming it moves it.
#[derive(Debug)]
pub struct FillGrant {
    login: LoginId,
    operation: u64,
    issued: Instant,
}

impl FillGrant {
    /// A grant for fill `operation` of `login`, made at `now`. Only the
    /// password manager issues one, after its gate allowed that fill
    /// (`PasswordManager::with_password_for_fill`).
    pub fn issue(login: LoginId, operation: u64, now: Instant) -> FillGrant {
        FillGrant {
            login,
            operation,
            issued: now,
        }
    }

    /// Uses the grant up for a read of `login`'s code in fill `operation`
    /// at `now`: allowed only for the same login, the same operation, and
    /// within [`GRANT_LIFETIME`] of the issue. A clock that went backwards
    /// proves nothing: refused.
    pub fn redeem(self, login: &LoginId, operation: u64, now: Instant) -> bool {
        let fresh = now
            .checked_duration_since(self.issued)
            .is_some_and(|age| age < GRANT_LIFETIME);
        self.login == *login && self.operation == operation && fresh
    }
}

/// How the copy after a password fill is authorised (decision 84, from
/// security review M1): at most one authentication per fill, and the code
/// never reaches the pasteboard without an authentication from that same
/// fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAuthority {
    /// The fill's own authentication covers the code: a [`FillGrant`].
    FillGrant,
    /// The fill went through an open unlock window under "ask every time":
    /// no grant; the code is copied only after one fresh authentication of
    /// its own, and a refused one skips the copy (the password stays
    /// filled).
    AskOnceForCode,
}

/// The authority for the copy after a fill that went through the gate
/// `prompted` (or through an open unlock window), under `lock`:
///
/// | the fill | ask every time | same as passwords |
/// |---|---|---|
/// | prompted and passed | grant | grant |
/// | open unlock window | ask once for the code | grant (the copy follows the password lock) |
pub fn copy_authority(lock: CodeLock, prompted: bool) -> CopyAuthority {
    match (lock, prompted) {
        (CodeLock::AskEveryTime, false) => CopyAuthority::AskOnceForCode,
        _ => CopyAuthority::FillGrant,
    }
}

/// What set off a password fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillTrigger {
    /// The user chose the login (the field menu or ⌘\).
    UserChoice,
    /// Auto-fill after a page load: not a user action.
    AutoFill,
}

/// What [`auto_copy`] looks at after a password fill.
#[derive(Clone, Copy, Debug)]
pub struct AutoCopyFacts<'a> {
    /// The Settings switch (on by default).
    pub enabled: bool,
    pub place: &'a Place,
    pub trigger: FillTrigger,
    /// The page script answered that it filled the password.
    pub filled: bool,
    /// The filled login has a code.
    pub has_code: bool,
}

/// Why no code is copied after a password fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoCopySkip {
    /// Settings > Passwords switched it off.
    Off,
    /// A private window: nothing is written there, and to stay on the safe
    /// side nothing is put on the pasteboard either.
    PrivateWindow,
    /// Auto-fill after a page load is not a user action.
    AutoFill,
    /// The password was not filled.
    NotFilled,
    /// The login has no code.
    NoCode,
}

/// Whether the code of a login just filled is copied (decision 82, 5C,
/// with decision 83's authentication rule applied by [`FillGrant`]).
pub fn auto_copy(facts: &AutoCopyFacts<'_>) -> Result<(), AutoCopySkip> {
    if !facts.enabled {
        return Err(AutoCopySkip::Off);
    }
    if *facts.place == Place::Private {
        return Err(AutoCopySkip::PrivateWindow);
    }
    if facts.trigger == FillTrigger::AutoFill {
        return Err(AutoCopySkip::AutoFill);
    }
    if !facts.filled {
        return Err(AutoCopySkip::NotFilled);
    }
    if !facts.has_code {
        return Err(AutoCopySkip::NoCode);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(byte: u8) -> LoginId {
        LoginId::from_random_bytes([byte; 16])
    }

    #[test]
    fn the_default_asks_for_every_code() {
        assert_eq!(CodeLock::DEFAULT, CodeLock::AskEveryTime);
        assert_eq!(
            authentication_for(CodeLock::DEFAULT, CodeRead::Fill),
            Authentication::Fresh
        );
        assert_eq!(
            authentication_for(CodeLock::DEFAULT, CodeRead::Copy),
            Authentication::Fresh
        );
        assert_eq!(
            authentication_for(CodeLock::DEFAULT, CodeRead::ShowInMenu),
            Authentication::Never
        );
    }

    #[test]
    fn same_as_passwords_follows_the_password_lock() {
        let lock = CodeLock::SameAsPasswords;
        assert_eq!(
            authentication_for(lock, CodeRead::Fill),
            Authentication::Usual
        );
        assert_eq!(
            authentication_for(lock, CodeRead::Copy),
            Authentication::Usual
        );
        assert_eq!(
            authentication_for(lock, CodeRead::ShowInMenu),
            Authentication::IfUnlocked
        );
    }

    #[test]
    fn the_copy_after_a_fill_and_the_export_never_ask_again() {
        for lock in CodeLock::CHOICES {
            assert_eq!(
                authentication_for(lock, CodeRead::AfterPasswordFill),
                Authentication::AlreadyGiven
            );
            assert_eq!(
                authentication_for(lock, CodeRead::Export),
                Authentication::AlreadyGiven
            );
        }
    }

    #[test]
    fn the_setting_round_trips_and_weakening_is_known() {
        for choice in CodeLock::CHOICES {
            assert_eq!(CodeLock::from_code(choice.code()), Some(choice));
        }
        assert_eq!(CodeLock::from_code("15"), None);
        assert!(CodeLock::AskEveryTime.weakened_by(CodeLock::SameAsPasswords));
        assert!(!CodeLock::SameAsPasswords.weakened_by(CodeLock::AskEveryTime));
        assert!(!CodeLock::AskEveryTime.weakened_by(CodeLock::AskEveryTime));
    }

    /// Decision 83's exception, and what it must not become.
    #[test]
    fn a_fill_grant_covers_its_own_login_and_fill_only() {
        let start = Instant::now();
        let filled = login(1);
        let grant = || FillGrant::issue(filled.clone(), 7, start);
        assert!(grant().redeem(&filled, 7, start));
        assert!(grant().redeem(&filled, 7, start + Duration::from_secs(9)));
        // Another login's code: refused.
        assert!(!grant().redeem(&login(2), 7, start));
        // Another fill operation: refused.
        assert!(!grant().redeem(&filled, 8, start));
        // Too late: refused, so it cannot become a window.
        assert!(!grant().redeem(&filled, 7, start + GRANT_LIFETIME));
        assert!(!grant().redeem(&filled, 7, start + Duration::from_secs(3600)));
        // A clock that went backwards: refused.
        let later = FillGrant::issue(filled.clone(), 7, start + Duration::from_secs(5));
        assert!(!later.redeem(&filled, 7, start));
    }

    fn facts(place: &Place) -> AutoCopyFacts<'_> {
        AutoCopyFacts {
            enabled: true,
            place,
            trigger: FillTrigger::UserChoice,
            filled: true,
            has_code: true,
        }
    }

    /// Decision 84: the four cases of the copy's authority.
    #[test]
    fn a_fill_through_an_open_window_asks_once_for_the_code() {
        assert_eq!(
            copy_authority(CodeLock::AskEveryTime, true),
            CopyAuthority::FillGrant
        );
        assert_eq!(
            copy_authority(CodeLock::AskEveryTime, false),
            CopyAuthority::AskOnceForCode
        );
        assert_eq!(
            copy_authority(CodeLock::SameAsPasswords, true),
            CopyAuthority::FillGrant
        );
        assert_eq!(
            copy_authority(CodeLock::SameAsPasswords, false),
            CopyAuthority::FillGrant
        );
    }

    #[test]
    fn only_turning_the_copy_on_asks() {
        assert!(enabling_copy_needs_authentication(false, true));
        assert!(!enabling_copy_needs_authentication(true, false));
        assert!(!enabling_copy_needs_authentication(true, true));
        assert!(!enabling_copy_needs_authentication(false, false));
    }

    #[test]
    fn a_users_fill_of_a_login_with_a_code_copies_it() {
        for place in [Place::Shared, Place::Container("work".to_string())] {
            assert_eq!(auto_copy(&facts(&place)), Ok(()));
        }
    }

    #[test]
    fn every_exception_skips_the_copy() {
        let shared = Place::Shared;
        let private = Place::Private;
        let cases = [
            (
                AutoCopyFacts {
                    enabled: false,
                    ..facts(&shared)
                },
                AutoCopySkip::Off,
            ),
            (facts(&private), AutoCopySkip::PrivateWindow),
            (
                AutoCopyFacts {
                    trigger: FillTrigger::AutoFill,
                    ..facts(&shared)
                },
                AutoCopySkip::AutoFill,
            ),
            (
                AutoCopyFacts {
                    filled: false,
                    ..facts(&shared)
                },
                AutoCopySkip::NotFilled,
            ),
            (
                AutoCopyFacts {
                    has_code: false,
                    ..facts(&shared)
                },
                AutoCopySkip::NoCode,
            ),
        ];
        for (case, skip) in cases {
            assert_eq!(auto_copy(&case), Err(skip), "{case:?}");
        }
    }
}
