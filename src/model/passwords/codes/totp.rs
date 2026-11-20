//! Computing a code (RFC 4226 and RFC 6238) and its countdown.
//!
//! A code for time `t` (seconds since 1970, wall-clock time):
//!
//! 1. the time step `T = floor(t / period)`, as 8 bytes, big-endian
//!    (RFC 6238, section 4.2; `T0` is 0);
//! 2. `HMAC(key, T)` with the code's hash ([`MacFunction`]);
//! 3. dynamic truncation (RFC 4226, section 5.3): the low 4 bits of the
//!    last byte pick an offset; the 31 bits from there are the number;
//! 4. TOTP: the number modulo `10^digits`, padded with zeros. Steam: five
//!    times, the number modulo 26 picks a letter of [`STEAM_ALPHABET`] and
//!    the number is divided by 26.
//!
//! Wall-clock time, not a monotonic clock: a code is valid for the
//! server's idea of the time, which is the real time of day. A Mac whose
//! clock is wrong makes wrong codes; nothing here can fix that.
//!
//! The HMAC itself is the system's (CommonCrypto, in
//! `services::passwords::hmac`); this module only arranges what goes in
//! and reads what comes out.

use super::{Algorithm, CodeKey, CodeKind, CodeParameters};
use crate::model::passwords::secret::{Secret, wipe};

/// Steam Guard's 26 characters: digits and capitals without the ones that
/// read alike (no 0, 1, A, E, I, L, O, S, U, Z).
pub const STEAM_ALPHABET: &[u8; 26] = b"23456789BCDFGHJKMNPQRTVWXY";

/// An HMAC primitive: `HMAC(key, message)` with `algorithm`'s hash.
pub trait MacFunction {
    /// The HMAC of `message` under `key`. The caller wipes the digest; a
    /// digest of the wrong length is refused ([`CodeError::BadMac`]).
    fn mac(&self, algorithm: Algorithm, key: &[u8], message: &[u8]) -> Vec<u8>;
}

/// Why no code can be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeError {
    /// The HMAC came back with a length its hash does not have.
    BadMac,
}

/// A code and how long it stays valid.
#[derive(Debug)]
pub struct CurrentCode {
    /// The code, wiped when dropped.
    pub code: Secret,
    /// Whole seconds until the next code (1 to the period).
    pub seconds_left: u32,
}

/// The code for `unix_seconds` with `parameters` and `key`.
pub fn code_at(
    parameters: &CodeParameters,
    key: &CodeKey,
    unix_seconds: u64,
    mac: &dyn MacFunction,
) -> Result<CurrentCode, CodeError> {
    let period = u64::from(parameters.period());
    let step = unix_seconds / period;
    let mut digest = mac.mac(parameters.algorithm(), key.expose(), &step.to_be_bytes());
    let number = truncate(&digest, parameters.algorithm());
    wipe(&mut digest);
    let number = number.ok_or(CodeError::BadMac)?;
    let code = match parameters.kind() {
        CodeKind::Totp => decimal_code(number, parameters.digits()),
        CodeKind::Steam => steam_code(number, parameters.digits()),
    };
    Ok(CurrentCode {
        code: Secret::new(code),
        seconds_left: seconds_left(parameters.period(), unix_seconds),
    })
}

/// Whole seconds from `unix_seconds` until the next time step of
/// `period`: `period` right at the start of a step, 1 in its last second.
pub fn seconds_left(period: u32, unix_seconds: u64) -> u32 {
    let period = u64::from(period.max(1));
    // The remainder is below `period`, which came from a u32.
    u32::try_from(period - unix_seconds % period).unwrap_or(1)
}

/// The length an HMAC with `algorithm`'s hash has.
fn mac_length(algorithm: Algorithm) -> usize {
    match algorithm {
        Algorithm::Sha1 => 20,
        Algorithm::Sha256 => 32,
        Algorithm::Sha512 => 64,
    }
}

/// RFC 4226's dynamic truncation: 31 bits of `digest` from the offset its
/// last byte names. `None` when the digest is not as long as its hash's.
fn truncate(digest: &[u8], algorithm: Algorithm) -> Option<u32> {
    if digest.len() != mac_length(algorithm) {
        return None;
    }
    let offset = usize::from(digest.last()? & 0x0f);
    let bytes: [u8; 4] = digest.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes) & 0x7fff_ffff)
}

/// `number` modulo `10^digits`, padded with leading zeros.
fn decimal_code(number: u32, digits: u8) -> String {
    let modulus = 10u64.pow(u32::from(digits));
    format!(
        "{:0width$}",
        u64::from(number) % modulus,
        width = usize::from(digits)
    )
}

/// Steam's code: `length` letters of [`STEAM_ALPHABET`], least
/// significant first.
fn steam_code(mut number: u32, length: u8) -> String {
    let base = STEAM_ALPHABET.len() as u32;
    (0..length)
        .map(|_| {
            let letter = STEAM_ALPHABET[(number % base) as usize];
            number /= base;
            char::from(letter)
        })
        .collect()
}

/// The code grouped for reading: `482 913`, `0708 1804`, `7W6CJ`.
pub fn grouped(code: &str) -> String {
    let length = code.chars().count();
    if !(6..=8).contains(&length) || !code.chars().all(|character| character.is_ascii_digit()) {
        return code.to_string();
    }
    let split = length.div_ceil(2);
    format!("{} {}", &code[..split], &code[split..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::passwords::hmac::SystemMac;

    fn key(bytes: &[u8]) -> CodeKey {
        CodeKey::new(bytes.to_vec()).unwrap()
    }

    /// RFC 6238, Appendix B: the seeds (20, 32 and 64 bytes of the ASCII
    /// digits), 8 digits, 30 seconds, for each hash.
    #[test]
    fn rfc_6238_appendix_b() {
        let sha1 = key(b"12345678901234567890");
        let sha256 = key(b"12345678901234567890123456789012");
        let sha512 = key(b"1234567890123456789012345678901234567890123456789012345678901234");
        let cases: [(u64, [&str; 3]); 6] = [
            (59, ["94287082", "46119246", "90693936"]),
            (1_111_111_109, ["07081804", "68084774", "25091201"]),
            (1_111_111_111, ["14050471", "67062674", "99943326"]),
            (1_234_567_890, ["89005924", "91819424", "93441116"]),
            (2_000_000_000, ["69279037", "90698825", "38618901"]),
            (20_000_000_000, ["65353130", "77737706", "47863826"]),
        ];
        for (time, expected) in cases {
            for (index, (algorithm, seed)) in [
                (Algorithm::Sha1, &sha1),
                (Algorithm::Sha256, &sha256),
                (Algorithm::Sha512, &sha512),
            ]
            .into_iter()
            .enumerate()
            {
                let parameters = CodeParameters::totp(algorithm, 8, 30).unwrap();
                let code = code_at(&parameters, seed, time, &SystemMac).unwrap();
                assert_eq!(
                    code.code.expose(),
                    expected[index],
                    "{algorithm:?} at {time}"
                );
            }
        }
    }

    /// RFC 4226, Appendix D: HOTP values for counters 0 to 9 with the
    /// 20-byte seed and 6 digits. A TOTP time step is that counter, so a
    /// period of 1 second at time `n` checks the truncation directly.
    #[test]
    fn rfc_4226_appendix_d_truncation() {
        let seed = key(b"12345678901234567890");
        let expected = [
            "755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583",
            "399871", "520489",
        ];
        let parameters = CodeParameters::totp(Algorithm::Sha1, 6, 1).unwrap();
        for (counter, value) in expected.iter().enumerate() {
            let code = code_at(&parameters, &seed, counter as u64, &SystemMac).unwrap();
            assert_eq!(code.code.expose(), *value, "counter {counter}");
        }
    }

    /// Steam Guard: the public test vector of Bitwarden's open source SDK
    /// (`steam://HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ` at 2023-01-01T00:00:00Z
    /// is `7W6CJ`), also computed independently with Python's `hmac`.
    #[test]
    fn steam_codes_use_five_letters() {
        let secret = super::super::base32::decode("HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ").unwrap();
        let code = code_at(
            &CodeParameters::STEAM,
            &key(&secret),
            1_672_531_200,
            &SystemMac,
        )
        .unwrap();
        assert_eq!(code.code.expose(), "7W6CJ");
        assert!(
            code.code
                .expose()
                .bytes()
                .all(|letter| STEAM_ALPHABET.contains(&letter))
        );
    }

    #[test]
    fn six_and_seven_digits_are_the_low_digits() {
        let seed = key(b"12345678901234567890");
        let seven = CodeParameters::totp(Algorithm::Sha1, 7, 30).unwrap();
        let six = CodeParameters::totp(Algorithm::Sha1, 6, 30).unwrap();
        assert_eq!(
            code_at(&seven, &seed, 59, &SystemMac)
                .unwrap()
                .code
                .expose(),
            "4287082"
        );
        assert_eq!(
            code_at(&six, &seed, 59, &SystemMac).unwrap().code.expose(),
            "287082"
        );
    }

    #[test]
    fn the_countdown_runs_from_the_period_to_one() {
        assert_eq!(seconds_left(30, 0), 30);
        assert_eq!(seconds_left(30, 29), 1);
        assert_eq!(seconds_left(30, 30), 30);
        assert_eq!(seconds_left(30, 59), 1);
        assert_eq!(seconds_left(1, 12345), 1);
        assert_eq!(seconds_left(300, 1), 299);
        let seed = key(b"12345678901234567890");
        let parameters = CodeParameters::totp(Algorithm::Sha1, 6, 30).unwrap();
        let code = code_at(&parameters, &seed, 1_111_111_109, &SystemMac).unwrap();
        assert_eq!(code.seconds_left, 1);
    }

    #[test]
    fn a_digest_of_the_wrong_length_makes_no_code() {
        struct Broken;
        impl MacFunction for Broken {
            fn mac(&self, _algorithm: Algorithm, _key: &[u8], _message: &[u8]) -> Vec<u8> {
                vec![0xff; 5]
            }
        }
        let parameters = CodeParameters::totp(Algorithm::Sha1, 6, 30).unwrap();
        let result = code_at(&parameters, &key(&[1; 20]), 0, &Broken);
        assert_eq!(result.err(), Some(CodeError::BadMac));
    }

    #[test]
    fn codes_are_grouped_for_reading() {
        assert_eq!(grouped("482913"), "482 913");
        assert_eq!(grouped("4829135"), "4829 135");
        assert_eq!(grouped("07081804"), "0708 1804");
        assert_eq!(grouped("7W6CJ"), "7W6CJ");
    }
}
