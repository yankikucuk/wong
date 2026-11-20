//! The password manager's verification codes (phase 3, decisions 82 and
//! 83; ADR 0049).
//!
//! Every read of a code goes through one of three doors, chosen by
//! `codes::access::authentication_for` under the code lock:
//!
//! - [`PasswordManager::with_code`]: a fill or a copy the user asked for.
//!   "Ask every time" (the default) asks for a fresh authentication even
//!   while passwords are unlocked; "same as passwords" uses their lock;
//! - [`PasswordManager::code_shown_in_menu`]: the code shown in the field
//!   menu before any choice. Never under "ask every time"; under "same as
//!   passwords" only while unlocked, never with a prompt;
//! - [`PasswordManager::code_after_fill`]: the copy right after a password
//!   fill (decision 83), with the `FillGrant` that fill's own
//!   authentication issued ([`PasswordManager::with_password_for_fill`]).
//!   The grant names the login and the fill, is moved when used, and is
//!   refused once a newer fill was let through or after its lifetime.
//!
//! Every read checks the login's own binding first (its attributes match
//! its secret), then the code item's binding to its attributes and to that
//! login (`codes::record::binding_holds`). A damaged code is never used,
//! noted with a fixed sentence and marked in Settings.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::{PasswordManager, now_seconds, with};
use crate::model::passwords::codes::access::{
    Authentication, CodeLock, CodeRead, CopyAuthority, FillGrant, authentication_for,
    copy_authority, enabling_copy_needs_authentication,
};
use crate::model::passwords::codes::record::{self, CodeMetadata};
use crate::model::passwords::codes::totp::{self, CurrentCode};
use crate::model::passwords::codes::{CodeEntry, CodeKey, uri};
use crate::model::passwords::lock::Authenticated;
use crate::model::passwords::login::{LoginId, LoginMetadata};
use crate::model::passwords::secret::Secret;
use crate::model::passwords::store::{CodeListing, StoreError};
use crate::services::change_notices::{self, Change};
use crate::services::passwords::hmac::SystemMac;
use crate::services::settings;

/// Seconds since 1970 by the wall clock, which is what a code is computed
/// for (RFC 6238); `None` for a clock set before 1970.
fn unix_seconds() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|elapsed| elapsed.as_secs())
}

/// How the login's code may be copied after a password fill (decision 84).
/// Not `Clone`: a grant inside is used once.
#[derive(Debug)]
pub enum CopyPermission {
    /// The fill prompted (or the code lock follows the password lock): the
    /// grant covers the copy, no further prompt.
    Grant(FillGrant),
    /// The fill went through an open unlock window under "ask every time":
    /// one fresh authentication for the code first.
    AskForCode,
}

impl PasswordManager {
    /// Every code's metadata (no key), and how many code items could not be
    /// read.
    pub fn code_listing(&self) -> Result<CodeListing, StoreError> {
        if let Some(listing) = self.code_listing.borrow().clone() {
            return Ok(listing);
        }
        let listing = self.store.list_codes()?;
        *self.code_listing.borrow_mut() = Some(listing.clone());
        Ok(listing)
    }

    /// The code of `login`, if it has one wong can list.
    pub fn code_of(&self, login: &LoginId) -> Option<CodeMetadata> {
        self.code_listing()
            .ok()?
            .codes
            .into_iter()
            .find(|code| code.login == *login)
    }

    /// Whether `login` has a code.
    pub fn has_code(&self, login: &LoginId) -> bool {
        self.code_of(login).is_some()
    }

    /// Whether the code of `login` was found damaged in this run.
    pub fn is_code_damaged(&self, login: &LoginId) -> bool {
        self.damaged_codes.borrow().contains(login)
    }

    /// The code lock (Settings > Passwords > Verification Codes).
    pub fn code_lock(&self) -> CodeLock {
        self.code_lock.get()
    }

    /// Changes the code lock. Weakening it ("ask every time" to "same as
    /// passwords") asks for a fresh authentication first; `then` gets
    /// whether the change was made.
    pub fn set_code_lock(&self, lock: CodeLock, reason: &str, then: impl FnOnce(bool) + 'static) {
        if !self.code_lock.get().weakened_by(lock) {
            self.apply_code_lock(lock);
            then(true);
            return;
        }
        self.gate.with_fresh_access(reason, move |allowed| {
            if allowed {
                with(|manager| manager.apply_code_lock(lock));
            }
            then(allowed);
        });
    }

    /// Uses `lock` from now on and stores it (not in unit tests).
    fn apply_code_lock(&self, lock: CodeLock) {
        self.code_lock.set(lock);
        if self.persists_settings {
            settings::set_verification_code_lock(lock);
        }
    }

    /// Whether a password fill copies the login's code (on by default).
    pub fn copies_code_after_fill(&self) -> bool {
        self.copy_after_fill.get()
    }

    /// Switches the copy after a password fill. Turning it on asks for a
    /// fresh authentication first (`enabling_copy_needs_authentication`);
    /// `then` gets whether the switch now has the value asked for.
    pub fn set_copies_code_after_fill(
        &self,
        on: bool,
        reason: &str,
        then: impl FnOnce(bool) + 'static,
    ) {
        if !enabling_copy_needs_authentication(self.copy_after_fill.get(), on) {
            self.apply_copy_after_fill(on);
            then(true);
            return;
        }
        self.gate.with_fresh_access(reason, move |allowed| {
            if allowed {
                with(|manager| manager.apply_copy_after_fill(on));
            }
            then(allowed);
        });
    }

    /// Uses the copy-after-fill switch `on` from now on and stores it
    /// (not in unit tests).
    fn apply_copy_after_fill(&self, on: bool) {
        self.copy_after_fill.set(on);
        if self.persists_settings {
            settings::set_verification_code_copy_after_fill(on);
        }
    }

    /// Reads the code of `login` for `read` (a fill or a copy) after the
    /// authentication the code lock asks for; `then` gets the code, or
    /// `None` when the gate refused or the code cannot be used. `reason`
    /// completes the system prompt's sentence.
    pub fn with_code(
        &self,
        login: &LoginMetadata,
        read: CodeRead,
        reason: &str,
        then: impl FnOnce(Option<CurrentCode>) + 'static,
    ) {
        let login = login.clone();
        let read_after = move |allowed: bool| {
            let code = allowed
                .then(|| with(|manager| manager.read_code(&login)))
                .flatten();
            then(code);
        };
        match authentication_for(self.code_lock.get(), read) {
            Authentication::Fresh => self.gate.with_fresh_access(reason, read_after),
            Authentication::Usual => self.gate.with_access(reason, read_after),
            // These reads have doors of their own.
            Authentication::IfUnlocked | Authentication::Never | Authentication::AlreadyGiven => {
                read_after(false)
            }
        }
    }

    /// The code of `login` to show in the field menu before any choice:
    /// only under "same as passwords" while the passwords' lock is open;
    /// never a prompt, never under "ask every time".
    pub fn code_shown_in_menu(&self, login: &LoginMetadata) -> Option<CurrentCode> {
        match authentication_for(self.code_lock.get(), CodeRead::ShowInMenu) {
            Authentication::IfUnlocked if self.gate.is_unlocked() => self.read_code(login),
            _ => None,
        }
    }

    /// Reads the password of `id` for a fill the user chose, after the lock
    /// gate; `then` also gets how the login's code may be copied after the
    /// fill (decisions 83 and 84, `codes::access::copy_authority`): with a
    /// [`FillGrant`] when this fill's own authentication covers it, or
    /// only after one fresh authentication for the code when the fill went
    /// through an open unlock window under "ask every time". Only this
    /// method issues grants, and only after the gate let the fill through.
    pub fn with_password_for_fill(
        &self,
        id: &LoginId,
        reason: &str,
        then: impl FnOnce(Option<(Secret, CopyPermission)>) + 'static,
    ) {
        let id = id.clone();
        self.gate.with_access_noting_prompt(reason, move |how| {
            let read = how.and_then(|how| {
                with(|manager| {
                    let password = manager.read_password(&id)?;
                    let prompted = how == Authenticated::Prompted;
                    let permission = match copy_authority(manager.code_lock.get(), prompted) {
                        CopyAuthority::FillGrant => {
                            CopyPermission::Grant(manager.issue_fill_grant(&id))
                        }
                        CopyAuthority::AskOnceForCode => CopyPermission::AskForCode,
                    };
                    Some((password, permission))
                })
            });
            then(read);
        });
    }

    /// The code of `login` for the copy after a fill whose own
    /// authentication does not cover it (decision 84): one fresh
    /// authentication, asked now; `then` gets `None` when it was refused
    /// or cancelled, and the copy is then skipped.
    pub fn code_after_fill_asking(
        &self,
        login: &LoginMetadata,
        reason: &str,
        then: impl FnOnce(Option<CurrentCode>) + 'static,
    ) {
        let login = login.clone();
        self.gate.with_fresh_access(reason, move |allowed| {
            let code = allowed
                .then(|| with(|manager| manager.read_code(&login)))
                .flatten();
            then(code);
        });
    }

    /// A grant for the fill of `login` that the gate just let through; it
    /// is the newest, so every older grant stops counting.
    fn issue_fill_grant(&self, login: &LoginId) -> FillGrant {
        let operation = self.fill_operations.get().wrapping_add(1);
        self.fill_operations.set(operation);
        FillGrant::issue(login.clone(), operation, Instant::now())
    }

    /// The code of `login` right after its password was filled, with that
    /// fill's `grant` (decision 83): no prompt. `None` when the grant does
    /// not cover it (another login, an older fill, too late) or the code
    /// cannot be used.
    pub fn code_after_fill(&self, grant: FillGrant, login: &LoginMetadata) -> Option<CurrentCode> {
        let covered = authentication_for(self.code_lock.get(), CodeRead::AfterPasswordFill)
            == Authentication::AlreadyGiven;
        let newest = self.fill_operations.get();
        (covered && grant.redeem(&login.id, newest, Instant::now()))
            .then(|| self.read_code(login))
            .flatten()
    }

    /// Adds `entry` as the code of `login` after the lock gate (saving
    /// needs an unlock). With `replace`, a code the login has is deleted
    /// first; without it, a login with a code gets
    /// [`StoreError::Duplicate`].
    pub fn add_code(
        &self,
        login: &LoginMetadata,
        entry: CodeEntry,
        replace: bool,
        reason: &str,
        then: impl FnOnce(Result<(), StoreError>) + 'static,
    ) {
        let login = login.clone();
        self.gate.with_access(reason, move |allowed| {
            if !allowed {
                then(Err(StoreError::Unavailable(0)));
                return;
            }
            let result = with(|manager| manager.save_code(&login, &entry, replace));
            then(result);
        });
    }

    /// Stores `entry` as the code of `login` once the gate let it
    /// through: the login's binding is checked first, and with `replace`
    /// the old code goes before the new one is written.
    fn save_code(
        &self,
        login: &LoginMetadata,
        entry: &CodeEntry,
        replace: bool,
    ) -> Result<(), StoreError> {
        // The login must be intact before a code is bound to it.
        self.store.verify_binding(&login.id)?;
        if replace {
            match self.store.delete_code(&login.id) {
                Ok(()) | Err(StoreError::NotFound) => {}
                Err(error) => return Err(error),
            }
        }
        let result = self.store_code(login, entry);
        self.damaged_codes.borrow_mut().remove(&login.id);
        self.changed();
        if result.is_ok() {
            crate::services::crash_journal::note("verification code saved");
        }
        result
    }

    /// Writes `entry` as `login`'s code, added now.
    pub(super) fn store_code(
        &self,
        login: &LoginMetadata,
        entry: &CodeEntry,
    ) -> Result<(), StoreError> {
        let code = CodeMetadata {
            login: login.id.clone(),
            issuer: entry.issuer.clone(),
            account: entry.account.clone(),
            parameters: entry.parameters,
            created: now_seconds(),
        };
        self.store.add_code(login, &code, &entry.key)
    }

    /// The logins named by code items whose login is gone (orphans). Empty
    /// when either listing cannot be read: nothing is called an orphan on
    /// a partial view.
    pub fn orphan_codes(&self) -> Vec<LoginId> {
        match (self.listing(), self.code_listing()) {
            (Ok(logins), Ok(codes)) => record::orphans(&codes.codes, &logins.logins),
            _ => Vec::new(),
        }
    }

    /// Deletes the orphan code items after the lock gate, the user having
    /// asked; `then` gets how many were removed. The orphans are worked out
    /// again after the unlock, so a login added meanwhile keeps its code.
    pub fn delete_orphan_codes(&self, reason: &str, then: impl FnOnce(usize) + 'static) {
        self.gate.with_access(reason, move |allowed| {
            if !allowed {
                then(0);
                return;
            }
            let removed = with(|manager| {
                let orphans = manager.orphan_codes();
                let removed = orphans
                    .iter()
                    .filter(|login| manager.store.delete_code(login).is_ok())
                    .count();
                manager.changed();
                removed
            });
            crate::services::crash_journal::note("orphan verification codes removed");
            then(removed);
        });
    }

    /// Deletes the code of `login` after the lock gate (deleting cannot be
    /// undone, like a login's delete).
    pub fn delete_code(
        &self,
        login: &LoginId,
        reason: &str,
        then: impl FnOnce(Result<(), StoreError>) + 'static,
    ) {
        let login = login.clone();
        self.gate.with_access(reason, move |allowed| {
            if !allowed {
                then(Err(StoreError::Unavailable(0)));
                return;
            }
            let result = with(|manager| {
                let result = manager.store.delete_code(&login);
                manager.damaged_codes.borrow_mut().remove(&login);
                manager.changed();
                result
            });
            if result.is_ok() {
                crate::services::crash_journal::note("verification code deleted");
            }
            then(result);
        });
    }

    /// Saves imported codes, each to the login the user confirmed, after
    /// the lock gate; `then` gets how many were saved and the first error,
    /// or `None` when the gate refused.
    pub fn import_codes(
        &self,
        attachments: Vec<(CodeEntry, LoginMetadata)>,
        reason: &str,
        then: impl FnOnce(Option<(usize, Option<StoreError>)>) + 'static,
    ) {
        self.gate.with_access(reason, move |allowed| {
            let outcome =
                allowed.then(|| with(|manager| manager.save_imported_codes(&attachments)));
            then(outcome);
        });
    }

    /// Stores each imported code with the login it was attached to, each
    /// after that login's binding is checked; returns how many were saved
    /// and the first error.
    fn save_imported_codes(
        &self,
        attachments: &[(CodeEntry, LoginMetadata)],
    ) -> (usize, Option<StoreError>) {
        let mut saved = 0;
        let mut first_error = None;
        for (entry, login) in attachments {
            let result = self
                .store
                .verify_binding(&login.id)
                .and_then(|()| self.store_code(login, entry));
            match result {
                Ok(()) => saved += 1,
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        self.changed();
        crate::services::crash_journal::note("verification codes imported");
        (saved, first_error)
    }

    /// The code of `login` as an `otpauth` (or `steam`) URI for the export,
    /// which asked for a fresh authentication of its own; `None` when the
    /// login has no code or it cannot be used.
    pub(super) fn code_uri_for_export(&self, login: &LoginMetadata) -> Option<Secret> {
        let covered = authentication_for(self.code_lock.get(), CodeRead::Export)
            == Authentication::AlreadyGiven;
        if !covered || !self.has_code(&login.id) {
            return None;
        }
        let (code, key) = self.read_code_key(login)?;
        Some(uri::to_uri(
            &code.issuer,
            &code.account,
            &code.parameters,
            &key,
        ))
    }

    /// The current code of `login`, once both bindings hold.
    fn read_code(&self, login: &LoginMetadata) -> Option<CurrentCode> {
        let (code, key) = self.read_code_key(login)?;
        let now = unix_seconds()?;
        totp::code_at(&code.parameters, &key, now, &SystemMac).ok()
    }

    /// The code of `login` and its key: the login's own binding is checked
    /// first, then the code's. A damaged item is noted (a fixed sentence,
    /// no site or name) and marked.
    fn read_code_key(&self, login: &LoginMetadata) -> Option<(CodeMetadata, CodeKey)> {
        let checked = self
            .store
            .verify_binding(&login.id)
            .and_then(|()| self.store.code_key(login));
        match checked {
            Ok(code) => Some(code),
            Err(StoreError::Damaged) => {
                crate::services::crash_journal::note("verification code damaged, not used");
                eprintln!("wong: a verification code item is damaged and was not used");
                self.damaged_codes.borrow_mut().insert(login.id.clone());
                change_notices::post(Change::Passwords);
                None
            }
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::super::tests::{CountingAuthenticator, REFUSE, install_for_test};
    use super::*;
    use crate::model::passwords::codes::access::GRANT_LIFETIME;
    use crate::model::passwords::lock::LockTimeout;
    use crate::model::passwords::origin::Origin;
    use crate::model::passwords::store::MemoryStore;

    /// The RFC 6238 SHA-1 seed: a test key, not anyone's secret.
    const SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    /// Installs a manager over a memory store with one login that has a
    /// code; returns the login and the prompt counter.
    fn setup(lock: CodeLock) -> (LoginMetadata, Rc<Cell<usize>>) {
        let prompts = Rc::new(Cell::new(0));
        let store = MemoryStore::new();
        let login = LoginMetadata::new(
            LoginId::from_random_bytes([0x11; 16]),
            Origin::parse("https://example.com").unwrap(),
            "alice",
            "",
            1,
        );
        crate::model::passwords::store::LoginStore::add(
            &store,
            &login,
            &Secret::new("fake-password".to_string()),
        )
        .unwrap();
        install_for_test(
            Box::new(store),
            Box::new(CountingAuthenticator(prompts.clone())),
            LockTimeout::DEFAULT,
            lock,
        );
        with(|manager| {
            manager
                .store_code(&login, &uri::parse(SEED).unwrap())
                .unwrap();
            manager.changed();
        });
        (login, prompts)
    }

    /// Reads a code through [`PasswordManager::with_code`] and says
    /// whether one came back.
    fn read(login: &LoginMetadata, kind: CodeRead) -> bool {
        let got = Rc::new(Cell::new(false));
        let answer = got.clone();
        with(|manager| {
            manager.with_code(login, kind, "test", move |code| answer.set(code.is_some()));
        });
        got.get()
    }

    #[test]
    fn ask_every_time_prompts_for_every_code() {
        let (login, prompts) = setup(CodeLock::AskEveryTime);
        assert!(read(&login, CodeRead::Fill));
        assert!(read(&login, CodeRead::Copy));
        assert_eq!(prompts.get(), 2, "a fresh prompt each time, even unlocked");
        assert!(with(|manager| manager.code_shown_in_menu(&login)).is_none());
    }

    #[test]
    fn same_as_passwords_prompts_once_for_the_unlock() {
        let (login, prompts) = setup(CodeLock::SameAsPasswords);
        assert!(with(|manager| manager.code_shown_in_menu(&login)).is_none());
        assert!(read(&login, CodeRead::Fill));
        assert!(read(&login, CodeRead::Copy));
        assert_eq!(prompts.get(), 1);
        let shown = with(|manager| manager.code_shown_in_menu(&login)).unwrap();
        assert_eq!(shown.code.expose().len(), 6);
        assert_eq!(prompts.get(), 1, "showing never prompts");
    }

    #[test]
    fn other_reads_have_their_own_doors() {
        let (login, prompts) = setup(CodeLock::SameAsPasswords);
        for kind in [
            CodeRead::ShowInMenu,
            CodeRead::AfterPasswordFill,
            CodeRead::Export,
        ] {
            assert!(!read(&login, kind), "{kind:?}");
        }
        assert_eq!(prompts.get(), 0);
    }

    /// The permission a password fill of `login` gets.
    fn fill(login: &LoginMetadata) -> CopyPermission {
        let kept: Rc<std::cell::RefCell<Option<CopyPermission>>> = Rc::default();
        let into = kept.clone();
        with(|manager| {
            manager.with_password_for_fill(&login.id, "fill", move |read| {
                let (password, permission) = read.unwrap();
                assert_eq!(password.expose(), "fake-password");
                *into.borrow_mut() = Some(permission);
            });
        });
        kept.borrow_mut().take().unwrap()
    }

    /// Decisions 83 and 84: a fill that prompted covers its code, once,
    /// for that login only.
    #[test]
    fn the_copy_after_a_prompting_fill_never_prompts_again() {
        let (login, prompts) = setup(CodeLock::AskEveryTime);
        let CopyPermission::Grant(grant) = fill(&login) else {
            panic!("a fill that prompted gets a grant");
        };
        assert_eq!(prompts.get(), 1);
        let code = with(|manager| manager.code_after_fill(grant, &login));
        assert!(code.is_some());
        assert_eq!(prompts.get(), 1, "no second prompt");
    }

    /// Decision 84: a fill through an open window under "ask every time"
    /// gets no grant; the code costs one prompt of its own, and a refused
    /// one copies nothing.
    #[test]
    fn a_fill_through_an_open_window_asks_once_for_the_code() {
        let (login, prompts) = setup(CodeLock::AskEveryTime);
        let _ = fill(&login);
        assert_eq!(prompts.get(), 1, "the first fill unlocked");
        assert!(matches!(fill(&login), CopyPermission::AskForCode));
        assert_eq!(prompts.get(), 1, "the second fill went through the window");
        let got = Rc::new(Cell::new(false));
        let answer = got.clone();
        with(|manager| {
            manager.code_after_fill_asking(&login, "code", move |code| answer.set(code.is_some()));
        });
        assert!(got.get());
        assert_eq!(prompts.get(), 2, "one prompt, for the code");
    }

    #[test]
    fn a_refused_code_prompt_copies_nothing() {
        let (login, _) = setup(CodeLock::AskEveryTime);
        with(|manager| manager.gate.lock());
        // Refuse every prompt from now on.
        let refused = Rc::new(Cell::new(None));
        let answer = refused.clone();
        REFUSE.set(true);
        with(|manager| {
            manager.code_after_fill_asking(&login, "code", move |code| {
                answer.set(Some(code.is_some()))
            });
        });
        REFUSE.set(false);
        assert_eq!(refused.get(), Some(false));
    }

    #[test]
    fn same_as_passwords_grants_through_an_open_window() {
        let (login, prompts) = setup(CodeLock::SameAsPasswords);
        assert!(matches!(fill(&login), CopyPermission::Grant(_)));
        assert!(matches!(fill(&login), CopyPermission::Grant(_)));
        assert_eq!(prompts.get(), 1);
    }

    #[test]
    fn a_grant_covers_nothing_else() {
        let (login, _) = setup(CodeLock::AskEveryTime);
        let mut other = login.clone();
        other.id = LoginId::from_random_bytes([0x22; 16]);
        let grant = || with(|manager| manager.issue_fill_grant(&login.id));
        // Another login's code.
        assert!(with(|manager| manager.code_after_fill(grant(), &other)).is_none());
        // An older fill, once a newer one was let through.
        let older = grant();
        let _newer = grant();
        assert!(with(|manager| manager.code_after_fill(older, &login)).is_none());
        // Too late.
        let late = FillGrant::issue(
            login.id.clone(),
            with(|manager| manager.fill_operations.get()),
            Instant::now() - GRANT_LIFETIME,
        );
        assert!(with(|manager| manager.code_after_fill(late, &login)).is_none());
    }

    #[test]
    fn a_damaged_login_or_code_is_never_used() {
        let (login, _) = setup(CodeLock::SameAsPasswords);
        // Another program points the login's listing at another site; the
        // code's secret still names the old one.
        let mut moved = login.clone();
        moved.origin = Origin::parse("https://evil.example").unwrap();
        assert!(!read(&moved, CodeRead::Fill));
        assert!(with(|manager| manager.is_code_damaged(&login.id)));
    }

    #[test]
    fn a_tampered_code_attribute_damages_the_code() {
        let prompts = Rc::new(Cell::new(0));
        let store = MemoryStore::new();
        let login = LoginMetadata::new(
            LoginId::from_random_bytes([0x33; 16]),
            Origin::parse("https://example.com").unwrap(),
            "alice",
            "",
            1,
        );
        crate::model::passwords::store::LoginStore::add(
            &store,
            &login,
            &Secret::new("fake".to_string()),
        )
        .unwrap();
        let entry = uri::parse(SEED).unwrap();
        let mut code = CodeMetadata {
            login: login.id.clone(),
            issuer: "Example".to_string(),
            account: "alice".to_string(),
            parameters: entry.parameters,
            created: 1,
        };
        crate::model::passwords::store::LoginStore::add_code(&store, &login, &code, &entry.key)
            .unwrap();
        // Another program changes the listed period.
        code.parameters = crate::model::passwords::codes::CodeParameters::totp(
            crate::model::passwords::codes::Algorithm::Sha1,
            6,
            60,
        )
        .unwrap();
        store.tamper_code_attributes(
            &login.id,
            crate::model::passwords::codes::record::encode_metadata(&code),
        );
        install_for_test(
            Box::new(store),
            Box::new(CountingAuthenticator(prompts)),
            LockTimeout::DEFAULT,
            CodeLock::SameAsPasswords,
        );
        assert!(!read(&login, CodeRead::Copy));
        assert!(with(|manager| manager.is_code_damaged(&login.id)));
    }

    #[test]
    fn deleting_a_login_deletes_its_code_and_a_code_goes_alone() {
        let (login, _) = setup(CodeLock::AskEveryTime);
        assert!(with(|manager| manager.has_code(&login.id)));
        with(|manager| manager.delete_code(&login.id, "delete", |result| result.unwrap()));
        assert!(!with(|manager| manager.has_code(&login.id)));
        assert_eq!(with(|manager| manager.logins()).len(), 1, "the login stays");

        with(|manager| {
            manager
                .store_code(&login, &uri::parse(SEED).unwrap())
                .unwrap()
        });
        with(|manager| manager.changed());
        with(|manager| manager.delete(&login.id).unwrap());
        assert!(with(|manager| manager.logins()).is_empty());
        assert!(with(|manager| manager
            .code_listing()
            .unwrap()
            .codes
            .is_empty()));
    }

    #[test]
    fn adding_never_overwrites_unless_asked() {
        let (login, _) = setup(CodeLock::AskEveryTime);
        let result = Rc::new(std::cell::RefCell::new(None));
        let answer = result.clone();
        with(|manager| {
            manager.add_code(
                &login,
                uri::parse(SEED).unwrap(),
                false,
                "add",
                move |outcome| {
                    *answer.borrow_mut() = Some(outcome);
                },
            );
        });
        assert_eq!(result.borrow_mut().take(), Some(Err(StoreError::Duplicate)));
        let answer = result.clone();
        with(|manager| {
            manager.add_code(
                &login,
                uri::parse(SEED).unwrap(),
                true,
                "add",
                move |outcome| {
                    *answer.borrow_mut() = Some(outcome);
                },
            );
        });
        assert_eq!(result.borrow_mut().take(), Some(Ok(())));
    }

    #[test]
    fn weakening_the_code_lock_asks_first() {
        let (_, prompts) = setup(CodeLock::AskEveryTime);
        with(|manager| {
            manager.set_code_lock(CodeLock::SameAsPasswords, "lock", |done| assert!(done))
        });
        assert_eq!(prompts.get(), 1);
        with(|manager| manager.set_code_lock(CodeLock::AskEveryTime, "lock", |done| assert!(done)));
        assert_eq!(prompts.get(), 1, "making it stricter needs nothing");
    }

    #[test]
    fn orphan_codes_are_listed_and_removed_only_when_asked() {
        let (login, prompts) = setup(CodeLock::AskEveryTime);
        assert!(with(|manager| manager.orphan_codes()).is_empty());
        // Another program removes the login item and leaves the code.
        with(|manager| {
            manager.store.delete(&login.id).unwrap();
            manager.changed();
        });
        assert_eq!(
            with(|manager| manager.orphan_codes()),
            vec![login.id.clone()]
        );
        assert!(
            with(|manager| manager.has_code(&login.id)),
            "kept until asked"
        );
        with(|manager| manager.delete_orphan_codes("remove", |removed| assert_eq!(removed, 1)));
        assert!(with(|manager| manager.orphan_codes()).is_empty());
        assert!(with(|manager| manager
            .code_listing()
            .unwrap()
            .codes
            .is_empty()));
        assert!(prompts.get() <= 1);
    }

    #[test]
    fn turning_the_copy_back_on_asks_first() {
        let (_, prompts) = setup(CodeLock::AskEveryTime);
        with(|manager| manager.set_copies_code_after_fill(false, "copy", |done| assert!(done)));
        assert_eq!(prompts.get(), 0, "turning it off needs nothing");
        assert!(!with(|manager| manager.copies_code_after_fill()));
        with(|manager| manager.set_copies_code_after_fill(true, "copy", |done| assert!(done)));
        assert_eq!(prompts.get(), 1);
        assert!(with(|manager| manager.copies_code_after_fill()));
    }

    #[test]
    fn the_export_writes_codes_as_uris() {
        let (login, _) = setup(CodeLock::AskEveryTime);
        let uri = with(|manager| manager.code_uri_for_export(&login)).unwrap();
        let back = uri::parse(uri.expose()).unwrap();
        assert!(back.key.same_as(&uri::parse(SEED).unwrap().key));
    }
}
