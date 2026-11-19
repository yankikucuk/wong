//! HMAC from the system: CommonCrypto's `CCHmac`, part of libSystem,
//! which every macOS process links. wong owns no cryptographic code; the
//! weak and reused check (HMAC-SHA-256) and the verification codes
//! (HMAC-SHA-1, SHA-256 and SHA-512, ADR 0049) both come here.

use std::ffi::c_void;

use crate::model::passwords::codes::Algorithm;
use crate::model::passwords::codes::totp::MacFunction;

/// `kCCHmacAlgSHA1`, `kCCHmacAlgSHA256` and `kCCHmacAlgSHA512` from
/// `<CommonCrypto/CommonHMAC.h>`.
const HMAC_SHA1: u32 = 0;
const HMAC_SHA256: u32 = 2;
const HMAC_SHA512: u32 = 4;

/// The longest HMAC value (SHA-512's 64 bytes).
const LONGEST_MAC: usize = 64;

unsafe extern "C" {
    /// `CCHmac` from `<CommonCrypto/CommonHMAC.h>`: the HMAC of `data`
    /// under `key` with `algorithm`, written to `mac_out`, which must hold
    /// the hash's output length.
    fn CCHmac(
        algorithm: u32,
        key: *const c_void,
        key_length: usize,
        data: *const c_void,
        data_length: usize,
        mac_out: *mut c_void,
    );
}

/// CommonCrypto's code and output length for `algorithm`.
fn common_crypto(algorithm: Algorithm) -> (u32, usize) {
    match algorithm {
        Algorithm::Sha1 => (HMAC_SHA1, 20),
        Algorithm::Sha256 => (HMAC_SHA256, 32),
        Algorithm::Sha512 => (HMAC_SHA512, 64),
    }
}

/// `HMAC(key, message)` with `algorithm`'s hash.
pub fn hmac(algorithm: Algorithm, key: &[u8], message: &[u8]) -> Vec<u8> {
    let (code, length) = common_crypto(algorithm);
    let mut output = [0u8; LONGEST_MAC];
    // SAFETY: the key and the message are valid for their lengths, and
    // `output` holds 64 bytes, the most any of these hashes writes; no
    // pointer is kept after the call.
    unsafe {
        CCHmac(
            code,
            key.as_ptr().cast(),
            key.len(),
            message.as_ptr().cast(),
            message.len(),
            output.as_mut_ptr().cast(),
        );
    }
    let value = output[..length].to_vec();
    crate::model::passwords::secret::wipe(&mut output);
    value
}

/// The system's HMAC as the verification codes' [`MacFunction`].
pub struct SystemMac;

impl MacFunction for SystemMac {
    fn mac(&self, algorithm: Algorithm, key: &[u8], message: &[u8]) -> Vec<u8> {
        hmac(algorithm, key, message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hexadecimal(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// RFC 2202 test case 2 (SHA-1) and RFC 4231 test case 2 (SHA-256,
    /// SHA-512): key "Jefe", data "what do ya want for nothing?".
    #[test]
    fn rfc_2202_and_4231_test_case_2() {
        let message = b"what do ya want for nothing?";
        assert_eq!(
            hexadecimal(&hmac(Algorithm::Sha1, b"Jefe", message)),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
        );
        assert_eq!(
            hexadecimal(&hmac(Algorithm::Sha256, b"Jefe", message)),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hexadecimal(&hmac(Algorithm::Sha512, b"Jefe", message)),
            "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea250554\
             9758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"
        );
    }
}
