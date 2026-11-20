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

    /// A second, independent copy (also wiped when dropped), for the test
    /// store, which hands out what it keeps.
    #[cfg(test)]
    pub fn duplicate(&self) -> Secret {
        Secret {
            bytes: self.bytes.clone(),
        }
    }

    /// Whether the password is empty (nothing typed).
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
    /// Wipes the whole buffer, spare capacity included ([`wipe_vec`]).
    fn drop(&mut self) {
        wipe_vec(&mut self.bytes);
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

/// Overwrites a `Vec`'s whole allocation with zeros, its spare capacity
/// included, and empties it. Bytes past the length can still hold a
/// secret: text that was truncated, cleared or overwritten by a shorter
/// value leaves its old bytes there, and [`wipe`] alone reaches only the
/// length. The allocation is kept, so the bytes are never moved.
pub fn wipe_vec(bytes: &mut Vec<u8>) {
    // Growing the length to the capacity writes zeros into the spare part
    // without reallocating, and puts every byte in reach of the volatile
    // wipe, which the compiler may not remove.
    bytes.resize(bytes.capacity(), 0);
    wipe(bytes);
    bytes.clear();
}

/// Overwrites a `String`'s whole buffer with zeros, spare capacity
/// included (see [`wipe_vec`]), and empties it: for text that held
/// passwords on its way into a [`Secret`] (an import file).
pub fn wipe_string(text: &mut String) {
    let mut bytes = std::mem::take(text).into_bytes();
    wipe_vec(&mut bytes);
    // An empty buffer is always UTF-8, so this keeps the allocation; the
    // fallback is never taken.
    *text = String::from_utf8(bytes).unwrap_or_default();
}

/// Whether every byte of `bytes`' spare capacity is zero, for tests of
/// the wipes. Only for a buffer [`wipe_vec`] has just emptied: it wrote
/// every byte up to the capacity, so every byte read is initialised.
#[cfg(test)]
pub fn spare_capacity_is_zero(bytes: &mut Vec<u8>) -> bool {
    bytes
        .spare_capacity_mut()
        .iter()
        // SAFETY: `wipe_vec` wrote every byte up to the capacity.
        .all(|byte| unsafe { byte.assume_init() } == 0)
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

    #[test]
    fn wiping_zeroes_the_spare_capacity_and_keeps_the_allocation() {
        // A truncated string keeps its old tail in the spare capacity.
        let mut text = String::with_capacity(64);
        text.push_str("fake-secret-with-a-tail");
        text.truncate(4);
        let capacity = text.capacity();
        let address = text.as_ptr();
        wipe_string(&mut text);
        assert!(text.is_empty());
        assert_eq!(text.capacity(), capacity);
        assert_eq!(text.as_ptr(), address);
        let mut bytes = text.into_bytes();
        assert!(spare_capacity_is_zero(&mut bytes));

        let mut buffer = Vec::with_capacity(32);
        buffer.extend_from_slice(b"fake-secret");
        buffer.truncate(2);
        wipe_vec(&mut buffer);
        assert!(buffer.is_empty());
        assert!(spare_capacity_is_zero(&mut buffer));

        let mut unallocated = String::new();
        wipe_string(&mut unallocated);
        assert!(unallocated.is_empty());
    }
}
