//! The one password manager of the app: the store, the lock gate and the
//! settings the rules need, behind a small API for the interface (ADR
//! 0048, "Data flow").
//!
//! Phase 2 adds the generator (no unlock: it reveals nothing), the
//! password read for an auto-fill (only when already unlocked, never a
//! prompt), the weak and reused check (after an unlock, in memory only)
//! and the export (a fresh unlock every time).
//!
//! Phase 3 adds verification codes (ADR 0049) in `codes`, a child module
//! with its own `impl PasswordManager`: listing them, reading one under
//! the code lock, the copy right after a password fill, adding and
//! deleting. Deleting a login deletes its code; the export writes codes
//! into `login_totp`; the import attaches the codes it brings.

mod codes;

pub use codes::CopyPermission;

use std::cell::{Cell, OnceCell, RefCell};
use std::time::Instant;

use crate::model::passwords::export;
use crate::model::passwords::generator::{self, Generated, GeneratorSettings, SiteRules};
use crate::model::passwords::import::{self, ImportPlan, ImportTarget, ParsedImport};
use crate::model::passwords::lock::{Authenticator, Clock, LockGate, LockTimeout};
use crate::model::passwords::login::{LoginId, LoginMetadata, Place};
use crate::model::passwords::matching;
use crate::model::passwords::never_list::{NeverEntry, NeverList};
use crate::model::passwords::origin::Origin;
use crate::model::passwords::save_offer::{self, Offer, Submission};
use crate::model::passwords::secret::{Secret, wipe_string};
use crate::model::passwords::store::{CodeListing, Listing, LoginStore, StoreError};
use crate::model::passwords::strength::{self, SecurityReport};
use crate::services::change_notices::{self, Change};
use crate::services::settings;

use super::authenticator;
use super::keychain::KeychainStore;
use super::random::{EphemeralKey, SystemRandom};

/// Monotonic time for the lock: it never jumps with the wall clock.
pub struct MonotonicClock;

impl Clock for MonotonicClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// The store, the lock and a cache of the listing.
pub struct PasswordManager {
    store: Box<dyn LoginStore>,
    gate: LockGate<MonotonicClock, Box<dyn Authenticator>>,
    /// What the store listed last; dropped on every change wong makes.
    /// Only wong writes its service, so the cache cannot go stale by
    /// itself.
    listing: RefCell<Option<Listing>>,
    /// Logins whose item turned out damaged when their password was read
    /// (attributes changed outside wong, security review M5): never filled
    /// or shown, marked in Settings. In memory only.
    damaged: RefCell<std::collections::HashSet<LoginId>>,
    /// The last weak and reused check and when it was made. Login ids
    /// and reasons only, never a password or a hash; dropped when the
    /// manager locks, the unlock runs out, or a login changes.
    security: RefCell<Option<(SecurityReport, Instant)>>,
    /// What the store listed of codes last; dropped on every change.
    code_listing: RefCell<Option<CodeListing>>,
    /// Logins whose code item turned out damaged when it was read. In
    /// memory only, like `damaged`.
    damaged_codes: RefCell<std::collections::HashSet<LoginId>>,
    /// Numbers the password fills, so a `FillGrant` names its own.
    fill_operations: Cell<u64>,
    /// The code lock and the copy-after-fill switch, read from the
    /// settings at start and written back when changed.
    code_lock: Cell<crate::model::passwords::codes::access::CodeLock>,
    copy_after_fill: Cell<bool>,
    /// Whether changes go to the settings (not in unit tests, which must
    /// not write the test binary's defaults).
    persists_settings: bool,
}

/// An export ready to be written: the CSV text (every password in it),
/// wiped when dropped.
pub struct ExportText {
    text: String,
    /// Logins in the file.
    pub exported: usize,
    /// Logins left out because their item is damaged or unreadable.
    pub left_out: usize,
}

impl ExportText {
    /// The text, for the one write to the file the user chose.
    pub fn bytes(&self) -> &[u8] {
        self.text.as_bytes()
    }
}

impl Drop for ExportText {
    fn drop(&mut self) {
        wipe_string(&mut self.text);
    }
}

thread_local! {
    static MANAGER: OnceCell<PasswordManager> = const { OnceCell::new() };
}

/// Runs `action` with the app's password manager, made on first use.
/// Main thread only, like everything that calls it.
pub fn with<R>(action: impl FnOnce(&PasswordManager) -> R) -> R {
    MANAGER.with(|cell| {
        let manager = cell.get_or_init(|| {
            PasswordManager::new(
                Box::new(KeychainStore::new()),
                authenticator::system_authenticator(),
            )
        });
        action(manager)
    })
}

/// Locks the manager at once (screen lock, sleep, quit). Does nothing
/// before the manager was first used: it is locked then anyway.
pub fn lock_now() {
    let locked = MANAGER.with(|cell| {
        cell.get().map(|manager| {
            manager.gate.lock();
            manager.security.borrow_mut().take();
        })
    });
    if locked.is_some() {
        change_notices::post(Change::PasswordsLocked);
    }
}

impl PasswordManager {
    fn new(store: Box<dyn LoginStore>, authenticator: Box<dyn Authenticator>) -> PasswordManager {
        let timeout = settings::password_lock_timeout();
        PasswordManager {
            store,
            gate: LockGate::new(MonotonicClock, authenticator, timeout),
            listing: RefCell::new(None),
            damaged: RefCell::new(std::collections::HashSet::new()),
            security: RefCell::new(None),
            code_listing: RefCell::new(None),
            damaged_codes: RefCell::new(std::collections::HashSet::new()),
            fill_operations: Cell::new(0),
            code_lock: Cell::new(settings::verification_code_lock()),
            copy_after_fill: Cell::new(settings::verification_code_copy_after_fill()),
            persists_settings: true,
        }
    }

    /// Every login's metadata (no password), and how many items of wong's
    /// service could not be read. A store that cannot be read lists
    /// nothing.
    pub fn listing(&self) -> Result<Listing, StoreError> {
        if let Some(listing) = self.listing.borrow().clone() {
            return Ok(listing);
        }
        let listing = self.store.list()?;
        *self.listing.borrow_mut() = Some(listing.clone());
        Ok(listing)
    }

    /// Every login wong can use.
    pub fn logins(&self) -> Vec<LoginMetadata> {
        self.listing()
            .map(|listing| listing.logins)
            .unwrap_or_default()
    }

    /// The logins a page of `origin` may be offered in `place`, most
    /// recently used first.
    pub fn matching(&self, origin: &Origin, place: &Place) -> Vec<LoginMetadata> {
        let logins = self.logins();
        matching::matching_logins(&logins, origin, place)
            .into_iter()
            .cloned()
            .collect()
    }

    /// What the bar offers for `submission` in `place`.
    pub fn offer(&self, submission: &Submission, place: &Place) -> Offer {
        let logins = self.logins();
        let never = settings::password_never_list();
        save_offer::decide(submission, place, &logins, &never, |login| {
            self.store
                .password(&login.id)
                .is_ok_and(|stored| stored.same_as(&submission.password))
        })
    }

    /// Saves `submission` as a new login in `place` (never a private
    /// window), with auto-fill on when the bar's option asked for it.
    pub fn save(
        &self,
        submission: &Submission,
        place: &Place,
        auto_fill: bool,
    ) -> Result<LoginId, StoreError> {
        let container = place.container_key().ok_or(StoreError::Unavailable(0))?;
        let mut login = LoginMetadata::new(
            new_login_id()?,
            submission.origin.clone(),
            &submission.username,
            container,
            now_seconds(),
        );
        login.auto_fill = auto_fill;
        self.store.add(&login, &submission.password)?;
        self.changed();
        crate::services::crash_journal::note("password saved");
        Ok(login.id)
    }

    /// Replaces the password of the login with `id`.
    pub fn update_password(&self, id: &LoginId, password: &Secret) -> Result<(), StoreError> {
        self.store.update_password(id, password)?;
        self.changed();
        crate::services::crash_journal::note("password updated");
        Ok(())
    }

    /// Replaces a login's metadata (Settings > Passwords > Edit…).
    pub fn update_metadata(&self, login: &LoginMetadata) -> Result<(), StoreError> {
        self.store.update_metadata(login)?;
        self.changed();
        Ok(())
    }

    /// Notes that the login with `id` was just filled.
    pub fn mark_used(&self, id: &LoginId) {
        let found = self.logins().into_iter().find(|login| login.id == *id);
        if let Some(mut login) = found {
            login.last_used = Some(now_seconds());
            let _ = self.update_metadata(&login);
        }
    }

    /// Deletes a login and its code. The code goes first: if it cannot be
    /// deleted, the login stays too, so no code is left without its login
    /// (it would be listed as unreadable and never used).
    pub fn delete(&self, id: &LoginId) -> Result<(), StoreError> {
        match self.store.delete_code(id) {
            Ok(()) | Err(StoreError::NotFound) => {}
            Err(error) => return Err(error),
        }
        self.store.delete(id)?;
        self.changed();
        crate::services::crash_journal::note("password deleted");
        Ok(())
    }

    /// Remembers "Never" for `origin` in `place`'s container. Does nothing
    /// in a private window.
    pub fn never_for(&self, origin: &Origin, place: &Place) {
        let Some(container) = place.container_key() else {
            return;
        };
        let mut never = settings::password_never_list();
        never.add(container, origin);
        settings::set_password_never_list(&never);
        change_notices::post(Change::Passwords);
    }

    /// Forgets one "Never" (Settings > Passwords > Remove).
    pub fn forget_never(&self, entry: &NeverEntry) {
        let mut never: NeverList = settings::password_never_list();
        never.remove(entry);
        settings::set_password_never_list(&never);
        change_notices::post(Change::Passwords);
    }

    /// Reads the password of the login with `id` for one operation, after
    /// the lock gate lets it through; `then` gets `None` when it did not
    /// or the password cannot be read. `reason` completes the system
    /// prompt's sentence.
    pub fn with_password(
        &self,
        id: &LoginId,
        reason: &str,
        then: impl FnOnce(Option<Secret>) + 'static,
    ) {
        let id = id.clone();
        self.gate.with_access(reason, move |allowed| {
            let password = if allowed {
                with(|manager| manager.read_password(&id))
            } else {
                None
            };
            then(password);
        });
    }

    /// The password of `id` for a fill, copy or reveal the gate let
    /// through; `None` when it cannot be read or the item is damaged
    /// (its listed details do not match its secret). A damaged item is
    /// noted with a fixed sentence, no site or name, and marked.
    fn read_password(&self, id: &LoginId) -> Option<Secret> {
        match self.store.password(id) {
            Ok(password) => Some(password),
            Err(StoreError::Damaged) => {
                crate::services::crash_journal::note("password item damaged, not used");
                eprintln!("wong: a password item is damaged and was not used");
                self.damaged.borrow_mut().insert(id.clone());
                change_notices::post(Change::Passwords);
                None
            }
            Err(_) => None,
        }
    }

    /// Whether the item of `id` was found damaged in this run.
    pub fn is_damaged(&self, id: &LoginId) -> bool {
        self.damaged.borrow().contains(id)
    }

    /// The password of `id` for an auto-fill: only when the gate is open
    /// already, never asking (a page load must not prompt). `None` when
    /// locked, unreadable or damaged.
    pub fn password_if_unlocked(&self, id: &LoginId) -> Option<Secret> {
        let mut password = None;
        self.gate.if_unlocked(|open| {
            if open {
                password = self.read_password(id);
            }
        });
        password
    }

    /// The generator's settings (Settings > Passwords).
    pub fn generator_settings(&self) -> GeneratorSettings {
        settings::password_generator()
    }

    /// Stores the generator's settings, kept within their limits.
    pub fn set_generator_settings(&self, generator: GeneratorSettings) {
        settings::set_password_generator(generator.clamped());
    }

    /// A new password for a field with `site` rules. Needs no unlock: it
    /// reveals nothing saved. `None` when the site's limits contradict
    /// each other or the system's random source failed.
    pub fn generate(&self, site: &SiteRules) -> Option<Generated> {
        generator::generate_for(self.generator_settings(), site, &mut SystemRandom)
    }

    /// The last weak and reused check, while it is still valid
    /// (`strength::report_still_valid`): the manager is still unlocked (a
    /// minute with "every time"), it has not locked since, and no login
    /// changed. A report no longer valid is dropped.
    pub fn security_report(&self) -> Option<SecurityReport> {
        let timeout = self.gate.timeout();
        let unlocked = self.gate.is_unlocked();
        let mut security = self.security.borrow_mut();
        let expired = security.as_ref().is_some_and(|(_, made)| {
            !strength::report_still_valid(timeout, unlocked, made.elapsed())
        });
        if expired {
            security.take();
        }
        security.as_ref().map(|(report, _)| report.clone())
    }

    /// Checks every login for weak and reused passwords after the gate
    /// lets it through; `then` gets whether a report was made. Each
    /// password is read once, judged, hashed under a key made for this
    /// check alone, and wiped; only ids and reasons are kept, in memory.
    pub fn check_security(&self, reason: &str, then: impl FnOnce(bool) + 'static) {
        self.gate.with_access(reason, move |allowed| {
            let made = allowed && with(|manager| manager.make_security_report());
            then(made);
        });
    }

    /// Makes the weak and reused report now (the gate let it through);
    /// whether one was made: not when the system gave no random key.
    fn make_security_report(&self) -> bool {
        let Ok(key) = EphemeralKey::new() else {
            return false;
        };
        let checks: Vec<_> = self
            .logins()
            .into_iter()
            .filter_map(|login| {
                let password = self.read_password(&login.id)?;
                let weakness = strength::weakness(password.expose());
                let fingerprint = key.hash(password.expose().as_bytes());
                Some((login.id, weakness, fingerprint))
            })
            .collect();
        let report = SecurityReport::from_checks(checks);
        *self.security.borrow_mut() = Some((report, Instant::now()));
        true
    }

    /// Reads every login for an export, after a fresh unlock (asked even
    /// inside the unlock window, decision 80, 8A); `then` gets the CSV
    /// text, or `None` when the gate refused. Damaged and unreadable
    /// items are left out and counted. Nothing of it is logged.
    pub fn export(&self, reason: &str, then: impl FnOnce(Option<ExportText>) + 'static) {
        self.gate.with_fresh_access(reason, move |allowed| {
            let text = allowed.then(|| with(|manager| manager.export_text()));
            then(text);
        });
    }

    /// The CSV of every readable login, each with its code's URI when it
    /// has a code wong can read (the export's fresh authentication covers
    /// the codes too: `codes::access::CodeRead::Export`).
    fn export_text(&self) -> ExportText {
        let logins = self.logins();
        let read: Vec<(LoginMetadata, Secret, Option<Secret>)> = logins
            .iter()
            .filter_map(|login| {
                let password = self.read_password(&login.id)?;
                Some((login.clone(), password, self.code_uri_for_export(login)))
            })
            .collect();
        let text = export::bitwarden_csv(
            read.iter()
                .map(|(login, password, code)| (login, password, code.as_ref())),
        );
        crate::services::crash_journal::note("passwords exported");
        ExportText {
            text,
            exported: read.len(),
            left_out: logins.len() - read.len(),
        }
    }

    /// Asks the lock gate for an operation that needs no single password
    /// (an import).
    pub fn unlock(&self, reason: &str, then: impl FnOnce(bool) + 'static) {
        self.gate.with_access(reason, then);
    }

    /// Whether the gate is open now.
    pub fn is_unlocked(&self) -> bool {
        self.gate.is_unlocked()
    }

    /// How long the manager stays unlocked after an authentication.
    pub fn lock_timeout(&self) -> LockTimeout {
        self.gate.timeout()
    }

    /// Stores `timeout` and applies it to the unlock in progress too. A
    /// longer one weakens the lock: the caller asks the gate first
    /// (security review L10).
    pub fn set_lock_timeout(&self, timeout: LockTimeout) {
        settings::set_password_lock_timeout(timeout);
        self.gate.set_timeout(timeout);
    }

    /// What importing `parsed` into `target` would do. Reads the stored
    /// passwords of logins that share site and user name, to tell a
    /// duplicate from a conflict; call only once the gate let the import
    /// through.
    pub fn import_plan(&self, parsed: &ParsedImport, target: &ImportTarget) -> ImportPlan {
        let logins = self.logins();
        import::plan(
            parsed,
            target,
            &logins,
            |login, imported| {
                self.store
                    .password(&login.id)
                    .is_ok_and(|stored| stored.same_as(imported))
            },
            |id| self.has_code(id),
        )
    }

    /// Adds the logins `plan` chose. Returns how many logins were saved and
    /// the first error, if any stopped a login or its code. A login whose
    /// code could not be stored is still saved, and counted (the error
    /// says that something was left out).
    pub fn import(
        &self,
        parsed: &ParsedImport,
        plan: &ImportPlan,
        target: &ImportTarget,
    ) -> (usize, Option<StoreError>) {
        let mut saved = 0;
        let mut first_error = None;
        for index in &plan.to_add {
            let Some(imported) = parsed.logins.get(*index) else {
                continue;
            };
            let added = new_login_id().and_then(|id| {
                let login = import::metadata_for(imported, target, id, now_seconds());
                self.store.add(&login, &imported.password).map(|()| login)
            });
            let login = match added {
                Ok(login) => login,
                Err(error) => {
                    first_error.get_or_insert(error);
                    continue;
                }
            };
            saved += 1;
            if let Some(code) = &imported.code
                && let Err(error) = self.store_code(&login, code)
            {
                first_error.get_or_insert(error);
            }
        }
        let logins = self.logins();
        for (index, login_id) in &plan.codes_for_saved {
            let code = parsed
                .logins
                .get(*index)
                .and_then(|imported| imported.code.as_ref());
            let login = logins.iter().find(|login| login.id == *login_id);
            if let (Some(code), Some(login)) = (code, login)
                && let Err(error) = self.store_code(login, code)
            {
                first_error.get_or_insert(error);
            }
        }
        self.changed();
        crate::services::crash_journal::note("passwords imported");
        (saved, first_error)
    }

    /// Drops the cached listing and the weak and reused check, and tells
    /// the interface.
    fn changed(&self) {
        self.listing.borrow_mut().take();
        self.code_listing.borrow_mut().take();
        self.security.borrow_mut().take();
        change_notices::post(Change::Passwords);
    }
}

/// A new random login id, from the system's secure random source.
fn new_login_id() -> Result<LoginId, StoreError> {
    let mut bytes = [0u8; 16];
    super::random::fill(&mut bytes).map_err(StoreError::Unavailable)?;
    Ok(LoginId::from_random_bytes(bytes))
}

/// Seconds since 1970.
fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::model::passwords::codes::access::CodeLock;
    use crate::model::passwords::store::MemoryStore;

    /// Says yes and counts.
    pub(in crate::services::passwords) struct CountingAuthenticator(
        pub std::rc::Rc<std::cell::Cell<usize>>,
    );

    /// A manager over `store` that never touches the settings.
    fn testing(
        store: Box<dyn LoginStore>,
        authenticator: Box<dyn Authenticator>,
        timeout: LockTimeout,
        code_lock: CodeLock,
    ) -> PasswordManager {
        PasswordManager {
            store,
            gate: LockGate::new(MonotonicClock, authenticator, timeout),
            listing: RefCell::new(None),
            damaged: RefCell::new(std::collections::HashSet::new()),
            security: RefCell::new(None),
            code_listing: RefCell::new(None),
            damaged_codes: RefCell::new(std::collections::HashSet::new()),
            fill_operations: Cell::new(0),
            code_lock: Cell::new(code_lock),
            copy_after_fill: Cell::new(true),
            persists_settings: false,
        }
    }

    /// Makes a test manager the app's manager for this test's thread
    /// (each test runs on a thread of its own), so the gate's callbacks,
    /// which reach the manager through [`with`], find it.
    pub(in crate::services::passwords) fn install_for_test(
        store: Box<dyn LoginStore>,
        authenticator: Box<dyn Authenticator>,
        timeout: LockTimeout,
        code_lock: CodeLock,
    ) {
        let manager = testing(store, authenticator, timeout, code_lock);
        MANAGER.with(|cell| {
            assert!(cell.set(manager).is_ok(), "one manager per test thread");
        });
    }

    thread_local! {
        /// Set by a test that wants every prompt refused.
        pub(in crate::services::passwords) static REFUSE: std::cell::Cell<bool> =
            const { std::cell::Cell::new(false) };
    }

    impl Authenticator for CountingAuthenticator {
        fn authenticate(&self, _reason: &str, done: Box<dyn FnOnce(bool)>) {
            self.0.set(self.0.get() + 1);
            done(!REFUSE.get());
        }
    }

    fn submission(password: &str) -> Submission {
        Submission {
            origin: Origin::parse("https://example.com").unwrap(),
            username: "alice".to_string(),
            password: Secret::new(password.to_string()),
            action: None,
            generated: false,
        }
    }

    #[test]
    fn saving_then_submitting_a_new_password_offers_an_update() {
        let prompts = std::rc::Rc::new(std::cell::Cell::new(0));
        let manager = testing(
            Box::new(MemoryStore::new()),
            Box::new(CountingAuthenticator(prompts.clone())),
            LockTimeout::DEFAULT,
            CodeLock::DEFAULT,
        );
        let place = Place::Shared;
        let first = submission("fake-one");
        assert_eq!(manager.offer(&first, &place), Offer::Save);
        let id = manager.save(&first, &place, false).unwrap();
        assert_eq!(
            manager.offer(&submission("fake-one"), &place),
            Offer::Nothing(save_offer::Quiet::AlreadySaved)
        );
        assert_eq!(
            manager.offer(&submission("fake-two"), &place),
            Offer::Update(id.clone())
        );
        manager
            .update_password(&id, &Secret::new("fake-two".to_string()))
            .unwrap();
        assert_eq!(
            manager.offer(&submission("fake-two"), &place),
            Offer::Nothing(save_offer::Quiet::AlreadySaved)
        );
        assert_eq!(prompts.get(), 0, "saving and comparing never prompt");
        assert_eq!(
            manager
                .matching(
                    &Origin::parse("https://example.com").unwrap(),
                    &Place::Private
                )
                .len(),
            1
        );
        assert!(
            manager
                .save(&submission("fake"), &Place::Private, false)
                .is_err()
        );
    }

    /// A store whose code writes always fail, as a refused Keychain write
    /// would; everything else goes to a `MemoryStore`.
    struct CodeWritesFail(MemoryStore);

    impl LoginStore for CodeWritesFail {
        fn list(&self) -> Result<Listing, StoreError> {
            self.0.list()
        }
        fn add(&self, login: &LoginMetadata, password: &Secret) -> Result<(), StoreError> {
            self.0.add(login, password)
        }
        fn update_metadata(&self, login: &LoginMetadata) -> Result<(), StoreError> {
            self.0.update_metadata(login)
        }
        fn update_password(&self, id: &LoginId, password: &Secret) -> Result<(), StoreError> {
            self.0.update_password(id, password)
        }
        fn password(&self, id: &LoginId) -> Result<Secret, StoreError> {
            self.0.password(id)
        }
        fn delete(&self, id: &LoginId) -> Result<(), StoreError> {
            self.0.delete(id)
        }
        fn list_codes(&self) -> Result<CodeListing, StoreError> {
            self.0.list_codes()
        }
        fn add_code(
            &self,
            _login: &LoginMetadata,
            _code: &crate::model::passwords::codes::record::CodeMetadata,
            _key: &crate::model::passwords::codes::CodeKey,
        ) -> Result<(), StoreError> {
            Err(StoreError::Unavailable(-1))
        }
        fn code_key(
            &self,
            login: &LoginMetadata,
        ) -> Result<
            (
                crate::model::passwords::codes::record::CodeMetadata,
                crate::model::passwords::codes::CodeKey,
            ),
            StoreError,
        > {
            self.0.code_key(login)
        }
        fn delete_code(&self, login: &LoginId) -> Result<(), StoreError> {
            self.0.delete_code(login)
        }
    }

    #[test]
    fn an_imported_login_whose_code_fails_is_still_counted() {
        let manager = testing(
            Box::new(CodeWritesFail(MemoryStore::new())),
            Box::new(CountingAuthenticator(std::rc::Rc::default())),
            LockTimeout::DEFAULT,
            CodeLock::DEFAULT,
        );
        let code = crate::model::passwords::codes::uri::parse("JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP")
            .expect("a valid fake key");
        let mut parsed = ParsedImport::default();
        parsed.logins.push(import::ImportedLogin {
            origin: Origin::parse("https://example.com").unwrap(),
            username: "alice".to_string(),
            password: Secret::new("fake".to_string()),
            code: Some(code),
        });
        let plan = ImportPlan {
            to_add: vec![0],
            ..ImportPlan::default()
        };
        let target = ImportTarget::Container(String::new());
        let (saved, error) = manager.import(&parsed, &plan, &target);
        assert_eq!(saved, 1, "the login itself was written");
        assert_eq!(manager.logins().len(), 1);
        assert_eq!(error, Some(StoreError::Unavailable(-1)));
    }

    #[test]
    fn login_ids_are_random() {
        assert_ne!(new_login_id().unwrap(), new_login_id().unwrap());
    }
}
