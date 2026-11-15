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
//! What the bytes say is read by `model::certificate_info`.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSError, NSString};
use objc2_security::{SecCertificate, SecTrust};

use crate::model::certificate_info::{self, Certificate};
use crate::services::sha256;

/// Where a failed load's error keeps the trust object the server was
/// judged by (`NSURLErrorFailingURLPeerTrustErrorKey`).
const FAILING_TRUST_KEY: &str = "NSURLErrorFailingURLPeerTrustErrorKey";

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
            // SAFETY: `certificate` is a valid certificate; the data
            // object is new, held here and not changed while its bytes
            // are copied.
            let der = unsafe { certificate.data().as_bytes_unchecked().to_vec() };
            Some(shown(&der))
        })
        .collect()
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
/// or nothing when the error carries none (the failure happened before
/// any certificate arrived).
pub fn chain_in_error(error: &NSError) -> Vec<ShownCertificate> {
    let trust: Option<Retained<AnyObject>> = error
        .userInfo()
        .objectForKey(&NSString::from_str(FAILING_TRUST_KEY));
    let Some(trust) = trust else {
        return Vec::new();
    };
    // SAFETY: the value stored under this key is a `SecTrustRef`
    // (documented for `NSURLErrorFailingURLPeerTrustErrorKey`), which
    // the dictionary keeps alive while `trust` is held.
    let trust = unsafe { &*Retained::as_ptr(&trust).cast::<SecTrust>() };
    chain_of(trust)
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
