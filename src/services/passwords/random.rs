//! Random bytes from the system and the keyed hash the reuse check needs
//! (ADR 0048, "Phase 2"). Both are the system's own (Security.framework,
//! and CommonCrypto in libSystem through `super::hmac`); wong owns no
//! cryptographic code.

use crate::model::passwords::codes::Algorithm;
use crate::model::passwords::generator::{GenerateError, RandomSource};
use crate::model::passwords::secret::wipe;

/// `SecRandomCopyBytes` as a [`RandomSource`] for the generator.
pub struct SystemRandom;

impl RandomSource for SystemRandom {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), GenerateError> {
        fill(bytes).map_err(|_| GenerateError::Random)
    }
}

/// Fills `bytes` from the system's secure random source; the error is
/// its status code.
pub fn fill(bytes: &mut [u8]) -> Result<(), i32> {
    if bytes.is_empty() {
        return Ok(());
    }
    // SAFETY: `bytes` is a valid, writable buffer of the given length;
    // a null generator is the default one (kSecRandomDefault).
    let status = unsafe {
        objc2_security::SecRandomCopyBytes(
            std::ptr::null(),
            bytes.len(),
            std::ptr::NonNull::from(&mut *bytes).cast(),
        )
    };
    if status == 0 { Ok(()) } else { Err(status) }
}

/// Bytes in an HMAC-SHA-256 value, and in the key wong uses.
pub const KEYED_HASH_BYTES: usize = 32;

/// A key for one reuse check: random, held only by the value, and wiped
/// when it is dropped. It is never stored, so the hashes made with it
/// mean nothing once the check is over.
pub struct EphemeralKey([u8; KEYED_HASH_BYTES]);

impl EphemeralKey {
    /// A new key from the system's secure random source; the error is
    /// its status code.
    pub fn new() -> Result<EphemeralKey, i32> {
        let mut key = [0u8; KEYED_HASH_BYTES];
        fill(&mut key)?;
        Ok(EphemeralKey(key))
    }

    /// HMAC-SHA-256 of `message` under this key (CommonCrypto, through
    /// `super::hmac`).
    pub fn hash(&self, message: &[u8]) -> [u8; KEYED_HASH_BYTES] {
        let mut value = super::hmac::hmac(Algorithm::Sha256, &self.0, message);
        let mut output = [0u8; KEYED_HASH_BYTES];
        output.copy_from_slice(&value);
        wipe(&mut value);
        output
    }
}

impl Drop for EphemeralKey {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_bytes_differ() {
        let mut first = [0u8; 16];
        let mut second = [0u8; 16];
        fill(&mut first).unwrap();
        fill(&mut second).unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn hmac_matches_rfc_4231_test_case_2() {
        // RFC 4231, test case 2: key "Jefe", data "what do ya want for
        // nothing?".
        let mut key = [0u8; KEYED_HASH_BYTES];
        key[..4].copy_from_slice(b"Jefe");
        // A 32-byte key padded with zeros is the same HMAC key as "Jefe"
        // (keys shorter than the block are padded with zeros).
        let hashed = EphemeralKey(key).hash(b"what do ya want for nothing?");
        let hexadecimal: String = hashed.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(
            hexadecimal,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn the_same_password_hashes_alike_only_under_one_key() {
        let one = EphemeralKey::new().unwrap();
        let two = EphemeralKey::new().unwrap();
        assert_eq!(one.hash(b"fake"), one.hash(b"fake"));
        assert_ne!(one.hash(b"fake"), one.hash(b"fake2"));
        assert_ne!(one.hash(b"fake"), two.hash(b"fake"));
    }
}
