//! What wong shows about a server's certificates (project decision 57,
//! ADR 0036 "Certificate details").
//!
//! The certificate panel lists, for each certificate of the chain a server
//! presented, who it names, who issued it, when it is valid and its
//! SHA-256 fingerprint; for a connection that failed it also says why in
//! plain words. Everything here is read from the certificates' own bytes
//! (DER-encoded X.509), which WebKit hands over with the connection:
//!
//! - [`parse`] reads the few fields the panel shows. It is a reader for
//!   display, not a validator: it checks no signature and trusts nothing.
//!   Whether a connection is trusted is decided by the system and WebKit
//!   alone, and wong never overrides that answer.
//! - [`problems`] names what is wrong with a chain that was refused, from
//!   the fields alone: no clock but the one passed in, no network.
//! - [`missing_certificate`] says why a secure connection that failed
//!   brought no certificate at all, from the system's TLS status.
//! - [`date_text`] and [`fingerprint_text`] turn values into the text the
//!   panel shows.
//!
//! Pure and tested; `services::certificates` gets the bytes from the
//! system.

use std::net::IpAddr;

/// The fields of one certificate the panel shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Certificate {
    /// The subject's common name (for a site, usually its host).
    pub common_name: Option<String>,
    /// The subject's organisation, when the certificate names one.
    pub organization: Option<String>,
    pub issuer_common_name: Option<String>,
    pub issuer_organization: Option<String>,
    /// First and last moment of validity, in seconds since 1970 (UTC).
    pub not_before: Option<i64>,
    pub not_after: Option<i64>,
    /// The hosts the certificate is for (subject alternative names):
    /// DNS names, possibly starting with `*.`, and IP addresses as text.
    pub hosts: Vec<String>,
    /// Whether subject and issuer are the same name: the certificate
    /// vouches for itself (a root, or a self-signed site certificate).
    pub is_self_issued: bool,
}

impl Certificate {
    /// The name the panel lists the certificate under: its common name,
    /// else its organisation.
    pub fn display_name(&self) -> Option<&str> {
        self.common_name.as_deref().or(self.organization.as_deref())
    }

    /// The issuer as one line: common name, else organisation.
    pub fn issuer_name(&self) -> Option<&str> {
        self.issuer_common_name
            .as_deref()
            .or(self.issuer_organization.as_deref())
    }
}

/// Something wrong with a refused chain, in the order the panel lists
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The site's certificate is past its last day.
    Expired,
    /// The site's certificate is not valid yet (or this Mac's clock is
    /// behind).
    NotYetValid,
    /// The certificate is for other hosts than the one asked for.
    WrongHost,
    /// The site's certificate vouches for itself.
    SelfSigned,
    /// The chain does not lead to an issuer this Mac trusts.
    UntrustedIssuer,
    /// The system refused the chain and the fields do not show why.
    Unverified,
}

/// What is wrong with `chain` (the site's certificate first) for `host`
/// at `now` (seconds since 1970). `issuer_untrusted` is the system's own
/// word that it does not trust the chain. The list is never empty: when
/// the fields look fine, the system's word decides between
/// [`Problem::UntrustedIssuer`] and [`Problem::Unverified`].
pub fn problems(
    chain: &[Certificate],
    host: &str,
    now: i64,
    issuer_untrusted: bool,
) -> Vec<Problem> {
    let mut found = Vec::new();
    if let Some(site) = chain.first() {
        if site.not_after.is_some_and(|last| now > last) {
            found.push(Problem::Expired);
        }
        if site.not_before.is_some_and(|first| now < first) {
            found.push(Problem::NotYetValid);
        }
        if !covers_host(site, host) {
            found.push(Problem::WrongHost);
        }
        if site.is_self_issued {
            found.push(Problem::SelfSigned);
        }
    }
    // The system's word is only passed on when the fields show nothing
    // else: its "untrusted" also covers a wrong host or a bad date.
    if found.is_empty() {
        found.push(if issuer_untrusted {
            Problem::UntrustedIssuer
        } else {
            Problem::Unverified
        });
    }
    found
}

/// `errSSLPeerProtocolVersion` ("bad protocol version") and
/// `errSSLRecordOverflow`: what the system reports when the bytes that
/// came back are not a TLS answer it can read. A middlebox that answers
/// port 443 with plain HTTP (a network filter's redirect) gives the
/// first, and so does a server that only speaks an outdated protocol.
const NOT_A_SECURE_ANSWER_STATUSES: [i64; 2] = [-9836, -9847];

/// Why a secure connection failed before any certificate arrived, so the
/// "Can't connect securely" page has a reason to give even without a
/// chain to show (decision 67(b)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingCertificate {
    /// What answered was not a secure connection at all: something on the
    /// network answered in the site's place, or the server uses a
    /// protocol this Mac no longer accepts.
    NotASecureAnswer,
    /// The connection ended before the server sent a certificate, for a
    /// reason the system did not name more precisely.
    EndedEarly,
}

/// Why a failed secure connection carries no certificate, from the
/// system's TLS status (the `OSStatus` of the underlying error), when it
/// gave one.
pub fn missing_certificate(tls_status: Option<i64>) -> MissingCertificate {
    match tls_status {
        Some(status) if NOT_A_SECURE_ANSWER_STATUSES.contains(&status) => {
            MissingCertificate::NotASecureAnswer
        }
        _ => MissingCertificate::EndedEarly,
    }
}

/// Whether `certificate` is for `host`: one of its alternative names
/// matches, or, for an old certificate without any, its common name.
pub fn covers_host(certificate: &Certificate, host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(&host);
    if certificate.hosts.is_empty() {
        return certificate
            .common_name
            .as_deref()
            .is_some_and(|name| name_matches(name, host));
    }
    certificate
        .hosts
        .iter()
        .any(|name| name_matches(name, host))
}

/// Whether the certificate name `pattern` covers `host`. `*.example.com`
/// covers exactly one more label (`www.example.com`, not `example.com`
/// and not `a.b.example.com`); IP addresses must be equal as addresses.
fn name_matches(pattern: &str, host: &str) -> bool {
    let pattern = pattern.trim_end_matches('.').to_ascii_lowercase();
    if let (Ok(wanted), Ok(named)) = (host.parse::<IpAddr>(), pattern.parse::<IpAddr>()) {
        return wanted == named;
    }
    match pattern.strip_prefix("*.") {
        Some(parent) => host
            .split_once('.')
            .is_some_and(|(label, rest)| !label.is_empty() && rest == parent),
        None => pattern == host,
    }
}

/// A SHA-256 digest as the panel shows it: 64 hexadecimal digits in
/// capitals, in pairs, [`FINGERPRINT_BYTES_PER_LINE`] (eight) pairs to a
/// line, so the 32 bytes take four short lines in the narrow panel.
pub fn fingerprint_text(digest: &[u8]) -> String {
    digest
        .chunks(FINGERPRINT_BYTES_PER_LINE)
        .map(|line| {
            line.iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// How many bytes (pairs of digits) one line of a fingerprint shows.
const FINGERPRINT_BYTES_PER_LINE: usize = 8;

/// A moment (seconds since 1970, UTC) as a date: `2026-11-15`. The form
/// is the same in every interface language and cannot be misread as
/// month before day.
pub fn date_text(seconds: i64) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(SECONDS_PER_DAY));
    format!("{year:04}-{month:02}-{day:02}")
}

/// Seconds in a day: certificate times are UTC, which has no leap
/// seconds in its count since 1970.
const SECONDS_PER_DAY: i64 = 86_400;

/// Year, month and day of the day `days` after 1970-01-01 (proleptic
/// Gregorian calendar; Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The day number (days since 1970-01-01) of a calendar date; the
/// inverse of [`civil_from_days`].
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

// MARK: Reading DER

/// ASN.1 tags the reader meets.
mod tag {
    pub const INTEGER: u8 = 0x02;
    pub const OCTET_STRING: u8 = 0x04;
    pub const OBJECT_IDENTIFIER: u8 = 0x06;
    pub const UTF8_STRING: u8 = 0x0C;
    pub const SEQUENCE: u8 = 0x30;
    pub const SET: u8 = 0x31;
    pub const PRINTABLE_STRING: u8 = 0x13;
    pub const TELETEX_STRING: u8 = 0x14;
    pub const IA5_STRING: u8 = 0x16;
    pub const UTC_TIME: u8 = 0x17;
    pub const GENERALIZED_TIME: u8 = 0x18;
    pub const UNIVERSAL_STRING: u8 = 0x1C;
    pub const BMP_STRING: u8 = 0x1E;
    /// `[0]` before the version and `[3]` before the extensions.
    pub const VERSION: u8 = 0xA0;
    pub const EXTENSIONS: u8 = 0xA3;
    /// Kinds of alternative name: `[2]` a DNS name, `[7]` an IP address.
    pub const DNS_NAME: u8 = 0x82;
    pub const IP_ADDRESS: u8 = 0x87;
}

/// Object identifiers, as their encoded bytes.
mod oid {
    /// 2.5.4.3, commonName.
    pub const COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];
    /// 2.5.4.10, organizationName.
    pub const ORGANIZATION: &[u8] = &[0x55, 0x04, 0x0A];
    /// 2.5.29.17, subjectAltName.
    pub const SUBJECT_ALTERNATIVE_NAME: &[u8] = &[0x55, 0x1D, 0x11];
}

/// One DER element: its tag and its content.
#[derive(Clone, Copy)]
struct Element<'a> {
    tag: u8,
    content: &'a [u8],
    /// The element with its tag and length, as it stands in its parent.
    whole: &'a [u8],
}

/// Reads the elements of a DER byte string one after the other.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    /// A reader at the first element of `bytes`.
    fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { rest: bytes }
    }

    /// The next element when it has `tag`.
    fn expect(&mut self, tag: u8) -> Option<Element<'a>> {
        self.next().filter(|element| element.tag == tag)
    }
}

impl<'a> Iterator for Reader<'a> {
    type Item = Element<'a>;

    /// The next element, or `None` at the end or when the bytes are not
    /// well formed (a length that runs past the end, a tag in the long
    /// form, an indefinite length: none of which DER certificates use).
    /// A malformed element stops the reader where it is, so every later
    /// call answers `None` too.
    fn next(&mut self) -> Option<Element<'a>> {
        let (&tag, after_tag) = self.rest.split_first()?;
        if tag & 0x1F == 0x1F {
            return None;
        }
        let (&first_length_byte, after_length_byte) = after_tag.split_first()?;
        let (length, content_start) = if first_length_byte < 0x80 {
            (usize::from(first_length_byte), after_length_byte)
        } else {
            let length_bytes = usize::from(first_length_byte & 0x7F);
            if length_bytes == 0 || length_bytes > 4 || after_length_byte.len() < length_bytes {
                return None;
            }
            let (digits, start) = after_length_byte.split_at(length_bytes);
            let length = digits
                .iter()
                .fold(0usize, |total, digit| (total << 8) | usize::from(*digit));
            (length, start)
        };
        if content_start.len() < length {
            return None;
        }
        let (content, rest) = content_start.split_at(length);
        let whole_length = self.rest.len() - rest.len();
        let whole = &self.rest[..whole_length];
        self.rest = rest;
        Some(Element {
            tag,
            content,
            whole,
        })
    }
}

/// Reads the fields the panel shows from a DER-encoded X.509
/// certificate. `None` when the bytes are not one. Fields the reader
/// does not understand are left out, not guessed.
pub fn parse(der: &[u8]) -> Option<Certificate> {
    let certificate = Reader::new(der).expect(tag::SEQUENCE)?;
    let to_be_signed = Reader::new(certificate.content).expect(tag::SEQUENCE)?;
    let mut fields = Reader::new(to_be_signed.content);

    let mut field = fields.next()?;
    if field.tag == tag::VERSION {
        field = fields.next()?;
    }
    // The serial number, then the signature algorithm: not shown.
    if field.tag != tag::INTEGER {
        return None;
    }
    fields.expect(tag::SEQUENCE)?;
    let issuer = fields.expect(tag::SEQUENCE)?;
    let validity = fields.expect(tag::SEQUENCE)?;
    let subject = fields.expect(tag::SEQUENCE)?;
    // The public key: not shown.
    fields.expect(tag::SEQUENCE)?;

    let mut validity_times = Reader::new(validity.content);
    let not_before = validity_times.next().and_then(time_of);
    let not_after = validity_times.next().and_then(time_of);

    let mut hosts = Vec::new();
    for optional_field in fields {
        if optional_field.tag == tag::EXTENSIONS {
            hosts = alternative_names(optional_field.content);
        }
    }

    Some(Certificate {
        common_name: name_attribute(subject.content, oid::COMMON_NAME),
        organization: name_attribute(subject.content, oid::ORGANIZATION),
        issuer_common_name: name_attribute(issuer.content, oid::COMMON_NAME),
        issuer_organization: name_attribute(issuer.content, oid::ORGANIZATION),
        not_before,
        not_after,
        hosts,
        is_self_issued: issuer.whole == subject.whole,
    })
}

/// The last value of the attribute `wanted` in a name (a sequence of
/// sets of attribute and value); the last is the most specific one.
fn name_attribute(name: &[u8], wanted: &[u8]) -> Option<String> {
    let mut found = None;
    let mut sets = Reader::new(name);
    while let Some(set) = sets.expect(tag::SET) {
        let mut attributes = Reader::new(set.content);
        while let Some(attribute) = attributes.expect(tag::SEQUENCE) {
            let mut parts = Reader::new(attribute.content);
            let Some(kind) = parts.expect(tag::OBJECT_IDENTIFIER) else {
                continue;
            };
            if kind.content == wanted
                && let Some(value) = parts.next().and_then(string_of)
            {
                found = Some(value);
            }
        }
    }
    found
}

/// The text of a string element, without control characters (a name is
/// shown on one line).
fn string_of(element: Element) -> Option<String> {
    let text = match element.tag {
        tag::UTF8_STRING | tag::PRINTABLE_STRING | tag::IA5_STRING => {
            String::from_utf8(element.content.to_vec()).ok()?
        }
        // Teletex is read as Latin-1, as browsers do.
        tag::TELETEX_STRING => element.content.iter().map(|byte| *byte as char).collect(),
        tag::BMP_STRING => {
            let units: Vec<u16> = element
                .content
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect();
            String::from_utf16(&units).ok()?
        }
        tag::UNIVERSAL_STRING => element
            .content
            .as_chunks::<4>()
            .0
            .iter()
            .map(|four| char::from_u32(u32::from_be_bytes(*four)))
            .collect::<Option<String>>()?,
        _ => return None,
    };
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The moment a time element names, in seconds since 1970. UTCTime has a
/// two-digit year (50 to 99 mean 1950 to 1999); both forms must end in
/// `Z`, as certificates require.
fn time_of(element: Element) -> Option<i64> {
    let text = std::str::from_utf8(element.content).ok()?;
    let digits = text.strip_suffix('Z')?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number = |range: std::ops::Range<usize>| digits.get(range)?.parse::<i64>().ok();
    let (year, rest_start) = match (element.tag, digits.len()) {
        (tag::UTC_TIME, 12) => {
            let short_year = number(0..2)?;
            let century = if short_year >= 50 { 1900 } else { 2000 };
            (century + short_year, 2)
        }
        (tag::GENERALIZED_TIME, 14) => (number(0..4)?, 4),
        _ => return None,
    };
    let month = number(rest_start..rest_start + 2)?;
    let day = number(rest_start + 2..rest_start + 4)?;
    let hour = number(rest_start + 4..rest_start + 6)?;
    let minute = number(rest_start + 6..rest_start + 8)?;
    let second = number(rest_start + 8..rest_start + 10)?;
    let in_range = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second < 61;
    in_range.then(|| {
        days_from_civil(year, month, day) * SECONDS_PER_DAY + hour * 3_600 + minute * 60 + second
    })
}

/// The DNS names and IP addresses of the subject alternative name
/// extension, from the content of the `[3]` extensions field.
fn alternative_names(extensions_field: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let Some(extensions) = Reader::new(extensions_field).expect(tag::SEQUENCE) else {
        return names;
    };
    let mut extensions = Reader::new(extensions.content);
    while let Some(extension) = extensions.expect(tag::SEQUENCE) {
        let mut parts = Reader::new(extension.content);
        let is_alternative_name = parts
            .expect(tag::OBJECT_IDENTIFIER)
            .is_some_and(|kind| kind.content == oid::SUBJECT_ALTERNATIVE_NAME);
        if !is_alternative_name {
            continue;
        }
        // An optional "critical" flag stands before the value.
        let value = parts.find(|part| part.tag == tag::OCTET_STRING);
        let Some(list) = value.and_then(|value| Reader::new(value.content).expect(tag::SEQUENCE))
        else {
            continue;
        };
        for entry in Reader::new(list.content) {
            match entry.tag {
                tag::DNS_NAME => {
                    if let Ok(name) = std::str::from_utf8(entry.content) {
                        names.push(name.to_ascii_lowercase());
                    }
                }
                tag::IP_ADDRESS => {
                    if let Some(address) = ip_address_of(entry.content) {
                        names.push(address.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    names
}

/// An IP address from its 4 or 16 bytes.
fn ip_address_of(bytes: &[u8]) -> Option<IpAddr> {
    if let Ok(four) = <[u8; 4]>::try_from(bytes) {
        return Some(IpAddr::from(four));
    }
    <[u8; 16]>::try_from(bytes).ok().map(IpAddr::from)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A certificate made for these tests with OpenSSL (a throwaway key):
    /// subject and issuer `C=TR, O=Example Örnek Ltd, CN=test.example`,
    /// valid 2026-11-15 16:00:50 to 2027-11-15 16:00:50 UTC, alternative
    /// names `test.example`, `*.wild.example` and `192.0.2.7`.
    pub(crate) const TEST_CERTIFICATE_HEX: &str = "\
308201e53082018ba00302010202147ed762a0583b00c7fa832ffb0aeee1604800b2d6300a06082a8648ce3d04030230\
41310b3009060355040613025452311b3019060355040a0c124578616d706c6520c396726e656b204c74643115301306\
035504030c0c746573742e6578616d706c65301e170d3236313131353136303035305a170d3237313131353136303035\
305a3041310b3009060355040613025452311b3019060355040a0c124578616d706c6520c396726e656b204c74643115\
301306035504030c0c746573742e6578616d706c653059301306072a8648ce3d020106082a8648ce3d03010703420004\
6386d3d9ac0554d9c61bb2dd193c399da63b290a6e06fe4be770904aaf09030f0c79604a9911d4153ee6bc1974e0604a\
f8ed09f5133d05456c05d7e75b2011ada361305f301d0603551d0e0416041454ab46ae30f8a1d6d7ffdc66109dc4cea7\
a36e90300f0603551d130101ff040530030101ff302d0603551d1104263024820c746573742e6578616d706c65820e2a\
2e77696c642e6578616d706c658704c0000207300a06082a8648ce3d0403020348003045022100ac4c07f24d915faba3\
002bff99a3766a7658d18f23354924e1f6edea0467b69e02203fb2860885e918873a28be66671fbbee850a7a5fabd594\
e240f5c643407dc4f9";

    /// 2026-11-15 16:00:50 UTC and one year later.
    const TEST_NOT_BEFORE: i64 = 1_794_758_450;
    const TEST_NOT_AFTER: i64 = TEST_NOT_BEFORE + 365 * SECONDS_PER_DAY;

    pub(crate) fn bytes_of(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("hex digits"))
            .collect()
    }

    fn test_certificate() -> Certificate {
        parse(&bytes_of(TEST_CERTIFICATE_HEX)).expect("the test certificate is read")
    }

    #[test]
    fn the_shown_fields_are_read_from_a_real_certificate() {
        let certificate = test_certificate();
        assert_eq!(certificate.common_name.as_deref(), Some("test.example"));
        assert_eq!(
            certificate.organization.as_deref(),
            Some("Example Örnek Ltd")
        );
        assert_eq!(
            certificate.issuer_common_name.as_deref(),
            Some("test.example")
        );
        assert_eq!(
            certificate.issuer_organization.as_deref(),
            Some("Example Örnek Ltd")
        );
        assert_eq!(certificate.not_before, Some(TEST_NOT_BEFORE));
        assert_eq!(certificate.not_after, Some(TEST_NOT_AFTER));
        assert_eq!(
            certificate.hosts,
            ["test.example", "*.wild.example", "192.0.2.7"]
        );
        assert!(certificate.is_self_issued);
        assert_eq!(certificate.display_name(), Some("test.example"));
        assert_eq!(certificate.issuer_name(), Some("test.example"));
    }

    #[test]
    fn bytes_that_are_no_certificate_are_refused_not_guessed() {
        let der = bytes_of(TEST_CERTIFICATE_HEX);
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(b"-----BEGIN CERTIFICATE-----"), None);
        // Cut anywhere, the outer length no longer fits.
        for length in [1, 4, 40, der.len() - 1] {
            assert_eq!(parse(&der[..length]), None, "{length}");
        }
        // A length that claims more than there is.
        assert_eq!(parse(&[0x30, 0x84, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]), None);
        // An indefinite length, which DER does not allow.
        assert_eq!(parse(&[0x30, 0x80, 0x00, 0x00]), None);
    }

    #[test]
    fn dates_read_as_calendar_days_in_utc() {
        assert_eq!(date_text(0), "1970-01-01");
        assert_eq!(date_text(-1), "1969-12-31");
        assert_eq!(date_text(TEST_NOT_BEFORE), "2026-11-15");
        assert_eq!(date_text(TEST_NOT_AFTER), "2027-11-15");
        // A leap day and the day after.
        assert_eq!(date_text(1_709_164_800), "2024-02-29");
        assert_eq!(date_text(1_709_251_200), "2024-03-01");
        for days in [-800_000, -1, 0, 59, 11_016, 19_782, 2_932_896] {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days, "{days}");
        }
    }

    #[test]
    fn both_time_forms_are_read_and_odd_ones_are_not() {
        let time = |tag, text: &str| {
            time_of(Element {
                tag,
                content: text.as_bytes(),
                whole: &[],
            })
        };
        assert_eq!(time(tag::UTC_TIME, "700101000000Z"), Some(0));
        assert_eq!(time(tag::UTC_TIME, "491231235959Z"), Some(2_524_607_999));
        assert_eq!(time(tag::GENERALIZED_TIME, "19700101000000Z"), Some(0));
        assert_eq!(
            time(tag::GENERALIZED_TIME, "20261115160050Z"),
            Some(TEST_NOT_BEFORE)
        );
        for odd in [
            "7001010000Z",
            "700101000000",
            "70010100000xZ",
            "701301000000Z",
        ] {
            assert_eq!(time(tag::UTC_TIME, odd), None, "{odd}");
        }
    }

    #[test]
    fn fingerprints_are_pairs_of_capitals_eight_to_a_line() {
        let digest: Vec<u8> = (0u8..32).collect();
        let text = fingerprint_text(&digest);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "00 01 02 03 04 05 06 07");
        assert_eq!(lines[3], "18 19 1A 1B 1C 1D 1E 1F");
    }

    #[test]
    fn names_cover_their_host_and_one_label_under_a_star() {
        let certificate = test_certificate();
        for host in [
            "test.example",
            "TEST.example.",
            "a.wild.example",
            "192.0.2.7",
        ] {
            assert!(covers_host(&certificate, host), "{host}");
        }
        for host in [
            "other.example",
            "wild.example",
            "a.b.wild.example",
            ".wild.example",
            "192.0.2.8",
            "www.test.example",
        ] {
            assert!(!covers_host(&certificate, host), "{host}");
        }
    }

    #[test]
    fn the_common_name_counts_only_without_alternative_names() {
        let old_style = Certificate {
            common_name: Some("legacy.example".to_string()),
            ..Certificate::default()
        };
        assert!(covers_host(&old_style, "legacy.example"));
        let modern = Certificate {
            common_name: Some("legacy.example".to_string()),
            hosts: vec!["www.legacy.example".to_string()],
            ..Certificate::default()
        };
        assert!(!covers_host(&modern, "legacy.example"));
    }

    #[test]
    fn ipv6_hosts_match_whatever_their_spelling() {
        let certificate = Certificate {
            hosts: vec!["2001:db8::1".to_string()],
            ..Certificate::default()
        };
        assert!(covers_host(&certificate, "[2001:DB8:0:0:0:0:0:1]"));
        assert!(!covers_host(&certificate, "2001:db8::2"));
    }

    #[test]
    fn a_refused_chain_says_everything_that_is_wrong_with_it() {
        let chain = [test_certificate()];
        let during = TEST_NOT_BEFORE + 10;
        assert_eq!(
            problems(&chain, "test.example", during, true),
            [Problem::SelfSigned]
        );
        assert_eq!(
            problems(&chain, "other.example", TEST_NOT_AFTER + 1, true),
            [Problem::Expired, Problem::WrongHost, Problem::SelfSigned]
        );
        assert_eq!(
            problems(&chain, "test.example", TEST_NOT_BEFORE - 1, false),
            [Problem::NotYetValid, Problem::SelfSigned]
        );
    }

    #[test]
    fn an_unknown_issuer_is_named_when_the_site_does_not_vouch_for_itself() {
        let issued = Certificate {
            is_self_issued: false,
            ..test_certificate()
        };
        let during = TEST_NOT_BEFORE + 10;
        assert_eq!(
            problems(std::slice::from_ref(&issued), "test.example", during, true),
            [Problem::UntrustedIssuer]
        );
        // Nothing in the fields explains the refusal.
        assert_eq!(
            problems(&[issued], "test.example", during, false),
            [Problem::Unverified]
        );
        assert_eq!(
            problems(&[], "test.example", during, false),
            [Problem::Unverified]
        );
    }

    #[test]
    fn a_handshake_answered_by_something_else_is_named_as_such() {
        // What a network filter's plain HTTP answer on port 443 gives
        // (seen on `*.badssl.com` behind such a filter, 2026-11-18).
        assert_eq!(
            missing_certificate(Some(-9836)),
            MissingCertificate::NotASecureAnswer
        );
        assert_eq!(
            missing_certificate(Some(-9847)),
            MissingCertificate::NotASecureAnswer
        );
    }

    #[test]
    fn other_handshake_failures_only_say_that_no_certificate_came() {
        assert_eq!(missing_certificate(None), MissingCertificate::EndedEarly);
        // errSSLClosedAbort and errSSLPeerHandshakeFail.
        assert_eq!(
            missing_certificate(Some(-9806)),
            MissingCertificate::EndedEarly
        );
        assert_eq!(
            missing_certificate(Some(-9824)),
            MissingCertificate::EndedEarly
        );
    }
}
