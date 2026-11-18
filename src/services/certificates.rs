//! Reads the certificates a server presented (project decision 57, ADR
//! 0036 "Certificate details").
//!
//! WebKit hands wong the trust object of a connection: for the page a
//! tab shows (`WKWebView.serverTrust`) and, when a secure connection
//! failed, inside the error. This module only takes the certificates'
//! bytes out of it, in the order the server's chain was built, and
//! fingerprints them. It never evaluates the trust: that could contact
//! the network (revocation checks), the system and WebKit have already
//! decided, and wong shows their answer without a way to change it.
//!
//! When a failed connection brought no certificate at all, [`tls_status`]
//! reads the system's TLS status so the page can still say why.
//!
//! What the bytes say is read by `model::certificate_info`.

use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSError, NSNumber, NSString};
use objc2_security::{SecCertificate, SecTrust};

use crate::model::certificate_info::{self, Certificate};
use crate::services::sha256;

/// Where a failed load's error keeps the trust object the server was
/// judged by (`NSURLErrorFailingURLPeerTrustErrorKey`).
const FAILING_TRUST_KEY: &str = "NSURLErrorFailingURLPeerTrustErrorKey";

/// Where an error keeps the bare certificates the server presented
/// (`NSErrorPeerCertificateChainKey`), the site's own first.
const PEER_CHAIN_KEY: &str = "NSErrorPeerCertificateChainKey";

/// Where an error keeps the error that caused it (`NSUnderlyingErrorKey`).
const UNDERLYING_ERROR_KEY: &str = "NSUnderlyingError";

/// The domain of errors whose code is an `OSStatus`, as the TLS layer's
/// are (`NSOSStatusErrorDomain`).
const OS_STATUS_DOMAIN: &str = "NSOSStatusErrorDomain";

/// Where CFNetwork records the stream error behind a failed load, and
/// the domain number that marks it as a TLS one (`kCFStreamErrorDomainSSL`).
const STREAM_ERROR_CODE_KEY: &str = "_kCFStreamErrorCodeKey";
const STREAM_ERROR_DOMAIN_KEY: &str = "_kCFStreamErrorDomainKey";
const STREAM_ERROR_DOMAIN_SSL: i64 = 3;

/// How deep [`chain_in_error`] and [`tls_status`] look under an error.
const MAX_ERROR_LEVELS: usize = 4;

/// One certificate of a chain, ready to be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownCertificate {
    /// The fields read from the certificate.
    pub fields: Certificate,
    /// The SHA-256 fingerprint of the whole certificate, as text.
    pub fingerprint: String,
}

/// The certificates in `trust`, the site's own first. Certificates the
/// reader cannot make sense of are listed with empty fields and their
/// fingerprint, so the chain's length is always the real one.
pub fn chain_of(trust: &SecTrust) -> Vec<ShownCertificate> {
    // SAFETY: `trust` is a valid trust object; the function only reads it.
    let Some(chain) = (unsafe { trust.certificate_chain() }) else {
        return Vec::new();
    };
    (0..chain.len())
        .filter_map(|index| {
            // SAFETY: the index is inside the array, whose elements are
            // certificates (`SecTrustCopyCertificateChain`), and the
            // array is alive and unchanged while the reference is used.
            let certificate = unsafe {
                chain
                    .as_opaque()
                    .value_at_index(index as isize)
                    .cast::<SecCertificate>()
                    .as_ref()
            }?;
            Some(shown_from(certificate))
        })
        .collect()
}

/// `certificate` as it is shown.
fn shown_from(certificate: &SecCertificate) -> ShownCertificate {
    // SAFETY: `certificate` is a valid certificate; the data object is
    // new, held here and not changed while its bytes are copied.
    let der = unsafe { certificate.data().as_bytes_unchecked().to_vec() };
    shown(&der)
}

/// The certificate with the DER bytes `der`, as it is shown.
fn shown(der: &[u8]) -> ShownCertificate {
    ShownCertificate {
        fields: certificate_info::parse(der).unwrap_or_default(),
        fingerprint: sha256::digest(der)
            .map(|digest| certificate_info::fingerprint_text(&digest))
            .unwrap_or_default(),
    }
}

/// The chain the server presented when the load behind `error` failed,
/// or nothing when the error carries none: the failure happened before
/// any certificate arrived (see [`tls_status`] for why).
///
/// WebKit puts the trust object on the error it hands the navigation
/// delegate (`NSURLErrorFailingURLPeerTrustErrorKey`), next to the bare
/// certificates (`NSErrorPeerCertificateChainKey`). Both are looked for,
/// the trust first, on the error and then on each underlying error, so a
/// chain a later system keeps one level deeper is still found.
pub fn chain_in_error(error: &NSError) -> Vec<ShownCertificate> {
    for level in error_levels(error) {
        let info = level.userInfo();
        let trust: Option<Retained<AnyObject>> =
            info.objectForKey(&NSString::from_str(FAILING_TRUST_KEY));
        if let Some(trust) = trust {
            // SAFETY: the value stored under this key is a `SecTrustRef`
            // (documented for `NSURLErrorFailingURLPeerTrustErrorKey`),
            // which the dictionary keeps alive while `trust` is held.
            let trust = unsafe { &*Retained::as_ptr(&trust).cast::<SecTrust>() };
            let chain = chain_of(trust);
            if !chain.is_empty() {
                return chain;
            }
        }
        let certificates = info
            .objectForKey(&NSString::from_str(PEER_CHAIN_KEY))
            .and_then(|value| value.downcast::<NSArray>().ok());
        let chain: Vec<_> = certificates
            .iter()
            .flat_map(|certificates| certificates.iter())
            .map(|certificate| {
                // SAFETY: the array under this key holds
                // `SecCertificateRef`s, which it keeps alive while
                // `certificate` is held.
                let certificate =
                    unsafe { &*Retained::as_ptr(&certificate).cast::<SecCertificate>() };
                shown_from(certificate)
            })
            .collect();
        if !chain.is_empty() {
            return chain;
        }
    }
    Vec::new()
}

/// The system's TLS status (an `OSStatus`) behind `error`, when it gave
/// one: the code of the first underlying `NSOSStatusErrorDomain` error,
/// else the stream error code CFNetwork records for a failure in its SSL
/// domain. `model::certificate_info::missing_certificate` turns it into a
/// reason when no certificate arrived.
pub fn tls_status(error: &NSError) -> Option<i64> {
    let levels = error_levels(error);
    let from_status_error = levels
        .iter()
        .find(|level| level.domain().to_string() == OS_STATUS_DOMAIN)
        .map(|level| level.code() as i64);
    from_status_error.or_else(|| {
        levels.iter().find_map(|level| {
            let info = level.userInfo();
            let number = |key: &str| {
                info.objectForKey(&NSString::from_str(key))
                    .and_then(|value| value.downcast::<NSNumber>().ok())
                    .map(|number| number.as_i64())
            };
            if number(STREAM_ERROR_DOMAIN_KEY) == Some(STREAM_ERROR_DOMAIN_SSL) {
                number(STREAM_ERROR_CODE_KEY)
            } else {
                None
            }
        })
    })
}

/// `error` and the errors under it (`NSUnderlyingErrorKey`), outermost
/// first. The system nests two or three; the limit only guards against a
/// loop.
fn error_levels(error: &NSError) -> Vec<Retained<NSError>> {
    let mut levels = vec![error.retain()];
    while levels.len() < MAX_ERROR_LEVELS {
        let underlying = levels
            .last()
            .and_then(|level| {
                level
                    .userInfo()
                    .objectForKey(&NSString::from_str(UNDERLYING_ERROR_KEY))
            })
            .and_then(|value| value.downcast::<NSError>().ok());
        match underlying {
            Some(underlying) => levels.push(underlying),
            None => break,
        }
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::certificate_info::tests::{TEST_CERTIFICATE_HEX, bytes_of};

    #[test]
    fn a_certificate_is_shown_with_its_fields_and_the_fingerprint_of_its_bytes() {
        let certificate = shown(&bytes_of(TEST_CERTIFICATE_HEX));
        assert_eq!(
            certificate.fields.common_name.as_deref(),
            Some("test.example")
        );
        // `shasum -a 256` of the same bytes.
        assert_eq!(
            certificate.fingerprint,
            "FF 2C 7A EE 9C AA 70 AF\nAD 8A 7C 59 92 1D 66 9E\n\
             CF BA E1 74 79 29 BD 85\nDB 1A 71 C2 67 10 49 92"
        );
    }

    #[test]
    fn bytes_that_cannot_be_read_keep_their_place_and_their_fingerprint() {
        let certificate = shown(b"not a certificate");
        assert_eq!(certificate.fields, Certificate::default());
        assert_eq!(certificate.fingerprint.lines().count(), 4);
    }
}
