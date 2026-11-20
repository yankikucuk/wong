//! Google Authenticator's export: `otpauth-migration://offline?data=…`
//! (ADR 0049, "Google Authenticator").
//!
//! Google's "Transfer accounts" shows one or more QR codes, each an
//! `otpauth-migration` URI whose `data` is Base64 of a protobuf message.
//! Google does not publish the schema; the one below is the community's
//! reading of it (the `otpauth-migration.proto` used by several open
//! source tools), and wong reads only what it needs:
//!
//! ```text
//! MigrationPayload  { repeated OtpParameters otp_parameters = 1;
//!                     int32 version = 2; int32 batch_size = 3;
//!                     int32 batch_index = 4; int32 batch_id = 5; }
//! OtpParameters     { bytes secret = 1; string name = 2; string issuer = 3;
//!                     Algorithm algorithm = 4;  // 1 SHA1, 2 SHA256, 3 SHA512, 4 MD5
//!                     DigitCount digits = 5;    // 1 six, 2 eight
//!                     OtpType type = 6;         // 1 HOTP, 2 TOTP
//!                     int64 counter = 7; }
//! ```
//!
//! The protobuf reader is written here, small and defensive, because the
//! QR code comes from outside: every length is checked against what is
//! left before it is used, varints stop at 10 bytes, only the wire types
//! protobuf defines are skipped (groups are refused), an `OtpParameters`
//! is read only at the top level (no deeper nesting exists), and the
//! input and the number of entries are bounded. A broken message is
//! refused whole; an entry wong does not support (HOTP, MD5, an unknown
//! type, a short secret, a field given twice) is skipped and counted, and
//! the rest are read. Google's export has no period: every entry is 30
//! seconds.

use super::{Algorithm, CodeEntry, CodeKey, CodeParameters, KeyProblem, clean_name};
use crate::model::passwords::secret::{wipe, wipe_string};

/// The longest URI read. One QR code holds at most about 3 KB.
pub const URI_LIMIT: usize = 16 * 1024;
/// The most entries one payload may have; Google's QR codes hold ten.
pub const ENTRY_LIMIT: usize = 100;
/// The most bytes a varint may take (a 64-bit value).
const VARINT_LIMIT: usize = 10;

/// Why an `otpauth-migration` URI is refused as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationError {
    /// Not an `otpauth-migration://offline?data=…` URI.
    NotMigration,
    /// Longer than [`URI_LIMIT`].
    TooLong,
    /// `data` is not Base64.
    BadBase64,
    /// The protobuf message is broken (a length past the end, a varint
    /// too long, a group, a wrong wire type for a known field).
    Malformed,
    /// More than [`ENTRY_LIMIT`] entries.
    TooManyEntries,
}

/// Entries of a payload that were not read, by reason.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MigrationSkips {
    /// Counter-based codes: not supported.
    pub hotp: usize,
    /// MD5, an unknown algorithm, digit count or type.
    pub unsupported: usize,
    /// A secret shorter than 80 bits or longer than wong keeps.
    pub bad_secret: usize,
    /// A field given twice, a name that is not clean UTF-8.
    pub malformed: usize,
}

impl MigrationSkips {
    /// Every entry skipped, whatever the reason.
    pub fn total(&self) -> usize {
        self.hotp + self.unsupported + self.bad_secret + self.malformed
    }
}

/// What one QR code of an export holds.
#[derive(Debug, Default)]
pub struct MigrationBatch {
    pub entries: Vec<CodeEntry>,
    pub skipped: MigrationSkips,
    /// Which QR code of how many this is (from 0), when Google says.
    pub batch_index: Option<u64>,
    pub batch_size: Option<u64>,
}

/// Reads an `otpauth-migration://offline?data=…` URI.
pub fn parse_uri(text: &str) -> Result<MigrationBatch, MigrationError> {
    if text.len() > URI_LIMIT {
        return Err(MigrationError::TooLong);
    }
    let text = text.trim();
    let prefix = "otpauth-migration://offline?";
    let head = text
        .get(..prefix.len())
        .ok_or(MigrationError::NotMigration)?;
    if !head.eq_ignore_ascii_case(prefix) {
        return Err(MigrationError::NotMigration);
    }
    let query = &text[prefix.len()..];
    let data = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("data="))
        .ok_or(MigrationError::NotMigration)?;
    let mut data = super::uri::percent_decode(data, false).ok_or(MigrationError::BadBase64)?;
    let payload = base64_decode(&data);
    // The Base64 text holds every secret of the export (security review
    // L8): wiped as soon as it is decoded.
    wipe_string(&mut data);
    let mut payload = payload.ok_or(MigrationError::BadBase64)?;
    let batch = read_payload(&payload);
    wipe(&mut payload);
    batch
}

/// Standard or URL-safe Base64, padding optional, no spaces inside.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    if text.len() % 4 == 1 {
        return None;
    }
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for character in text.bytes() {
        let value = match character {
            b'A'..=b'Z' => character - b'A',
            b'a'..=b'z' => character - b'a' + 26,
            b'0'..=b'9' => character - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => {
                wipe(&mut bytes);
                return None;
            }
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Some(bytes)
}

/// Protobuf's wire types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WireType {
    Varint,
    Fixed64,
    LengthDelimited,
    Fixed32,
}

/// A cursor over a protobuf message that never reads past its end.
struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    /// A reader at the first field of the message `bytes`.
    fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, position: 0 }
    }

    /// Whether every field of the message has been read.
    fn at_end(&self) -> bool {
        self.position >= self.bytes.len()
    }

    /// A base-128 varint of at most [`VARINT_LIMIT`] bytes.
    fn varint(&mut self) -> Result<u64, MigrationError> {
        let mut value: u64 = 0;
        for index in 0..VARINT_LIMIT {
            let byte = *self
                .bytes
                .get(self.position)
                .ok_or(MigrationError::Malformed)?;
            self.position += 1;
            let part = u64::from(byte & 0x7f);
            // The tenth byte may carry only the top bit of a 64-bit value.
            if index == VARINT_LIMIT - 1 && part > 1 {
                return Err(MigrationError::Malformed);
            }
            value |= part << (7 * index);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(MigrationError::Malformed)
    }

    /// A field's number and wire type. Groups (3, 4) and unknown wire
    /// types are refused; field number 0 does not exist.
    fn key(&mut self) -> Result<(u64, WireType), MigrationError> {
        let key = self.varint()?;
        let wire = match key & 7 {
            0 => WireType::Varint,
            1 => WireType::Fixed64,
            2 => WireType::LengthDelimited,
            5 => WireType::Fixed32,
            _ => return Err(MigrationError::Malformed),
        };
        let number = key >> 3;
        if number == 0 {
            return Err(MigrationError::Malformed);
        }
        Ok((number, wire))
    }

    /// `length` bytes, when that many are left.
    fn take(&mut self, length: u64) -> Result<&'a [u8], MigrationError> {
        let length = usize::try_from(length).map_err(|_| MigrationError::Malformed)?;
        let end = self
            .position
            .checked_add(length)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(MigrationError::Malformed)?;
        let slice = &self.bytes[self.position..end];
        self.position = end;
        Ok(slice)
    }

    /// A length-delimited value.
    fn length_delimited(&mut self) -> Result<&'a [u8], MigrationError> {
        let length = self.varint()?;
        self.take(length)
    }

    /// Steps over a value of a field wong does not read.
    fn skip(&mut self, wire: WireType) -> Result<(), MigrationError> {
        match wire {
            WireType::Varint => self.varint().map(|_| ()),
            WireType::Fixed64 => self.take(8).map(|_| ()),
            WireType::Fixed32 => self.take(4).map(|_| ()),
            WireType::LengthDelimited => self.length_delimited().map(|_| ()),
        }
    }
}

/// The whole `MigrationPayload`.
fn read_payload(bytes: &[u8]) -> Result<MigrationBatch, MigrationError> {
    let mut reader = Reader::new(bytes);
    let mut batch = MigrationBatch::default();
    let mut seen_entries = 0usize;
    while !reader.at_end() {
        let (number, wire) = reader.key()?;
        match (number, wire) {
            (1, WireType::LengthDelimited) => {
                seen_entries += 1;
                if seen_entries > ENTRY_LIMIT {
                    return Err(MigrationError::TooManyEntries);
                }
                let message = reader.length_delimited()?;
                match read_entry(message)? {
                    Ok(entry) => batch.entries.push(entry),
                    Err(skip) => skip.count(&mut batch.skipped),
                }
            }
            (3, WireType::Varint) => batch.batch_size = Some(reader.varint()?),
            (4, WireType::Varint) => batch.batch_index = Some(reader.varint()?),
            // The format's version and the export's id: not needed.
            (2 | 5, WireType::Varint) => {
                reader.varint()?;
            }
            (1..=5, _) => return Err(MigrationError::Malformed),
            _ => reader.skip(wire)?,
        }
    }
    Ok(batch)
}

/// Why one entry is skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skip {
    Hotp,
    Unsupported,
    BadSecret,
    Malformed,
}

impl Skip {
    /// Adds this skip to its reason's count in `skips`.
    fn count(self, skips: &mut MigrationSkips) {
        match self {
            Skip::Hotp => skips.hotp += 1,
            Skip::Unsupported => skips.unsupported += 1,
            Skip::BadSecret => skips.bad_secret += 1,
            Skip::Malformed => skips.malformed += 1,
        }
    }
}

/// The raw fields of one `OtpParameters`, each read at most once.
#[derive(Default)]
struct RawEntry<'a> {
    secret: Option<&'a [u8]>,
    name: Option<&'a [u8]>,
    issuer: Option<&'a [u8]>,
    algorithm: Option<u64>,
    digits: Option<u64>,
    kind: Option<u64>,
    repeated: bool,
}

/// Sets `slot` once; a second value marks the entry as repeated.
fn set_once<T>(slot: &mut Option<T>, value: T, repeated: &mut bool) {
    if slot.is_some() {
        *repeated = true;
    }
    *slot = Some(value);
}

/// One `OtpParameters`. The outer `Err` is a broken message (the whole
/// payload is refused); the inner one an entry that is skipped.
fn read_entry(bytes: &[u8]) -> Result<Result<CodeEntry, Skip>, MigrationError> {
    let mut reader = Reader::new(bytes);
    let mut raw = RawEntry::default();
    while !reader.at_end() {
        let (number, wire) = reader.key()?;
        let repeated = &mut raw.repeated;
        match (number, wire) {
            (1, WireType::LengthDelimited) => {
                set_once(&mut raw.secret, reader.length_delimited()?, repeated)
            }
            (2, WireType::LengthDelimited) => {
                set_once(&mut raw.name, reader.length_delimited()?, repeated)
            }
            (3, WireType::LengthDelimited) => {
                set_once(&mut raw.issuer, reader.length_delimited()?, repeated)
            }
            (4, WireType::Varint) => set_once(&mut raw.algorithm, reader.varint()?, repeated),
            (5, WireType::Varint) => set_once(&mut raw.digits, reader.varint()?, repeated),
            (6, WireType::Varint) => set_once(&mut raw.kind, reader.varint()?, repeated),
            (7, WireType::Varint) => {
                reader.varint()?;
            }
            (1..=7, _) => return Err(MigrationError::Malformed),
            _ => reader.skip(wire)?,
        }
    }
    Ok(entry_from_raw(&raw))
}

/// The entry `raw` describes, or why it is skipped.
fn entry_from_raw(raw: &RawEntry<'_>) -> Result<CodeEntry, Skip> {
    if raw.repeated {
        return Err(Skip::Malformed);
    }
    match raw.kind {
        Some(2) => {}
        Some(1) => return Err(Skip::Hotp),
        _ => return Err(Skip::Unsupported),
    }
    let algorithm = match raw.algorithm.unwrap_or(0) {
        // Unspecified is SHA-1, the default of the Key URI format.
        0 | 1 => Algorithm::Sha1,
        2 => Algorithm::Sha256,
        3 => Algorithm::Sha512,
        _ => return Err(Skip::Unsupported),
    };
    let digits = match raw.digits.unwrap_or(0) {
        0 | 1 => 6,
        2 => 8,
        _ => return Err(Skip::Unsupported),
    };
    let parameters = CodeParameters::totp(algorithm, digits, CodeParameters::DEFAULT_PERIOD)
        .map_err(|_| Skip::Unsupported)?;
    let key =
        CodeKey::new(raw.secret.unwrap_or_default().to_vec()).map_err(|problem| match problem {
            KeyProblem::TooShort | KeyProblem::TooLong => Skip::BadSecret,
        })?;
    let text = |bytes: Option<&[u8]>| {
        std::str::from_utf8(bytes.unwrap_or_default())
            .ok()
            .and_then(clean_name)
    };
    let issuer = text(raw.issuer).ok_or(Skip::Malformed)?;
    let name = text(raw.name).ok_or(Skip::Malformed)?;
    // Google writes the name as "Issuer:account" when it has an issuer.
    let account = match name.split_once(':') {
        Some((prefix, account)) if prefix.trim() == issuer || issuer.is_empty() => {
            account.trim().to_string()
        }
        _ => name,
    };
    let issuer = if issuer.is_empty() {
        name_prefix(raw.name).unwrap_or_default()
    } else {
        issuer
    };
    Ok(CodeEntry {
        issuer,
        account,
        parameters,
        key,
    })
}

/// The issuer an "Issuer:account" name gives, when the entry has no
/// issuer field of its own.
fn name_prefix(name: Option<&[u8]>) -> Option<String> {
    let name = std::str::from_utf8(name?).ok()?;
    let (prefix, _) = name.split_once(':')?;
    clean_name(prefix)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A protobuf varint.
    fn varint(mut value: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                bytes.push(byte);
                return bytes;
            }
            bytes.push(byte | 0x80);
        }
    }

    fn field_bytes(number: u64, bytes: &[u8]) -> Vec<u8> {
        let mut out = varint(number << 3 | 2);
        out.extend(varint(bytes.len() as u64));
        out.extend_from_slice(bytes);
        out
    }

    fn field_varint(number: u64, value: u64) -> Vec<u8> {
        let mut out = varint(number << 3);
        out.extend(varint(value));
        out
    }

    /// An `OtpParameters` message for tests.
    pub(crate) fn entry(
        secret: &[u8],
        name: &str,
        issuer: &str,
        algorithm: u64,
        digits: u64,
        kind: u64,
    ) -> Vec<u8> {
        let mut out = field_bytes(1, secret);
        out.extend(field_bytes(2, name.as_bytes()));
        out.extend(field_bytes(3, issuer.as_bytes()));
        out.extend(field_varint(4, algorithm));
        out.extend(field_varint(5, digits));
        out.extend(field_varint(6, kind));
        out
    }

    /// A payload of `entries`, as the URI Google shows.
    pub(crate) fn uri_of(entries: &[Vec<u8>]) -> String {
        let mut payload = Vec::new();
        for entry in entries {
            payload.extend(field_bytes(1, entry));
        }
        payload.extend(field_varint(2, 1));
        payload.extend(field_varint(3, 1));
        payload.extend(field_varint(4, 0));
        payload.extend(field_varint(5, 12345));
        format!("otpauth-migration://offline?data={}", base64_url(&payload))
    }

    /// Standard Base64 with `+`, `/` and `=` percent-encoded, as the URI in
    /// Google's QR code has it.
    fn base64_url(bytes: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut text = String::new();
        for chunk in bytes.chunks(3) {
            let value = chunk.iter().enumerate().fold(0u32, |value, (index, byte)| {
                value | u32::from(*byte) << (16 - 8 * index)
            });
            for index in 0..=chunk.len() {
                text.push(char::from(
                    TABLE[((value >> (18 - 6 * index)) & 63) as usize],
                ));
            }
            for _ in chunk.len()..3 {
                text.push('=');
            }
        }
        text.replace('+', "%2B")
            .replace('/', "%2F")
            .replace('=', "%3D")
    }

    const SEED: &[u8] = b"12345678901234567890";

    #[test]
    fn a_google_export_is_read() {
        let uri = uri_of(&[
            entry(SEED, "GitHub:alice", "GitHub", 1, 1, 2),
            entry(
                b"12345678901234567890123456789012",
                "bob@example.com",
                "Example",
                2,
                2,
                2,
            ),
            entry(SEED, "Legacy:carol", "", 0, 0, 2),
        ]);
        let batch = parse_uri(&uri).unwrap();
        assert_eq!(batch.skipped, MigrationSkips::default());
        assert_eq!(batch.batch_size, Some(1));
        assert_eq!(batch.batch_index, Some(0));
        let summary: Vec<(&str, &str, Algorithm, u8, u32)> = batch
            .entries
            .iter()
            .map(|entry| {
                (
                    entry.issuer.as_str(),
                    entry.account.as_str(),
                    entry.parameters.algorithm(),
                    entry.parameters.digits(),
                    entry.parameters.period(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("GitHub", "alice", Algorithm::Sha1, 6, 30),
                ("Example", "bob@example.com", Algorithm::Sha256, 8, 30),
                ("Legacy", "carol", Algorithm::Sha1, 6, 30),
            ]
        );
        assert_eq!(batch.entries[0].key.expose(), SEED);
    }

    #[test]
    fn unsupported_entries_are_skipped_and_counted() {
        let mut repeated = entry(SEED, "x", "X", 1, 1, 2);
        repeated.extend(field_varint(5, 2));
        let uri = uri_of(&[
            entry(SEED, "ok", "Ok", 1, 1, 2),
            entry(SEED, "hotp", "H", 1, 1, 1),
            entry(SEED, "md5", "M", 4, 1, 2),
            entry(SEED, "odd digits", "D", 1, 3, 2),
            entry(SEED, "no type", "T", 1, 1, 0),
            entry(b"short", "short", "S", 1, 1, 2),
            entry(SEED, "bad\u{1}name", "B", 1, 1, 2),
            repeated,
        ]);
        let batch = parse_uri(&uri).unwrap();
        assert_eq!(batch.entries.len(), 1);
        assert_eq!(
            batch.skipped,
            MigrationSkips {
                hotp: 1,
                unsupported: 3,
                bad_secret: 1,
                malformed: 2,
            }
        );
        assert_eq!(batch.skipped.total(), 7);
    }

    #[test]
    fn broken_payloads_are_refused_whole() {
        let good = uri_of(&[entry(SEED, "a", "A", 1, 1, 2)]);
        assert!(parse_uri(&good).is_ok());
        let cases: Vec<(String, MigrationError)> = vec![
            (
                "otpauth://totp/x?secret=AAAA".to_string(),
                MigrationError::NotMigration,
            ),
            (
                "otpauth-migration://offline?x=1".to_string(),
                MigrationError::NotMigration,
            ),
            (
                "otpauth-migration://offline?data=@@@@".to_string(),
                MigrationError::BadBase64,
            ),
            (
                "otpauth-migration://offline?data=A".to_string(),
                MigrationError::BadBase64,
            ),
            (
                "otpauth-migration://offline?data=%ZZ".to_string(),
                MigrationError::BadBase64,
            ),
            (
                format!("otpauth-migration://offline?data={}", "A".repeat(URI_LIMIT)),
                MigrationError::TooLong,
            ),
            // A length past the end.
            (
                format!(
                    "otpauth-migration://offline?data={}",
                    base64_url(&[0x0a, 0x7f, 0x01])
                ),
                MigrationError::Malformed,
            ),
            // A varint that never ends.
            (
                format!(
                    "otpauth-migration://offline?data={}",
                    base64_url(&[
                        0x10, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80
                    ])
                ),
                MigrationError::Malformed,
            ),
            // A group (wire type 3).
            (
                format!("otpauth-migration://offline?data={}", base64_url(&[0x0b])),
                MigrationError::Malformed,
            ),
            // Field number 0.
            (
                format!(
                    "otpauth-migration://offline?data={}",
                    base64_url(&[0x00, 0x00])
                ),
                MigrationError::Malformed,
            ),
            // A known field with the wrong wire type.
            (
                format!(
                    "otpauth-migration://offline?data={}",
                    base64_url(&[0x08, 0x01])
                ),
                MigrationError::Malformed,
            ),
        ];
        for (uri, error) in cases {
            assert_eq!(parse_uri(&uri).err(), Some(error), "{uri}");
        }
    }

    #[test]
    fn too_many_entries_are_refused() {
        let entries: Vec<Vec<u8>> = (0..=ENTRY_LIMIT)
            .map(|_| entry(SEED, "a", "A", 1, 1, 2))
            .collect();
        assert_eq!(
            parse_uri(&uri_of(&entries)).err(),
            Some(MigrationError::TooManyEntries)
        );
    }

    #[test]
    fn unknown_fields_are_stepped_over() {
        let mut with_extras = entry(SEED, "a", "A", 1, 1, 2);
        with_extras.extend(field_bytes(9, b"future"));
        with_extras.extend([0x51, 1, 2, 3, 4, 5, 6, 7, 8]); // field 10, fixed64
        with_extras.extend([0x5d, 1, 2, 3, 4]); // field 11, fixed32
        with_extras.extend(field_varint(7, 99)); // counter, ignored for TOTP
        let batch = parse_uri(&uri_of(&[with_extras])).unwrap();
        assert_eq!(batch.entries.len(), 1);
    }

    #[test]
    fn varints_are_bounded() {
        let mut reader = Reader::new(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01]);
        assert_eq!(reader.varint(), Ok(u64::MAX));
        let mut reader = Reader::new(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02]);
        assert_eq!(reader.varint(), Err(MigrationError::Malformed));
        let mut reader = Reader::new(&[0x80]);
        assert_eq!(reader.varint(), Err(MigrationError::Malformed));
        let mut reader = Reader::new(&[0x0a, 0xff, 0xff, 0xff, 0xff, 0x0f]);
        assert!(reader.key().is_ok());
        assert_eq!(reader.length_delimited(), Err(MigrationError::Malformed));
    }

    /// Fuzz-style: every truncation, every single-byte change and a few
    /// thousand pseudo-random inputs must end in a value or an error,
    /// never a panic or a hang.
    #[test]
    fn hostile_payloads_never_panic() {
        let mut payload = Vec::new();
        for entry_bytes in [
            entry(SEED, "GitHub:alice", "GitHub", 1, 1, 2),
            entry(SEED, "b", "B", 2, 2, 1),
        ] {
            payload.extend(field_bytes(1, &entry_bytes));
        }
        payload.extend(field_varint(3, 1));
        for end in 0..=payload.len() {
            let _ = read_payload(&payload[..end]);
        }
        for index in 0..payload.len() {
            for value in [0x00, 0x01, 0x07, 0x0a, 0x7f, 0x80, 0xff] {
                let mut changed = payload.clone();
                changed[index] = value;
                let _ = read_payload(&changed);
            }
        }
        // A small linear congruential generator: reproducible noise.
        let mut state: u64 = 0x2545_f491_4f6c_dd1d;
        for length in 0..2000usize {
            let noise: Vec<u8> = (0..length % 97)
                .map(|_| {
                    state = state
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1);
                    (state >> 56) as u8
                })
                .collect();
            let _ = read_payload(&noise);
            let _ = base64_decode(&String::from_utf8_lossy(&noise));
        }
    }
}
