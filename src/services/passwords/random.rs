//! Random bytes from the system and the keyed hash the reuse check needs
//! (ADR 0048, "Phase 2"). Both are the system's own (Security.framework
//! and CommonCrypto in libSystem); wong owns no cryptographic code.

use std::ffi::c_void;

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

/// `kCCHmacAlgSHA256` from `<CommonCrypto/CommonHMAC.h>`.
const HMAC_SHA256: u32 = 2;
/// Bytes in an HMAC-SHA-256 value, and in the key wong uses.
pub const KEYED_HASH_BYTES: usize = 32;

unsafe extern "C" {
    /// `CCHmac` from `<CommonCrypto/CommonHMAC.h>`: the HMAC of `data`
    /// under `key` with `algorithm`, written to `mac_out`. Part of
    /// libSystem, which every macOS process links.
    fn CCHmac(
        algorithm: u32,
        key: *const c_void,
        key_length: usize,
        data: *const c_void,
        data_length: usize,
        mac_out: *mut c_void,
    );
}

/// A key for one reuse check: random, held only by the value, and wiped
/// when it is dropped. It is never stored, so the hashes made with it
/// mean nothing once the check is over.
pub struct EphemeralKey([u8; KEYED_HASH_BYTES]);

impl EphemeralKey {
    pub fn new() -> Result<EphemeralKey, i32> {
        let mut key = [0u8; KEYED_HASH_BYTES];
        fill(&mut key)?;
        Ok(EphemeralKey(key))
    }

    /// HMAC-SHA-256 of `message` under this key.
    pub fn hash(&self, message: &[u8]) -> [u8; KEYED_HASH_BYTES] {
        let mut output = [0u8; KEYED_HASH_BYTES];
        // SAFETY: the key and the message are valid for their lengths,
        // and `output` for the 32 bytes SHA-256 writes; no pointer is
        // kept.
        unsafe {
            CCHmac(
                HMAC_SHA256,
                self.0.as_ptr().cast(),
                self.0.len(),
                message.as_ptr().cast(),
                message.len(),
                output.as_mut_ptr().cast(),
            );
        }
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
