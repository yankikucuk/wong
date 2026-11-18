//! The one password manager of the app: the store, the lock gate and the
//! settings the rules need, behind a small API for the interface (ADR
//! 0048, "Data flow").

use std::cell::{OnceCell, RefCell};
use std::time::Instant;

use crate::model::passwords::import::{self, ImportPlan, ImportTarget, ParsedImport};
use crate::model::passwords::lock::{Authenticator, Clock, LockGate, LockTimeout};
use crate::model::passwords::login::{LoginId, LoginMetadata, Place};
use crate::model::passwords::matching;
use crate::model::passwords::never_list::{NeverEntry, NeverList};
use crate::model::passwords::origin::Origin;
use crate::model::passwords::save_offer::{self, Offer, Submission};
use crate::model::passwords::secret::Secret;
use crate::model::passwords::store::{Listing, LoginStore, StoreError};
use crate::services::change_notices::{self, Change};
use crate::services::settings;

use super::authenticator;
use super::keychain::KeychainStore;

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
    /// window).
    pub fn save(&self, submission: &Submission, place: &Place) -> Result<LoginId, StoreError> {
        let container = place.container_key().ok_or(StoreError::Unavailable(0))?;
        let login = LoginMetadata::new(
            new_login_id()?,
            submission.origin.clone(),
            &submission.username,
            container,
            now_seconds(),
        );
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

    pub fn delete(&self, id: &LoginId) -> Result<(), StoreError> {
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

    /// Asks the lock gate for an operation that needs no single password
    /// (an import).
    pub fn unlock(&self, reason: &str, then: impl FnOnce(bool) + 'static) {
        self.gate.with_access(reason, then);
    }

    /// Whether the gate is open now.
    pub fn is_unlocked(&self) -> bool {
        self.gate.is_unlocked()
    }

    pub fn lock_timeout(&self) -> LockTimeout {
        self.gate.timeout()
    }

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
        import::plan(parsed, target, &logins, |login, imported| {
            self.store
                .password(&login.id)
                .is_ok_and(|stored| stored.same_as(imported))
        })
    }

    /// Adds the logins `plan` chose. Returns how many were saved and the
    /// first error, if any stopped one.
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
            let result = new_login_id().and_then(|id| {
                let login = import::metadata_for(imported, target, id, now_seconds());
                self.store.add(&login, &imported.password)
            });
            match result {
                Ok(()) => saved += 1,
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        self.changed();
        crate::services::crash_journal::note("passwords imported");
        (saved, first_error)
    }

    /// Drops the cached listing and tells the interface.
    fn changed(&self) {
        self.listing.borrow_mut().take();
        change_notices::post(Change::Passwords);
    }
}

/// A new random login id, from the system's secure random source.
fn new_login_id() -> Result<LoginId, StoreError> {
    let mut bytes = [0u8; 16];
    // SAFETY: `bytes` is a valid buffer of the given length.
    let status = unsafe {
        objc2_security::SecRandomCopyBytes(
            std::ptr::null(),
            bytes.len(),
            std::ptr::NonNull::from(&mut bytes).cast(),
        )
    };
    if status == 0 {
        Ok(LoginId::from_random_bytes(bytes))
    } else {
        Err(StoreError::Unavailable(status))
    }
}

/// Seconds since 1970.
fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::passwords::store::MemoryStore;

    /// Says yes and counts.
    struct CountingAuthenticator(std::rc::Rc<std::cell::Cell<usize>>);

    impl Authenticator for CountingAuthenticator {
        fn authenticate(&self, _reason: &str, done: Box<dyn FnOnce(bool)>) {
            self.0.set(self.0.get() + 1);
            done(true);
        }
    }

    fn submission(password: &str) -> Submission {
        Submission {
            origin: Origin::parse("https://example.com").unwrap(),
            username: "alice".to_string(),
            password: Secret::new(password.to_string()),
            action: None,
        }
    }

    #[test]
    fn saving_then_submitting_a_new_password_offers_an_update() {
        let prompts = std::rc::Rc::new(std::cell::Cell::new(0));
        let manager = PasswordManager {
            store: Box::new(MemoryStore::new()),
            gate: LockGate::new(
                MonotonicClock,
                Box::new(CountingAuthenticator(prompts.clone())),
                LockTimeout::DEFAULT,
            ),
            listing: RefCell::new(None),
            damaged: RefCell::new(std::collections::HashSet::new()),
        };
        let place = Place::Shared;
        let first = submission("fake-one");
        assert_eq!(manager.offer(&first, &place), Offer::Save);
        let id = manager.save(&first, &place).unwrap();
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
        assert!(manager.save(&submission("fake"), &Place::Private).is_err());
    }

    #[test]
    fn login_ids_are_random() {
        assert_ne!(new_login_id().unwrap(), new_login_id().unwrap());
    }
}
