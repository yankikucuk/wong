//! SHA-256 from the system (CommonCrypto in libSystem), for names that
//! must be derived from text without letting the text choose them: the
//! site icon cache names its files by the hash of the site's host
//! (`site_icon_store`).
//!
//! wong owns no hash code: this is a declaration of the system's
//! function and one safe wrapper. The digest is computed here, in the
//! service layer, and handed to the model's pure rules
//! (`model::site_icon_cache::file_name`), which stay free of system
//! calls (ADR 0030).

use std::ffi::c_void;

/// Bytes in a SHA-256 digest (`CC_SHA256_DIGEST_LENGTH`).
pub const DIGEST_BYTES: usize = 32;

unsafe extern "C" {
    /// `CC_SHA256` from `<CommonCrypto/CommonDigest.h>`: writes the
    /// digest of `length` bytes at `data` to `output` (32 bytes) and
    /// returns `output`. Part of libSystem, which every macOS process
    /// links.
    fn CC_SHA256(data: *const c_void, length: u32, output: *mut u8) -> *mut u8;
}

/// The SHA-256 digest of `message`. `None` for a message longer than the
/// system's one-call function takes (4 GiB); wong hashes host names.
pub fn digest(message: &[u8]) -> Option<[u8; DIGEST_BYTES]> {
    let length = u32::try_from(message.len()).ok()?;
    let mut output = [0u8; DIGEST_BYTES];
    // SAFETY: `message` is valid for `length` bytes and `output` for the
    // 32 bytes the function writes; neither pointer is kept.
    unsafe { CC_SHA256(message.as_ptr().cast(), length, output.as_mut_ptr()) };
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hexadecimal(digest: [u8; DIGEST_BYTES]) -> String {
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The examples published with the standard (FIPS 180-4).
    #[test]
    fn the_system_digest_matches_the_published_examples() {
        assert_eq!(
            hexadecimal(digest(b"").unwrap()),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hexadecimal(digest(b"abc").unwrap()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hexadecimal(
                digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq").unwrap()
            ),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }
}
