//! A password held in wong's memory (ADR 0048, "The lock").
//!
//! [`Secret`] keeps the bytes in one buffer that it overwrites with zeros
//! when it is dropped, so a password read for one fill or one reveal does
//! not linger in freed memory. It has no `Display`, and its `Debug` says
//! only how long it is, so a password cannot end up in a log or a panic
//! message by accident.
//!
//! What this cannot reach: the copies AppKit and WebKit make (an
//! `NSString` for a text field, the JavaScript value in the page). Those
//! are documented limits of the threat model, not something to work
//! around here.

use std::fmt;

/// A password, wiped from memory when dropped. Not `Clone`: every copy
/// is made on purpose with [`Secret::duplicate`].
pub struct Secret {
    bytes: Vec<u8>,
}

impl Secret {
    /// Takes `text` over; the caller's `String` is moved in, not copied.
    pub fn new(text: String) -> Secret {
        Secret {
            bytes: text.into_bytes(),
        }
    }

    /// A secret from bytes read out of the Keychain, or `None` when they
    /// are not UTF-8 (wong stores only UTF-8). Invalid bytes are wiped.
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Secret> {
        let secret = Secret { bytes };
        std::str::from_utf8(&secret.bytes).is_ok().then_some(secret)
    }

    /// The password, for the one place that needs it now (a fill, the
    /// Keychain, a comparison). Do not keep the borrow longer than that.
    pub fn expose(&self) -> &str {
        // Every constructor checks UTF-8, so this cannot fail.
        std::str::from_utf8(&self.bytes).unwrap_or_default()
    }

    /// The raw bytes, for the Keychain.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// A second, independent copy (also wiped when dropped), for the test
    /// store, which hands out what it keeps.
    #[cfg(test)]
    pub fn duplicate(&self) -> Secret {
        Secret {
            bytes: self.bytes.clone(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Whether `other` holds the same password, comparing every byte so
    /// the time taken does not depend on where they differ.
    pub fn same_as(&self, other: &Secret) -> bool {
        if self.bytes.len() != other.bytes.len() {
            return false;
        }
        self.bytes
            .iter()
            .zip(&other.bytes)
            .fold(0u8, |difference, (left, right)| difference | (left ^ right))
            == 0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.bytes);
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Secret({} bytes)", self.bytes.len())
    }
}

/// Overwrites `bytes` with zeros in a way the compiler may not remove
/// (it would otherwise see a write nobody reads).
pub fn wipe(bytes: &mut [u8]) {
    for byte in bytes.iter_mut() {
        // SAFETY: `byte` is a valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

/// Overwrites a `String`'s buffer with zeros and empties it: for text
/// that held passwords on its way into a [`Secret`] (an import file).
pub fn wipe_string(text: &mut String) {
    // SAFETY: zero bytes are valid UTF-8, and the string is cleared right
    // after.
    wipe(unsafe { text.as_bytes_mut() });
    text.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_never_shows_the_password() {
        let secret = Secret::new("fake-hunter2".to_string());
        let shown = format!("{secret:?}");
        assert_eq!(shown, "Secret(12 bytes)");
        assert!(!shown.contains("hunter"));
    }

    #[test]
    fn comparison_is_by_content() {
        let one = Secret::new("fake-one".to_string());
        assert!(one.same_as(&Secret::new("fake-one".to_string())));
        assert!(!one.same_as(&Secret::new("fake-two".to_string())));
        assert!(!one.same_as(&Secret::new("fake-on".to_string())));
    }

    #[test]
    fn only_utf8_bytes_make_a_secret() {
        assert_eq!(
            Secret::from_bytes(b"fake".to_vec()).map(|secret| secret.expose().to_string()),
            Some("fake".to_string())
        );
        assert!(Secret::from_bytes(vec![0xff, 0xfe]).is_none());
    }

    #[test]
    fn wiping_zeroes_the_buffer() {
        let mut buffer = b"fake-secret".to_vec();
        wipe(&mut buffer);
        assert!(buffer.iter().all(|byte| *byte == 0));
        let mut text = "fake-secret".to_string();
        wipe_string(&mut text);
        assert!(text.is_empty());
    }
}
