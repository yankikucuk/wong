//! The Keychain store of wong's logins (project decision 80, 1A; ADR 0048,
//! "Storage").
//!
//! One generic-password item per login in the user's login keychain: the
//! login's id is its account; its secret is the password bound to its
//! origin, container, switches and user name; its generic attribute
//! repeats that metadata for listing without reading any secret
//! (`model::passwords::keychain_record`). The secret is the authority:
//! reading a password checks the attributes against it, and an item whose
//! attributes were changed outside wong is [`StoreError::Damaged`]. Every
//! query names wong's service ([`service_name`]), so wong never reads,
//! lists or deletes another program's items.
//!
//! Why no access-control flag: an item that asks for Touch ID itself
//! needs the data protection keychain, which needs a keychain access group
//! in wong's signature, which macOS grants only with a provisioning
//! profile this project does not have yet (measured in ADR 0048). The
//! lock gate (`model::passwords::lock`) asks instead, before wong reads a
//! password for the user.
//!
//! Verification codes (phase 3, ADR 0049) live in the same service, one
//! item per code with the account `code.<login id>`
//! (`model::passwords::codes::record`), so the debug service below keeps
//! test codes away from real ones too. The login listing skips code items;
//! the code listing reads only them.
//!
//! Debug builds keep away from release items (their service name carries
//! `.dev.` and the executable's name) and switch the Keychain's own
//! prompts off, so a development build never puts a system dialog on
//! screen: what it may not read fails instead.

use std::ptr;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFRetained, CFString, CFType};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
use objc2_security::{
    SecItemAdd, SecItemCopyMatching, SecItemDelete, SecItemUpdate, kSecAttrAccount,
    kSecAttrDescription, kSecAttrGeneric, kSecAttrLabel, kSecAttrService, kSecClass,
    kSecClassGenericPassword, kSecMatchLimit, kSecMatchLimitAll, kSecMatchLimitOne,
    kSecReturnAttributes, kSecReturnData, kSecValueData,
};

use crate::model::passwords::codes::CodeKey;
use crate::model::passwords::codes::record::{self as code_record, CodeMetadata};
use crate::model::passwords::keychain_record::{self, ITEM_DESCRIPTION, SecretFormat, StoredLogin};
use crate::model::passwords::login::{LoginId, LoginMetadata};
use crate::model::passwords::secret::{Secret, wipe};
use crate::model::passwords::store::{CodeListing, Listing, LoginStore, StoreError};

/// The service of a release build's items.
pub const RELEASE_SERVICE: &str = "com.playerberry.wong.passwords";

/// `errSecItemNotFound`.
const ITEM_NOT_FOUND: i32 = -25300;
/// `errSecDuplicateItem`.
const DUPLICATE_ITEM: i32 = -25299;

/// The Keychain service wong's logins are stored under: [`RELEASE_SERVICE`]
/// in a release build; in a debug build that name plus `.dev.` and the
/// executable's name, so test builds never meet the real logins and each
/// uniquely named test binary has its own.
pub fn service_name() -> String {
    if cfg!(debug_assertions) {
        format!("{RELEASE_SERVICE}.dev.{}", executable_name())
    } else {
        RELEASE_SERVICE.to_string()
    }
}

/// The running executable's file name, reduced to characters a service
/// name can safely hold.
fn executable_name() -> String {
    let name = std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "wong".to_string());
    name.chars()
        .filter(|character| character.is_ascii_alphanumeric() || "._-".contains(*character))
        .collect()
}

/// wong's logins in the login keychain.
pub struct KeychainStore {
    service: String,
}

impl KeychainStore {
    /// The store of this build's service ([`service_name`]). A debug build
    /// also switches the Keychain's own prompts off here.
    pub fn new() -> KeychainStore {
        #[cfg(debug_assertions)]
        silence_keychain_prompts();
        KeychainStore {
            service: service_name(),
        }
    }

    /// The service this store reads and writes.
    #[cfg(test)]
    pub fn service(&self) -> &str {
        &self.service
    }

    /// A query for wong's generic passwords, with `extra` pairs added.
    fn query(&self, extra: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
        let service = CFString::from_str(&self.service);
        let mut pairs: Vec<(&CFString, &CFType)> = vec![
            // SAFETY: Security.framework's constants live for the process.
            (
                unsafe { kSecClass },
                unsafe { kSecClassGenericPassword }.as_ref(),
            ),
            (unsafe { kSecAttrService }, service.as_ref()),
        ];
        pairs.extend_from_slice(extra);
        dictionary(&pairs)
    }
}

impl Default for KeychainStore {
    fn default() -> KeychainStore {
        KeychainStore::new()
    }
}

impl LoginStore for KeychainStore {
    fn list(&self) -> Result<Listing, StoreError> {
        let mut listing = Listing::default();
        for item in self.all_items()?.iter() {
            // Code items belong to the code listing, not here.
            if item_account(&item).is_some_and(|account| code_record::is_code_account(&account)) {
                continue;
            }
            match read_item(&item) {
                Some(stored) => listing.logins.push(stored.metadata),
                None => listing.unreadable += 1,
            }
        }
        Ok(listing)
    }

    fn add(&self, login: &LoginMetadata, password: &Secret) -> Result<(), StoreError> {
        let account = CFString::from_str(login.id.as_str());
        let label = CFString::from_str(&keychain_record::label(login));
        let description = CFString::from_str(ITEM_DESCRIPTION);
        let generic = CFData::from_bytes(&keychain_record::encode(login));
        let mut bound = keychain_record::encode_secret(login, password);
        let secret = CFData::from_bytes(&bound);
        wipe(&mut bound);
        // SAFETY: Security.framework's constants live for the process.
        let attributes = self.query(&[
            (unsafe { kSecAttrAccount }, account.as_ref()),
            (unsafe { kSecAttrLabel }, label.as_ref()),
            (unsafe { kSecAttrDescription }, description.as_ref()),
            (unsafe { kSecAttrGeneric }, generic.as_ref()),
            (unsafe { kSecValueData }, secret.as_ref()),
        ]);
        // SAFETY: well-formed attributes; no result is asked for.
        let status = unsafe { SecItemAdd(attributes.as_opaque(), ptr::null_mut()) };
        status_result(status)
    }

    /// Rewrites the item for the new metadata: the attributes and the
    /// secret's binding, keeping the password (which must still match the
    /// attributes it was listed with).
    fn update_metadata(&self, login: &LoginMetadata) -> Result<(), StoreError> {
        let (stored, password) = self.read_checked(&login.id)?;
        if stored.metadata.id != login.id {
            return Err(StoreError::Damaged);
        }
        self.write_bound(login, &password)
    }

    fn update_password(&self, id: &LoginId, password: &Secret) -> Result<(), StoreError> {
        let (stored, _old) = self.read_checked(id)?;
        self.write_bound(&stored.metadata, password)
    }

    /// The password, after checking that the item's attributes say what
    /// its secret is bound to. A format-1 item (bare password) is
    /// rewritten in the current format on the way.
    fn password(&self, id: &LoginId) -> Result<Secret, StoreError> {
        let (stored, password) = self.read_checked(id)?;
        if stored.format == SecretFormat::Legacy {
            self.write_bound(&stored.metadata, &password)?;
        }
        Ok(password)
    }

    fn delete(&self, id: &LoginId) -> Result<(), StoreError> {
        self.delete_account(id.as_str())
    }

    fn list_codes(&self) -> Result<CodeListing, StoreError> {
        let mut listing = CodeListing::default();
        for item in self.all_items()?.iter() {
            let Some(account) = item_account(&item) else {
                continue;
            };
            if !code_record::is_code_account(&account) {
                continue;
            }
            match code_record::decode_metadata(&account, item_generic(&item).as_deref()) {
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
        if code.login != login.id {
            return Err(StoreError::Damaged);
        }
        let account = CFString::from_str(&code_record::account_for(&login.id));
        let label = CFString::from_str(&code_record::label(login));
        let description = CFString::from_str(code_record::ITEM_DESCRIPTION);
        let generic = CFData::from_bytes(&code_record::encode_metadata(code));
        let mut bound = code_record::encode_secret(code, login, key);
        let secret = CFData::from_bytes(&bound);
        wipe(&mut bound);
        // SAFETY: Security.framework's constants live for the process.
        let attributes = self.query(&[
            (unsafe { kSecAttrAccount }, account.as_ref()),
            (unsafe { kSecAttrLabel }, label.as_ref()),
            (unsafe { kSecAttrDescription }, description.as_ref()),
            (unsafe { kSecAttrGeneric }, generic.as_ref()),
            (unsafe { kSecValueData }, secret.as_ref()),
        ]);
        // SAFETY: well-formed attributes; no result is asked for.
        let status = unsafe { SecItemAdd(attributes.as_opaque(), ptr::null_mut()) };
        status_result(status)
    }

    /// The code of `login`, attributes and secret in one read, once the
    /// secret is checked against the attributes and the login.
    fn code_key(&self, login: &LoginMetadata) -> Result<(CodeMetadata, CodeKey), StoreError> {
        let account = code_record::account_for(&login.id);
        let item = self.read_account(&account)?;
        let code = code_record::decode_metadata(&account, item_generic(&item).as_deref())
            .map_err(|_| StoreError::Damaged)?;
        let data = item_data(&item).ok_or(StoreError::Damaged)?;
        let record = code_record::decode_secret(data).map_err(|_| StoreError::Damaged)?;
        if !code_record::binding_holds(&code, login, &record) {
            return Err(StoreError::Damaged);
        }
        Ok((code, record.key))
    }

    fn delete_code(&self, login: &LoginId) -> Result<(), StoreError> {
        self.delete_account(&code_record::account_for(login))
    }
}

impl KeychainStore {
    /// The item of `id`, attributes and secret in one read, with its
    /// password once the binding is checked: a format-2 secret must say
    /// exactly what the attributes say; a format-1 secret is the bare
    /// password (there is nothing to check it against).
    fn read_checked(&self, id: &LoginId) -> Result<(StoredLogin, Secret), StoreError> {
        let (stored, data) = self.read_full(id)?;
        match stored.format {
            SecretFormat::Legacy => {
                let password = Secret::from_bytes(data).ok_or(StoreError::Damaged)?;
                Ok((stored, password))
            }
            SecretFormat::Bound => {
                let record =
                    keychain_record::decode_secret(data).map_err(|_| StoreError::Damaged)?;
                if keychain_record::binding_matches(&stored.metadata, &record) {
                    Ok((stored, record.password))
                } else {
                    Err(StoreError::Damaged)
                }
            }
        }
    }

    /// The attributes and the secret bytes of the item of `id`.
    fn read_full(&self, id: &LoginId) -> Result<(StoredLogin, Vec<u8>), StoreError> {
        let item = self.read_account(id.as_str())?;
        let stored = read_item(&item).ok_or(StoreError::Damaged)?;
        let data = item_data(&item).ok_or(StoreError::Damaged)?;
        Ok((stored, data))
    }

    /// The item of wong's service with `account`: its attributes and its
    /// data, in one read.
    fn read_account(
        &self,
        account: &str,
    ) -> Result<Retained<NSDictionary<NSString, AnyObject>>, StoreError> {
        let account = CFString::from_str(account);
        let yes = CFBoolean::new(true);
        // SAFETY: Security.framework's constants live for the process.
        let query = self.query(&[
            (unsafe { kSecAttrAccount }, account.as_ref()),
            (unsafe { kSecReturnData }, yes.as_ref()),
            (unsafe { kSecReturnAttributes }, yes.as_ref()),
            (
                unsafe { kSecMatchLimit },
                unsafe { kSecMatchLimitOne }.as_ref(),
            ),
        ]);
        let mut result: *const CFType = ptr::null();
        // SAFETY: a well-formed query; `result` receives a +1 object.
        let status = unsafe { SecItemCopyMatching(query.as_opaque(), &mut result) };
        status_result(status)?;
        // SAFETY: with kSecReturnData, kSecReturnAttributes and
        // kSecMatchLimitOne the result is one CFDictionary (bridged to
        // NSDictionary) holding the attributes and the data; we own it.
        unsafe { Retained::from_raw(result.cast_mut().cast()) }
            .ok_or(StoreError::Unavailable(status))
    }

    /// Every item of wong's service, attributes only (logins and codes).
    fn all_items(
        &self,
    ) -> Result<Retained<NSArray<NSDictionary<NSString, AnyObject>>>, StoreError> {
        let yes = CFBoolean::new(true);
        // SAFETY: Security.framework's constants live for the process.
        let query = self.query(&[
            (unsafe { kSecReturnAttributes }, yes.as_ref()),
            (
                unsafe { kSecMatchLimit },
                unsafe { kSecMatchLimitAll }.as_ref(),
            ),
        ]);
        let mut result: *const CFType = ptr::null();
        // SAFETY: a well-formed query; `result` receives a +1 object.
        let status = unsafe { SecItemCopyMatching(query.as_opaque(), &mut result) };
        if status == ITEM_NOT_FOUND {
            return Ok(NSArray::new());
        }
        if status != 0 || result.is_null() {
            return Err(StoreError::Unavailable(status));
        }
        // SAFETY: with kSecReturnAttributes and kSecMatchLimitAll the
        // result is a CFArray of CFDictionary, toll-free bridged to these
        // Foundation types; we own the +1 reference.
        unsafe { Retained::from_raw(result.cast_mut().cast()) }
            .ok_or(StoreError::Unavailable(status))
    }

    /// Deletes the item of wong's service with `account`.
    fn delete_account(&self, account: &str) -> Result<(), StoreError> {
        let account = CFString::from_str(account);
        // SAFETY: Security.framework's constants live for the process.
        let query = self.query(&[(unsafe { kSecAttrAccount }, account.as_ref())]);
        // SAFETY: a well-formed query naming one item of wong's service.
        let status = unsafe { SecItemDelete(query.as_opaque()) };
        status_result(status)
    }

    /// Writes `login`'s attributes and its password bound to it.
    fn write_bound(&self, login: &LoginMetadata, password: &Secret) -> Result<(), StoreError> {
        let label = CFString::from_str(&keychain_record::label(login));
        let generic = CFData::from_bytes(&keychain_record::encode(login));
        let mut bound = keychain_record::encode_secret(login, password);
        let secret = CFData::from_bytes(&bound);
        wipe(&mut bound);
        // SAFETY: Security.framework's constants live for the process.
        let changes = dictionary(&[
            (unsafe { kSecAttrLabel }, label.as_ref()),
            (unsafe { kSecAttrGeneric }, generic.as_ref()),
            (unsafe { kSecValueData }, secret.as_ref()),
        ]);
        self.update(&login.id, &changes)
    }

    /// Applies `changes` to the item of the login with `id`.
    fn update(
        &self,
        id: &LoginId,
        changes: &CFDictionary<CFString, CFType>,
    ) -> Result<(), StoreError> {
        let account = CFString::from_str(id.as_str());
        // SAFETY: Security.framework's constants live for the process.
        let query = self.query(&[(unsafe { kSecAttrAccount }, account.as_ref())]);
        // SAFETY: both dictionaries are well formed.
        let status = unsafe { SecItemUpdate(query.as_opaque(), changes.as_opaque()) };
        status_result(status)
    }
}

/// The login an item's attributes describe, or `None` for one wong cannot
/// read (left alone).
fn read_item(item: &NSDictionary<NSString, AnyObject>) -> Option<StoredLogin> {
    let account = item_account(item)?;
    keychain_record::decode(&account, item_generic(item).as_deref()).ok()
}

/// An item's account attribute.
fn item_account(item: &NSDictionary<NSString, AnyObject>) -> Option<String> {
    // SAFETY: Security.framework's constants live for the process; a
    // CFString key is toll-free bridged to NSString.
    item.objectForKey(bridged(unsafe { kSecAttrAccount }))
        .and_then(|value| value.downcast::<NSString>().ok())
        .map(|account| account.to_string())
}

/// An item's generic attribute.
fn item_generic(item: &NSDictionary<NSString, AnyObject>) -> Option<Vec<u8>> {
    // SAFETY: as above.
    item.objectForKey(bridged(unsafe { kSecAttrGeneric }))
        .and_then(|value| value.downcast::<NSData>().ok())
        .map(|data| data.to_vec())
}

/// An item's data (its secret), when the query asked for it.
fn item_data(item: &NSDictionary<NSString, AnyObject>) -> Option<Vec<u8>> {
    // SAFETY: as above.
    item.objectForKey(bridged(unsafe { kSecValueData }))
        .and_then(|value| value.downcast::<NSData>().ok())
        .map(|data| data.to_vec())
}

/// A CFString constant as the NSString it is toll-free bridged to.
fn bridged(key: &CFString) -> &NSString {
    // SAFETY: CFString and NSString are toll-free bridged.
    unsafe { &*(key as *const CFString).cast::<NSString>() }
}

/// A Keychain query or attribute dictionary of `pairs`.
fn dictionary(pairs: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
    let keys: Vec<&CFString> = pairs.iter().map(|(key, _)| *key).collect();
    let values: Vec<&CFType> = pairs.iter().map(|(_, value)| *value).collect();
    CFDictionary::from_slices(&keys, &values)
}

/// A Security.framework status as the store's result: not found and
/// duplicate are told apart, anything else is unavailable with its code.
fn status_result(status: i32) -> Result<(), StoreError> {
    match status {
        0 => Ok(()),
        ITEM_NOT_FOUND => Err(StoreError::NotFound),
        DUPLICATE_ITEM => Err(StoreError::Duplicate),
        other => Err(StoreError::Unavailable(other)),
    }
}

/// Debug builds only: the Keychain answers "not allowed" instead of
/// showing its own dialogs ("wong wants to use your confidential
/// information", "keychain not found"), so a test build never puts a
/// system prompt on the screen of the person whose Keychain it is.
#[cfg(debug_assertions)]
fn silence_keychain_prompts() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: a process-wide switch with no other effect.
        #[allow(deprecated)]
        let _ = unsafe { objc2_security::SecKeychain::set_user_interaction_allowed(false) };
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_builds_never_use_the_release_service() {
        let service = service_name();
        assert!(
            service.starts_with(&format!("{RELEASE_SERVICE}.dev.")),
            "{service}"
        );
        assert!(service.len() > RELEASE_SERVICE.len() + ".dev.".len());
    }

    #[test]
    fn statuses_map_to_store_errors() {
        assert_eq!(status_result(0), Ok(()));
        assert_eq!(status_result(-25300), Err(StoreError::NotFound));
        assert_eq!(status_result(-25299), Err(StoreError::Duplicate));
        assert_eq!(status_result(-25308), Err(StoreError::Unavailable(-25308)));
    }

    /// Writes, reads and deletes an item of this test binary's own debug
    /// service in the real login keychain, then checks none is left. Not
    /// run by default (`cargo test keychain_round_trip -- --ignored`).
    #[test]
    #[ignore = "touches the login keychain (own debug service only)"]
    fn keychain_round_trip() {
        use crate::model::passwords::origin::Origin;
        let store = KeychainStore::new();
        assert!(store.service().contains(".dev."));
        let mut login = LoginMetadata::new(
            LoginId::from_random_bytes([0x42; 16]),
            Origin::parse("https://keychain-test.example").unwrap(),
            "fake-user",
            "",
            1,
        );
        store
            .add(&login, &Secret::new("fake-password-1".to_string()))
            .unwrap();
        assert_eq!(store.list().unwrap().logins, vec![login.clone()]);
        assert_eq!(
            store.password(&login.id).unwrap().expose(),
            "fake-password-1"
        );
        store
            .update_password(&login.id, &Secret::new("fake-password-2".to_string()))
            .unwrap();
        assert_eq!(
            store.password(&login.id).unwrap().expose(),
            "fake-password-2"
        );
        login.subdomains = true;
        store.update_metadata(&login).unwrap();
        assert!(store.list().unwrap().logins[0].subdomains);
        assert_eq!(
            store.password(&login.id).unwrap().expose(),
            "fake-password-2",
            "the binding follows an edit made through wong"
        );

        // Another program turns auto-fill on in the listed attributes: the
        // secret says off, so the item is damaged and never auto-filled.
        let mut filling = login.clone();
        filling.auto_fill = true;
        let generic = CFData::from_bytes(&keychain_record::encode(&filling));
        let changes = dictionary(&[(unsafe { kSecAttrGeneric }, generic.as_ref())]);
        store.update(&login.id, &changes).unwrap();
        assert!(store.list().unwrap().logins[0].auto_fill);
        assert_eq!(store.password(&login.id).err(), Some(StoreError::Damaged));
        // Put back as wong wrote it, then turned on through wong.
        let generic = CFData::from_bytes(&keychain_record::encode(&login));
        let changes = dictionary(&[(unsafe { kSecAttrGeneric }, generic.as_ref())]);
        store.update(&login.id, &changes).unwrap();
        store.update_metadata(&filling).unwrap();
        assert_eq!(
            store.password(&login.id).unwrap().expose(),
            "fake-password-2",
            "auto-fill turned on through wong is bound"
        );
        login.auto_fill = true;

        // Another program changes the listed origin: the item is damaged.
        let mut tampered = login.clone();
        tampered.origin = Origin::parse("https://evil.example").unwrap();
        let generic = CFData::from_bytes(&keychain_record::encode(&tampered));
        let changes = dictionary(&[(unsafe { kSecAttrGeneric }, generic.as_ref())]);
        store.update(&login.id, &changes).unwrap();
        assert_eq!(store.password(&login.id).err(), Some(StoreError::Damaged));
        store.delete(&login.id).unwrap();

        // A format-1 item (bare password) is read and rewritten bound.
        let legacy = LoginMetadata::new(
            LoginId::from_random_bytes([0x43; 16]),
            Origin::parse("https://legacy.example").unwrap(),
            "fake-legacy",
            "",
            1,
        );
        let account = CFString::from_str(legacy.id.as_str());
        let old_generic = String::from_utf8(keychain_record::encode(&legacy))
            .unwrap()
            .replace("\"v\":3", "\"v\":1")
            .replace(",\"auto_fill\":false", "");
        let old_generic = CFData::from_bytes(old_generic.as_bytes());
        let bare = CFData::from_bytes(b"fake-legacy-password");
        let attributes = store.query(&[
            (unsafe { kSecAttrAccount }, account.as_ref()),
            (unsafe { kSecAttrGeneric }, old_generic.as_ref()),
            (unsafe { kSecValueData }, bare.as_ref()),
        ]);
        assert_eq!(
            unsafe { SecItemAdd(attributes.as_opaque(), ptr::null_mut()) },
            0
        );
        assert_eq!(
            store.password(&legacy.id).unwrap().expose(),
            "fake-legacy-password"
        );
        let (migrated, _) = store.read_full(&legacy.id).unwrap();
        assert_eq!(migrated.format, SecretFormat::Bound);
        assert_eq!(
            store.password(&legacy.id).unwrap().expose(),
            "fake-legacy-password"
        );
        store.delete(&legacy.id).unwrap();
        assert_eq!(store.list().unwrap(), Listing::default());
        code_items_round_trip(&store);
    }

    /// The code part of [`keychain_round_trip`]: a code item lives in the
    /// same service, is listed apart from the logins, reads back checked,
    /// is damaged by a changed attribute, and goes alone or with its login.
    fn code_items_round_trip(store: &KeychainStore) {
        use crate::model::passwords::codes::uri;
        use crate::model::passwords::origin::Origin;
        let login = LoginMetadata::new(
            LoginId::from_random_bytes([0x44; 16]),
            Origin::parse("https://code-test.example").unwrap(),
            "fake-user",
            "",
            1,
        );
        store
            .add(&login, &Secret::new("fake-password-3".to_string()))
            .unwrap();
        // The RFC 6238 SHA-1 seed: a test key, not anyone's secret.
        let entry = uri::parse(
            "otpauth://totp/Test:fake-user?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Test",
        )
        .unwrap();
        let mut code = CodeMetadata {
            login: login.id.clone(),
            issuer: entry.issuer.clone(),
            account: entry.account.clone(),
            parameters: entry.parameters,
            created: 2,
        };
        store.add_code(&login, &code, &entry.key).unwrap();
        assert_eq!(
            store.add_code(&login, &code, &entry.key),
            Err(StoreError::Duplicate)
        );
        // Listed apart: the login listing does not count the code item.
        assert_eq!(store.list().unwrap().logins, vec![login.clone()]);
        assert_eq!(store.list().unwrap().unreadable, 0);
        assert_eq!(store.list_codes().unwrap().codes, vec![code.clone()]);
        let (read, key) = store.code_key(&login).unwrap();
        assert_eq!(read, code);
        assert!(key.same_as(&entry.key));
        // Another login's listing cannot borrow the code.
        let mut elsewhere = login.clone();
        elsewhere.origin = Origin::parse("https://evil.example").unwrap();
        assert_eq!(store.code_key(&elsewhere).err(), Some(StoreError::Damaged));
        // Another program changes the code's listed period: damaged.
        code.parameters = crate::model::passwords::codes::CodeParameters::totp(
            crate::model::passwords::codes::Algorithm::Sha1,
            6,
            60,
        )
        .unwrap();
        let generic = CFData::from_bytes(&code_record::encode_metadata(&code));
        let changes = dictionary(&[(unsafe { kSecAttrGeneric }, generic.as_ref())]);
        let account = code_record::account_for(&login.id);
        let account_text = CFString::from_str(&account);
        let query = store.query(&[(unsafe { kSecAttrAccount }, account_text.as_ref())]);
        assert_eq!(
            unsafe { SecItemUpdate(query.as_opaque(), changes.as_opaque()) },
            0
        );
        assert_eq!(store.code_key(&login).err(), Some(StoreError::Damaged));
        store.delete_code(&login.id).unwrap();
        assert_eq!(store.delete_code(&login.id), Err(StoreError::NotFound));
        store.delete(&login.id).unwrap();
        assert_eq!(store.list().unwrap(), Listing::default());
        assert_eq!(store.list_codes().unwrap(), CodeListing::default());
    }
}
