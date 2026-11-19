//! Base32 (RFC 4648, section 6), the alphabet code secrets are written in.
//!
//! Reading is as forgiving as people need and no more: letters in either
//! case, spaces and dashes between groups (issuers print secrets as
//! `JBSW Y3DP EHPK 3PXP`), and `=` padding at the end, which `otpauth`
//! URIs leave out but some exports keep. Every other character is an
//! error: a mistyped `1` or `0` is not quietly turned into something else,
//! since a wrong secret makes wrong codes the user would only discover at
//! the next login.

use crate::model::passwords::secret::wipe;

/// RFC 4648's alphabet.
const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// The longest text read: more than enough for the largest key wong
/// accepts ([`super::CodeKey::MAXIMUM_BYTES`]) with spaces between groups.
pub const TEXT_LIMIT: usize = 1024;

/// Why a text is not Base32.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base32Error {
    /// Nothing but spaces.
    Empty,
    /// Longer than [`TEXT_LIMIT`].
    TooLong,
    /// A character outside the alphabet (or padding in the middle).
    BadCharacter,
    /// A length no encoder writes (1, 3 or 6 characters left over), or
    /// bits left over that are not zero.
    BadLength,
}

/// The bytes `text` stands for. The caller wipes them when done.
pub fn decode(text: &str) -> Result<Vec<u8>, Base32Error> {
    if text.len() > TEXT_LIMIT {
        return Err(Base32Error::TooLong);
    }
    let symbols = symbols_of(text)?;
    if symbols.is_empty() {
        return Err(Base32Error::Empty);
    }
    // 8 characters carry 5 bytes; what is left over must be a length an
    // encoder writes: 2, 4, 5 or 7 characters for 1, 2, 3 or 4 bytes.
    if matches!(symbols.len() % 8, 1 | 3 | 6) {
        return Err(Base32Error::BadLength);
    }
    let mut bytes = Vec::with_capacity(symbols.len() * 5 / 8);
    let mut buffer: u64 = 0;
    let mut bits = 0u32;
    for value in &symbols {
        buffer = (buffer << 5) | u64::from(*value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    // The bits that do not make a whole byte must be zero (RFC 4648,
    // section 3.5): otherwise the text was not made by an encoder.
    let leftover_is_zero = buffer & ((1u64 << bits) - 1) == 0;
    if !leftover_is_zero {
        wipe(&mut bytes);
        return Err(Base32Error::BadLength);
    }
    Ok(bytes)
}

/// The values of the symbols of `text`, skipping spaces and dashes, with
/// `=` allowed only at the end.
fn symbols_of(text: &str) -> Result<Vec<u8>, Base32Error> {
    let mut symbols = Vec::with_capacity(text.len());
    let mut padding_seen = false;
    for character in text.chars() {
        match character {
            ' ' | '\t' | '-' => continue,
            '=' => padding_seen = true,
            _ if padding_seen => return Err(Base32Error::BadCharacter),
            _ => symbols.push(value_of(character).ok_or(Base32Error::BadCharacter)?),
        }
    }
    Ok(symbols)
}

/// The value of one Base32 letter in either case.
fn value_of(character: char) -> Option<u8> {
    let upper = character.to_ascii_uppercase();
    ALPHABET
        .iter()
        .position(|letter| char::from(*letter) == upper)
        .and_then(|position| u8::try_from(position).ok())
}

/// `bytes` in Base32 without padding, upper case: how wong writes a
/// secret into an `otpauth` URI and its records.
pub fn encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut buffer: u64 = 0;
    let mut bits = 0u32;
    for byte in bytes {
        buffer = (buffer << 8) | u64::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        text.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_4648_test_vectors() {
        // RFC 4648, section 10, without and with padding.
        for (plain, encoded) in [
            ("f", "MY"),
            ("fo", "MZXQ"),
            ("foo", "MZXW6"),
            ("foob", "MZXW6YQ"),
            ("fooba", "MZXW6YTB"),
            ("foobar", "MZXW6YTBOI"),
        ] {
            assert_eq!(encode(plain.as_bytes()), encoded);
            assert_eq!(decode(encoded).unwrap(), plain.as_bytes());
            let padding = "=".repeat((8 - encoded.len() % 8) % 8);
            assert_eq!(
                decode(&format!("{encoded}{padding}")).unwrap(),
                plain.as_bytes()
            );
        }
    }

    #[test]
    fn people_may_type_lower_case_spaces_and_dashes() {
        let expected = b"12345678901234567890".to_vec();
        assert_eq!(
            decode("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap(),
            expected
        );
        assert_eq!(
            decode("gezd gnbv gy3t qojq gezd gnbv gy3t qojq").unwrap(),
            expected
        );
        assert_eq!(
            decode("GEZDGNBV-GY3TQOJQ-GEZDGNBV-GY3TQOJQ").unwrap(),
            expected
        );
    }

    #[test]
    fn anything_else_is_refused() {
        assert_eq!(decode(""), Err(Base32Error::Empty));
        assert_eq!(decode("   "), Err(Base32Error::Empty));
        assert_eq!(decode("ABCD1234"), Err(Base32Error::BadCharacter));
        assert_eq!(decode("ABC0"), Err(Base32Error::BadCharacter));
        assert_eq!(decode("MY=A"), Err(Base32Error::BadCharacter));
        assert_eq!(decode("MZXW6YTB!"), Err(Base32Error::BadCharacter));
        assert_eq!(decode("MZXWé"), Err(Base32Error::BadCharacter));
        assert_eq!(decode("A"), Err(Base32Error::BadLength));
        assert_eq!(decode("ABC"), Err(Base32Error::BadLength));
        assert_eq!(decode("ABCDEF"), Err(Base32Error::BadLength));
        // "MZ" has leftover bits that are not zero ("MY" is "f").
        assert_eq!(decode("MZ"), Err(Base32Error::BadLength));
        assert_eq!(
            decode(&"A".repeat(TEXT_LIMIT + 1)),
            Err(Base32Error::TooLong)
        );
    }

    #[test]
    fn every_length_round_trips() {
        for length in 0..70 {
            let bytes: Vec<u8> = (0..length).map(|index| (index * 37 + 11) as u8).collect();
            let encoded = encode(&bytes);
            if length == 0 {
                assert_eq!(encoded, "");
            } else {
                assert_eq!(decode(&encoded).unwrap(), bytes, "{length}");
            }
        }
    }
}
