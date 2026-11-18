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
//! one operation the lock gate has let through.

#[cfg(test)]
use std::cell::RefCell;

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

/// A place logins are kept.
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
}

/// Logins in memory, for tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore {
    entries: RefCell<Vec<(LoginMetadata, Secret)>>,
    /// Counted into [`Listing::unreadable`], as if foreign items were there.
    pub unreadable: usize,
}

#[cfg(test)]
impl MemoryStore {
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.borrow().is_empty()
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
