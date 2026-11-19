//! Where logins are kept, behind one small trait (ADR 0048, "The items").
//!
//! [`LoginStore`] is what the rest of wong uses. The Keychain store in
//! `services::passwords::keychain` implements it for real; [`MemoryStore`]
//! implements it in memory for tests, so the rules above the store
//! (saving, updating, importing, filling) are tested without touching
//! anyone's Keychain.
//!
//! The trait never hands out passwords in bulk: [`LoginStore::list`]
//! returns metadata, and [`LoginStore::password`] reads one password, for
//! one operation the lock gate has let through. Verification codes (phase
//! 3, ADR 0049) follow the same pattern: [`LoginStore::list_codes`] lists
//! them without a key, and [`LoginStore::code_key`] reads one key, checked
//! against its login.

#[cfg(test)]
use std::cell::RefCell;

use super::codes::CodeKey;
use super::codes::record::CodeMetadata;
use super::login::{LoginId, LoginMetadata};
use super::secret::Secret;

/// What can go wrong in a store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// No login with that id.
    NotFound,
    /// A login with that id exists already.
    Duplicate,
    /// The item's listed details do not match what its secret is bound to
    /// (changed outside wong), or its secret is not what wong writes. It
    /// is never filled or shown (security review M5).
    Damaged,
    /// The store said no, or is not reachable (the Keychain is locked or
    /// refused access); carries the system's status code when there is
    /// one.
    Unavailable(i32),
}

/// What a listing found: the logins wong can use, and how many items in
/// its service it could not read (they stay untouched).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub logins: Vec<LoginMetadata>,
    pub unreadable: usize,
}

/// What a listing of codes found: the codes wong can use, and how many
/// code items it could not read (they stay untouched).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeListing {
    pub codes: Vec<CodeMetadata>,
    pub unreadable: usize,
}

/// A place logins and their verification codes are kept.
pub trait LoginStore {
    /// Every login's metadata. Reads no password.
    fn list(&self) -> Result<Listing, StoreError>;
    /// Adds a new login with its password.
    fn add(&self, login: &LoginMetadata, password: &Secret) -> Result<(), StoreError>;
    /// Replaces the metadata of the login with `login.id`.
    fn update_metadata(&self, login: &LoginMetadata) -> Result<(), StoreError>;
    /// Replaces the password of the login with `id`.
    fn update_password(&self, id: &LoginId, password: &Secret) -> Result<(), StoreError>;
    /// The password of the login with `id`.
    fn password(&self, id: &LoginId) -> Result<Secret, StoreError>;
    /// Removes the login with `id`.
    fn delete(&self, id: &LoginId) -> Result<(), StoreError>;

    /// Checks that the login with `id` is what its secret is bound to,
    /// reading nothing out: a code is used only for a login whose own
    /// item is intact. The password read for the check is wiped at once.
    fn verify_binding(&self, id: &LoginId) -> Result<(), StoreError> {
        self.password(id).map(drop)
    }

    /// Every code's metadata. Reads no key.
    fn list_codes(&self) -> Result<CodeListing, StoreError>;
    /// Adds `code` with `key` for `login`; a login has at most one code,
    /// so a second is [`StoreError::Duplicate`].
    fn add_code(
        &self,
        login: &LoginMetadata,
        code: &CodeMetadata,
        key: &CodeKey,
    ) -> Result<(), StoreError>;
    /// The code of `login` and its key, once the code item's secret is
    /// checked against its attributes and against `login`
    /// (`codes::record::binding_holds`); [`StoreError::Damaged`] when it
    /// is not what it is bound to.
    fn code_key(&self, login: &LoginMetadata) -> Result<(CodeMetadata, CodeKey), StoreError>;
    /// Removes the code of the login with `login`.
    fn delete_code(&self, login: &LoginId) -> Result<(), StoreError>;
}

/// A code item in the memory store: its login, its generic attribute and
/// its secret.
#[cfg(test)]
type CodeItem = (LoginId, Vec<u8>, Vec<u8>);

/// Logins in memory, for tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore {
    entries: RefCell<Vec<(LoginMetadata, Secret)>>,
    /// Code items as the Keychain holds them: the login, the generic
    /// attribute and the secret, both encoded as `codes::record` writes
    /// them, so the tests read them back through the same checks.
    codes: RefCell<Vec<CodeItem>>,
    /// Counted into [`Listing::unreadable`], as if foreign items were there.
    pub unreadable: usize,
}

#[cfg(test)]
impl MemoryStore {
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.borrow().is_empty() && self.codes.borrow().is_empty()
    }

    /// Replaces the generic attribute of `login`'s code item, as another
    /// program could: for the tests of the binding.
    pub fn tamper_code_attributes(&self, login: &LoginId, generic: Vec<u8>) {
        for (owner, stored, _) in self.codes.borrow_mut().iter_mut() {
            if owner == login {
                *stored = generic.clone();
            }
        }
    }
}

#[cfg(test)]
impl LoginStore for MemoryStore {
    fn list(&self) -> Result<Listing, StoreError> {
        Ok(Listing {
            logins: self
                .entries
                .borrow()
                .iter()
                .map(|(login, _)| login.clone())
                .collect(),
            unreadable: self.unreadable,
        })
    }

    fn add(&self, login: &LoginMetadata, password: &Secret) -> Result<(), StoreError> {
        let mut entries = self.entries.borrow_mut();
        if entries.iter().any(|(saved, _)| saved.id == login.id) {
            return Err(StoreError::Duplicate);
        }
        entries.push((login.clone(), password.duplicate()));
        Ok(())
    }

    fn update_metadata(&self, login: &LoginMetadata) -> Result<(), StoreError> {
        let mut entries = self.entries.borrow_mut();
        let entry = entries
            .iter_mut()
            .find(|(saved, _)| saved.id == login.id)
            .ok_or(StoreError::NotFound)?;
        entry.0 = login.clone();
        Ok(())
    }

    fn update_password(&self, id: &LoginId, password: &Secret) -> Result<(), StoreError> {
        let mut entries = self.entries.borrow_mut();
        let entry = entries
            .iter_mut()
            .find(|(saved, _)| saved.id == *id)
            .ok_or(StoreError::NotFound)?;
        entry.1 = password.duplicate();
        Ok(())
    }

    fn password(&self, id: &LoginId) -> Result<Secret, StoreError> {
        self.entries
            .borrow()
            .iter()
            .find(|(saved, _)| saved.id == *id)
            .map(|(_, password)| password.duplicate())
            .ok_or(StoreError::NotFound)
    }

    fn delete(&self, id: &LoginId) -> Result<(), StoreError> {
        let mut entries = self.entries.borrow_mut();
        let before = entries.len();
        entries.retain(|(saved, _)| saved.id != *id);
        if entries.len() == before {
            Err(StoreError::NotFound)
        } else {
            Ok(())
        }
    }

    fn list_codes(&self) -> Result<CodeListing, StoreError> {
        use super::codes::record::{account_for, decode_metadata};
        let mut listing = CodeListing::default();
        for (login, generic, _) in self.codes.borrow().iter() {
            match decode_metadata(&account_for(login), Some(generic)) {
                Ok(code) => listing.codes.push(code),
                Err(_) => listing.unreadable += 1,
            }
        }
        Ok(listing)
    }

    fn add_code(
        &self,
        login: &LoginMetadata,
        code: &CodeMetadata,
        key: &CodeKey,
    ) -> Result<(), StoreError> {
        use super::codes::record::{encode_metadata, encode_secret};
        let mut codes = self.codes.borrow_mut();
        if codes.iter().any(|(owner, _, _)| *owner == login.id) {
            return Err(StoreError::Duplicate);
        }
        codes.push((
            login.id.clone(),
            encode_metadata(code),
            encode_secret(code, login, key),
        ));
        Ok(())
    }

    fn code_key(&self, login: &LoginMetadata) -> Result<(CodeMetadata, CodeKey), StoreError> {
        use super::codes::record::{account_for, binding_holds, decode_metadata, decode_secret};
        let codes = self.codes.borrow();
        let (_, generic, secret) = codes
            .iter()
            .find(|(owner, _, _)| *owner == login.id)
            .ok_or(StoreError::NotFound)?;
        let code = decode_metadata(&account_for(&login.id), Some(generic))
            .map_err(|_| StoreError::Damaged)?;
        let record = decode_secret(secret.clone()).map_err(|_| StoreError::Damaged)?;
        if !binding_holds(&code, login, &record) {
            return Err(StoreError::Damaged);
        }
        Ok((code, record.key))
    }

    fn delete_code(&self, login: &LoginId) -> Result<(), StoreError> {
        let mut codes = self.codes.borrow_mut();
        let before = codes.len();
        codes.retain(|(owner, _, _)| owner != login);
        if codes.len() == before {
            Err(StoreError::NotFound)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::passwords::origin::Origin;

    fn login(byte: u8) -> LoginMetadata {
        LoginMetadata::new(
            LoginId::from_random_bytes([byte; 16]),
            Origin::parse("https://example.com").unwrap(),
            "alice",
            "",
            1,
        )
    }

    #[test]
    fn the_memory_store_keeps_logins_and_passwords_apart() {
        let store = MemoryStore::new();
        let first = login(1);
        store
            .add(&first, &Secret::new("fake-one".to_string()))
            .unwrap();
        assert_eq!(
            store.add(&first, &Secret::new("fake-again".to_string())),
            Err(StoreError::Duplicate)
        );
        assert_eq!(store.list().unwrap().logins, vec![first.clone()]);
        assert_eq!(store.password(&first.id).unwrap().expose(), "fake-one");

        store
            .update_password(&first.id, &Secret::new("fake-two".to_string()))
            .unwrap();
        assert_eq!(store.password(&first.id).unwrap().expose(), "fake-two");

        let mut changed = first.clone();
        changed.all_containers = true;
        store.update_metadata(&changed).unwrap();
        assert!(store.list().unwrap().logins[0].all_containers);

        store.delete(&first.id).unwrap();
        assert!(store.is_empty());
        assert_eq!(store.delete(&first.id), Err(StoreError::NotFound));
        assert_eq!(store.password(&first.id).err(), Some(StoreError::NotFound));
        assert_eq!(store.update_metadata(&first), Err(StoreError::NotFound));
    }
}
