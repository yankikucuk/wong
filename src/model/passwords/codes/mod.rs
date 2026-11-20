//! Two-step verification codes (TOTP), phase 3 of the password manager
//! (project decisions 82 and 83; ADR 0049).
//!
//! A code belongs to one saved login and is kept in a Keychain item of its
//! own, bound to that login (`record`). Everything here is pure and tested;
//! the Keychain, the HMAC primitive (CommonCrypto) and the interface are in
//! `services::passwords` and `ui`.
//!
//! - `base32`: the alphabet secrets are written in (RFC 4648).
//! - `totp`: the codes themselves (RFC 4226 truncation, RFC 6238 time
//!   steps, Steam's five letters) and the countdown.
//! - `uri`: reading `otpauth://totp/…`, `steam://…`, a bare secret and
//!   Bitwarden's `login.totp`, and writing a code back as a URI.
//! - `migration`: Google Authenticator's `otpauth-migration://` export, with
//!   a small protobuf reader of its own.
//! - `record`: how a code is written into its Keychain item and checked
//!   against its login on every read.
//! - `access`: which authentication a code read needs (decision 82, 4C)
//!   and the one exception, the copy right after a password fill
//!   (decision 83).
//! - `mapping`: which saved login an imported code belongs to.
//!
//! What is supported is exactly decision 82, 8A: TOTP with HMAC-SHA-1,
//! SHA-256 or SHA-512, 6 to 8 digits, any period from 1 to 300 seconds,
//! and Steam Guard codes. Counter-based codes (HOTP) are not: anything
//! outside that is refused and counted, never guessed.

pub mod access;
pub mod base32;
pub mod mapping;
pub mod migration;
pub mod record;
pub mod totp;
pub mod uri;

use std::fmt;

use super::secret::wipe;

/// The HMAC hash a code is computed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

impl Algorithm {
    /// The name `otpauth` URIs and wong's records use.
    pub fn name(self) -> &'static str {
        match self {
            Algorithm::Sha1 => "SHA1",
            Algorithm::Sha256 => "SHA256",
            Algorithm::Sha512 => "SHA512",
        }
    }

    /// The algorithm a name stands for, in any case; `None` for anything
    /// wong does not support (MD5, for example).
    pub fn from_name(name: &str) -> Option<Algorithm> {
        [Algorithm::Sha1, Algorithm::Sha256, Algorithm::Sha512]
            .into_iter()
            .find(|algorithm| algorithm.name().eq_ignore_ascii_case(name))
    }

    /// The name people read in Settings: `SHA-1`, `SHA-256`, `SHA-512`.
    pub fn display_name(self) -> &'static str {
        match self {
            Algorithm::Sha1 => "SHA-1",
            Algorithm::Sha256 => "SHA-256",
            Algorithm::Sha512 => "SHA-512",
        }
    }
}

/// Which kind of code: the standard one, or Steam Guard's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodeKind {
    /// RFC 6238: digits.
    Totp,
    /// Steam Guard: five characters of [`totp::STEAM_ALPHABET`], always
    /// HMAC-SHA-1 and 30 seconds.
    Steam,
}

impl CodeKind {
    /// The name wong's records use.
    pub fn name(self) -> &'static str {
        match self {
            CodeKind::Totp => "totp",
            CodeKind::Steam => "steam",
        }
    }

    /// The kind a record's name stands for, exactly as [`Self::name`]
    /// writes it.
    pub fn from_name(name: &str) -> Option<CodeKind> {
        match name {
            "totp" => Some(CodeKind::Totp),
            "steam" => Some(CodeKind::Steam),
            _ => None,
        }
    }
}

/// How a code is computed. Only values inside decision 82, 8A can be
/// made ([`CodeParameters::totp`], [`CodeParameters::STEAM`]), so a value
/// of this type is always one wong supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CodeParameters {
    kind: CodeKind,
    algorithm: Algorithm,
    digits: u8,
    period: u32,
}

/// Why a code's parameters are refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterProblem {
    Digits,
    Period,
}

impl CodeParameters {
    /// The fewest digits a TOTP code may have (decision 82, 8A).
    pub const MINIMUM_DIGITS: u8 = 6;
    /// The most digits a TOTP code may have (decision 82, 8A).
    pub const MAXIMUM_DIGITS: u8 = 8;
    /// The shortest period, in seconds.
    pub const MINIMUM_PERIOD: u32 = 1;
    /// The longest period, in seconds.
    pub const MAXIMUM_PERIOD: u32 = 300;
    /// The digits an `otpauth` URI means when it leaves them out.
    pub const DEFAULT_DIGITS: u8 = 6;
    /// The period an `otpauth` URI means when it leaves it out (and the
    /// only one Google Authenticator's export knows).
    pub const DEFAULT_PERIOD: u32 = 30;

    /// Steam Guard's fixed parameters.
    pub const STEAM: CodeParameters = CodeParameters {
        kind: CodeKind::Steam,
        algorithm: Algorithm::Sha1,
        digits: 5,
        period: 30,
    };

    /// TOTP parameters, when they are inside 8A.
    pub fn totp(
        algorithm: Algorithm,
        digits: u8,
        period: u32,
    ) -> Result<CodeParameters, ParameterProblem> {
        if !(Self::MINIMUM_DIGITS..=Self::MAXIMUM_DIGITS).contains(&digits) {
            return Err(ParameterProblem::Digits);
        }
        if !(Self::MINIMUM_PERIOD..=Self::MAXIMUM_PERIOD).contains(&period) {
            return Err(ParameterProblem::Period);
        }
        Ok(CodeParameters {
            kind: CodeKind::Totp,
            algorithm,
            digits,
            period,
        })
    }

    /// The parameters a record names; `None` for any combination wong
    /// would not have written (a Steam record with other values, too).
    pub fn from_parts(
        kind: CodeKind,
        algorithm: Algorithm,
        digits: u8,
        period: u32,
    ) -> Option<CodeParameters> {
        match kind {
            CodeKind::Steam => {
                let steam = CodeParameters::STEAM;
                (algorithm == steam.algorithm && digits == steam.digits && period == steam.period)
                    .then_some(steam)
            }
            CodeKind::Totp => CodeParameters::totp(algorithm, digits, period).ok(),
        }
    }

    /// TOTP or Steam Guard.
    pub fn kind(&self) -> CodeKind {
        self.kind
    }

    /// The HMAC hash (always SHA-1 for Steam).
    pub fn algorithm(&self) -> Algorithm {
        self.algorithm
    }

    /// Digits for TOTP, characters for Steam.
    pub fn digits(&self) -> u8 {
        self.digits
    }

    /// Seconds a code is valid for.
    pub fn period(&self) -> u32 {
        self.period
    }
}

/// A code's shared secret, the key of its HMAC. Wiped when dropped; its
/// `Debug` says only how long it is.
pub struct CodeKey {
    bytes: Vec<u8>,
}

impl CodeKey {
    /// The fewest bytes a key may have: 80 bits. RFC 4226 (section 4)
    /// asks for at least 128 and recommends 160, but issuers still hand
    /// out 80-bit secrets (16 Base32 characters), so decision 82 accepts
    /// 80 and warns below [`Self::RECOMMENDED_BYTES`]. Shorter keys are
    /// refused.
    pub const MINIMUM_BYTES: usize = 10;
    /// Below this (128 bits) wong warns before saving.
    pub const RECOMMENDED_BYTES: usize = 16;
    /// The most bytes a key may have; SHA-512's block size, and far more
    /// than any issuer uses.
    pub const MAXIMUM_BYTES: usize = 128;

    /// A key from `bytes`, when its length is allowed; otherwise the
    /// bytes are wiped and the problem returned.
    pub fn new(mut bytes: Vec<u8>) -> Result<CodeKey, KeyProblem> {
        let problem = if bytes.len() < Self::MINIMUM_BYTES {
            Some(KeyProblem::TooShort)
        } else if bytes.len() > Self::MAXIMUM_BYTES {
            Some(KeyProblem::TooLong)
        } else {
            None
        };
        match problem {
            Some(problem) => {
                wipe(&mut bytes);
                Err(problem)
            }
            None => Ok(CodeKey { bytes }),
        }
    }

    /// The key, for the HMAC and the Keychain only.
    pub fn expose(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether the key is shorter than the 128 bits wong recommends.
    pub fn is_short(&self) -> bool {
        self.bytes.len() < Self::RECOMMENDED_BYTES
    }

    /// The key's length in bits.
    pub fn bits(&self) -> usize {
        self.bytes.len() * 8
    }

    /// A second, independent copy, wiped when dropped too: an import item
    /// with several addresses becomes several logins, each with its code.
    pub fn duplicate(&self) -> CodeKey {
        CodeKey {
            bytes: self.bytes.clone(),
        }
    }

    /// Whether `other` holds the same key, comparing every byte (tests
    /// compare keys read back).
    #[cfg(test)]
    pub fn same_as(&self, other: &CodeKey) -> bool {
        self.bytes.len() == other.bytes.len()
            && self
                .bytes
                .iter()
                .zip(&other.bytes)
                .fold(0u8, |difference, (left, right)| difference | (left ^ right))
                == 0
    }
}

impl Drop for CodeKey {
    fn drop(&mut self) {
        wipe(&mut self.bytes);
    }
}

impl fmt::Debug for CodeKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "CodeKey({} bytes)", self.bytes.len())
    }
}

/// Why a key is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyProblem {
    /// Fewer than 80 bits.
    TooShort,
    /// More than [`CodeKey::MAXIMUM_BYTES`].
    TooLong,
}

/// The longest issuer or account name kept.
pub const NAME_LIMIT: usize = 256;

/// A code as read from a URI, an import or a record: who issued it, the
/// account it is for, how it is computed, and its key.
#[derive(Debug)]
pub struct CodeEntry {
    /// The service's name (`GitHub`), possibly empty.
    pub issuer: String,
    /// The account (`alice@example.com`), possibly empty.
    pub account: String,
    pub parameters: CodeParameters,
    pub key: CodeKey,
}

impl CodeEntry {
    /// A second copy with its own key.
    pub fn duplicate(&self) -> CodeEntry {
        CodeEntry {
            issuer: self.issuer.clone(),
            account: self.account.clone(),
            parameters: self.parameters,
            key: self.key.duplicate(),
        }
    }
}

/// `name` trimmed, when it is short enough and has no control characters;
/// `None` otherwise. Issuer and account names come from QR codes and
/// files, so they are bounded like a user name.
pub fn clean_name(name: &str) -> Option<String> {
    let name = name.trim();
    (name.chars().count() <= NAME_LIMIT && !name.chars().any(char::is_control))
        .then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_parameters_inside_8a_can_be_made() {
        assert!(CodeParameters::totp(Algorithm::Sha1, 6, 30).is_ok());
        assert!(CodeParameters::totp(Algorithm::Sha512, 8, 300).is_ok());
        assert!(CodeParameters::totp(Algorithm::Sha256, 7, 1).is_ok());
        assert_eq!(
            CodeParameters::totp(Algorithm::Sha1, 5, 30),
            Err(ParameterProblem::Digits)
        );
        assert_eq!(
            CodeParameters::totp(Algorithm::Sha1, 9, 30),
            Err(ParameterProblem::Digits)
        );
        assert_eq!(
            CodeParameters::totp(Algorithm::Sha1, 6, 0),
            Err(ParameterProblem::Period)
        );
        assert_eq!(
            CodeParameters::totp(Algorithm::Sha1, 6, 301),
            Err(ParameterProblem::Period)
        );
    }

    #[test]
    fn steam_parameters_are_fixed() {
        let steam = CodeParameters::STEAM;
        assert_eq!(steam.kind(), CodeKind::Steam);
        assert_eq!(steam.algorithm(), Algorithm::Sha1);
        assert_eq!((steam.digits(), steam.period()), (5, 30));
        assert_eq!(
            CodeParameters::from_parts(CodeKind::Steam, Algorithm::Sha1, 5, 30),
            Some(steam)
        );
        assert_eq!(
            CodeParameters::from_parts(CodeKind::Steam, Algorithm::Sha256, 5, 30),
            None
        );
        assert_eq!(
            CodeParameters::from_parts(CodeKind::Steam, Algorithm::Sha1, 6, 30),
            None
        );
    }

    #[test]
    fn algorithms_are_named_without_case() {
        assert_eq!(Algorithm::from_name("sha256"), Some(Algorithm::Sha256));
        assert_eq!(Algorithm::from_name("SHA512"), Some(Algorithm::Sha512));
        assert_eq!(Algorithm::from_name("Sha1"), Some(Algorithm::Sha1));
        assert_eq!(Algorithm::from_name("MD5"), None);
        assert_eq!(Algorithm::from_name("SHA-1"), None);
    }

    #[test]
    fn keys_are_bounded_and_never_printed() {
        assert_eq!(CodeKey::new(vec![1; 9]).err(), Some(KeyProblem::TooShort));
        assert_eq!(CodeKey::new(vec![1; 129]).err(), Some(KeyProblem::TooLong));
        let short = CodeKey::new(vec![7; 10]).unwrap();
        assert!(short.is_short());
        assert_eq!(short.bits(), 80);
        let long = CodeKey::new(vec![7; 20]).unwrap();
        assert!(!long.is_short());
        assert_eq!(format!("{long:?}"), "CodeKey(20 bytes)");
        assert!(long.same_as(&long.duplicate()));
        assert!(!long.same_as(&short));
    }

    #[test]
    fn names_are_trimmed_and_bounded() {
        assert_eq!(clean_name("  GitHub "), Some("GitHub".to_string()));
        assert_eq!(clean_name("a\u{0}b"), None);
        assert_eq!(
            clean_name(&"x".repeat(NAME_LIMIT)).map(|name| name.len()),
            Some(NAME_LIMIT)
        );
        assert_eq!(clean_name(&"x".repeat(NAME_LIMIT + 1)), None);
    }
}
