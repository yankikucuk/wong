//! Debug builds only: lets a test run open a local https test page whose
//! self-signed certificate this Mac does not trust (ADR 0048, "Testing
//! without the owner's Touch ID or Keychain prompts").
//!
//! wong has no way to accept a certificate the system rejects (decision
//! 57), and trusting a test certificate system-wide would need the
//! owner's password. So a debug build started with
//! `--wong-test-trust-certificate=<SHA-256 of the certificate>` accepts
//! exactly that certificate, and only from `127.0.0.1` or `localhost`.
//! The whole module is `#[cfg(debug_assertions)]`: release builds, which
//! `scripts/bundle.sh` makes, contain none of it.

#![cfg(debug_assertions)]

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{
    NSURLAuthenticationChallenge, NSURLAuthenticationMethodServerTrust, NSURLCredential,
};
use objc2_security::SecTrust;

use super::certificates;

/// The launch argument, followed by the certificate's SHA-256 in hex.
pub const ARGUMENT_PREFIX: &str = "--wong-test-trust-certificate=";

/// The only hosts the test certificate is accepted from.
const TEST_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];

/// The fingerprint given at launch, as lowercase hex.
fn trusted_fingerprint() -> Option<String> {
    std::env::args()
        .find_map(|argument| argument.strip_prefix(ARGUMENT_PREFIX).map(normalized))
        .filter(|fingerprint| fingerprint.len() == 64)
}

fn normalized(fingerprint: &str) -> String {
    fingerprint
        .chars()
        .filter(char::is_ascii_hexdigit)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// A credential that accepts the server of `challenge` when it is a test
/// host presenting the certificate given at launch; `None` for anything
/// else, which then gets the system's own answer.
pub fn credential_for(
    challenge: &NSURLAuthenticationChallenge,
) -> Option<Retained<NSURLCredential>> {
    let wanted = trusted_fingerprint()?;
    let space = challenge.protectionSpace();
    // SAFETY: Foundation's constant lives for the process.
    let server_trust = unsafe { NSURLAuthenticationMethodServerTrust };
    if !space.authenticationMethod().isEqualToString(server_trust) {
        return None;
    }
    let host = space.host().to_string();
    if !TEST_HOSTS.contains(&host.as_str()) {
        return None;
    }
    // SAFETY: a server-trust protection space has a trust object; the
    // getter does not hand over ownership.
    let trust: *const SecTrust = unsafe { msg_send![&space, serverTrust] };
    // SAFETY: checked for null; alive as long as the challenge.
    let trust_ref = unsafe { trust.as_ref() }?;
    let leaf = certificates::chain_of(trust_ref).into_iter().next()?;
    if normalized(&leaf.fingerprint) != wanted {
        return None;
    }
    eprintln!("wong test certificate: accepted for {host}");
    // SAFETY: `+credentialForTrust:` takes a trust object and returns an
    // autoreleased credential.
    let credential: Option<Retained<AnyObject>> =
        unsafe { msg_send![class!(NSURLCredential), credentialForTrust: trust] };
    credential.and_then(|credential| credential.downcast::<NSURLCredential>().ok())
}

/// Whether `argument` is this module's launch argument.
pub fn is_argument(argument: &str) -> bool {
    argument.starts_with(ARGUMENT_PREFIX)
}
