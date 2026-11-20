//! Reading a code from what people and exports hold, and writing one back
//! (ADR 0049, "Parsing").
//!
//! [`parse`] takes any of the forms decision 82 names:
//!
//! - `otpauth://totp/Issuer:account?secret=…&issuer=…&algorithm=…&digits=…&period=…`
//!   (Google's Key URI format; scheme, type, parameter names and the
//!   algorithm's name in any case);
//! - `steam://SECRET`, Steam Guard's form as Bitwarden keeps it;
//! - a bare Base32 secret, which means SHA-1, 6 digits, 30 seconds;
//! - Bitwarden's `login.totp`, which is any of the three.
//!
//! What is refused, never guessed: `otpauth://hotp` (counter codes, not
//! supported), an algorithm other than SHA-1, SHA-256 or SHA-512, digits
//! outside 6 to 8, a period outside 1 to 300 seconds, a secret that is not
//! Base32 or is shorter than 80 bits, a parameter given twice (which value
//! would count?), and names with control characters or longer than
//! [`super::NAME_LIMIT`]. `otpauth-migration://` is Google's export of
//! many codes; it is read by `migration`, not here.
//!
//! [`to_uri`] writes a code as an `otpauth` URI (`steam://` for Steam), for
//! the `login_totp` column of an export, so that it reads back the same.

use super::base32;
use super::{
    Algorithm, CodeEntry, CodeKey, CodeKind, CodeParameters, KeyProblem, ParameterProblem,
    clean_name,
};
use crate::model::passwords::secret::{Secret, wipe_string, wipe_vec};

/// The longest text read as a code.
pub const TEXT_LIMIT: usize = 4096;

/// The most query parameters an `otpauth` URI may have; real ones have
/// five or six.
const PARAMETER_LIMIT: usize = 32;

/// Why a text is not a code wong takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeProblem {
    /// Nothing but spaces.
    Empty,
    /// Longer than [`TEXT_LIMIT`].
    TooLong,
    /// A counter-based code (`otpauth://hotp`): not supported.
    Hotp,
    /// A Google Authenticator export: read it with the import.
    Migration,
    /// Neither an `otpauth` or `steam` URI nor a Base32 secret.
    UnknownForm,
    /// An `otpauth` URI that is not well formed.
    Malformed,
    /// A parameter given twice.
    RepeatedParameter,
    /// No `secret` parameter.
    MissingSecret,
    /// A secret that is not Base32.
    BadSecret,
    /// A secret shorter than 80 bits.
    ShortSecret,
    /// A secret longer than wong keeps.
    LongSecret,
    /// An algorithm other than SHA-1, SHA-256 or SHA-512.
    UnsupportedAlgorithm,
    /// Digits outside 6 to 8.
    UnsupportedDigits,
    /// A period outside 1 to 300 seconds.
    UnsupportedPeriod,
    /// An issuer or account name with control characters, or too long.
    BadName,
}

impl From<KeyProblem> for CodeProblem {
    fn from(problem: KeyProblem) -> CodeProblem {
        match problem {
            KeyProblem::TooShort => CodeProblem::ShortSecret,
            KeyProblem::TooLong => CodeProblem::LongSecret,
        }
    }
}

impl From<ParameterProblem> for CodeProblem {
    fn from(problem: ParameterProblem) -> CodeProblem {
        match problem {
            ParameterProblem::Digits => CodeProblem::UnsupportedDigits,
            ParameterProblem::Period => CodeProblem::UnsupportedPeriod,
        }
    }
}

/// The code `text` holds, in any form [`parse`]'s module lists.
pub fn parse(text: &str) -> Result<CodeEntry, CodeProblem> {
    if text.len() > TEXT_LIMIT {
        return Err(CodeProblem::TooLong);
    }
    let text = text.trim();
    if text.is_empty() {
        return Err(CodeProblem::Empty);
    }
    if let Some(rest) = strip_prefix_ignoring_case(text, "otpauth://") {
        return parse_otpauth(rest);
    }
    if strip_prefix_ignoring_case(text, "otpauth-migration://").is_some() {
        return Err(CodeProblem::Migration);
    }
    if let Some(secret) = strip_prefix_ignoring_case(text, "steam://") {
        return Ok(CodeEntry {
            issuer: "Steam".to_string(),
            account: String::new(),
            parameters: CodeParameters::STEAM,
            key: key_from_base32(secret)?,
        });
    }
    // Any other scheme, or a colon no Base32 secret has.
    if text.contains(':') {
        return Err(CodeProblem::UnknownForm);
    }
    Ok(CodeEntry {
        issuer: String::new(),
        account: String::new(),
        parameters: CodeParameters::totp(
            Algorithm::Sha1,
            CodeParameters::DEFAULT_DIGITS,
            CodeParameters::DEFAULT_PERIOD,
        )?,
        key: key_from_base32(text)?,
    })
}

/// `text` without `prefix`, compared without case; `None` when it does
/// not start with it.
fn strip_prefix_ignoring_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// The key a Base32 secret stands for.
fn key_from_base32(text: &str) -> Result<CodeKey, CodeProblem> {
    let bytes = base32::decode(text).map_err(|_| CodeProblem::BadSecret)?;
    Ok(CodeKey::new(bytes)?)
}

/// An `otpauth://` URI, from just after the scheme.
fn parse_otpauth(rest: &str) -> Result<CodeEntry, CodeProblem> {
    // A fragment is not part of the Key URI format; leave it out.
    let rest = rest.split('#').next().unwrap_or_default();
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (kind, label) = path.split_once('/').unwrap_or((path, ""));
    match kind.to_ascii_lowercase().as_str() {
        "totp" => {}
        "hotp" => return Err(CodeProblem::Hotp),
        _ => return Err(CodeProblem::Malformed),
    }
    let label = percent_decode(label, false).ok_or(CodeProblem::Malformed)?;
    let mut parameters = query_parameters(query)?;
    let mut secret = take_parameter(&mut parameters, "secret").ok_or(CodeProblem::MissingSecret)?;
    let key = key_from_base32(&secret);
    wipe_string(&mut secret);
    let key = key?;
    let algorithm = match take_parameter(&mut parameters, "algorithm") {
        Some(name) => Algorithm::from_name(&name).ok_or(CodeProblem::UnsupportedAlgorithm)?,
        None => Algorithm::Sha1,
    };
    let digits = match take_parameter(&mut parameters, "digits") {
        Some(text) => number::<u8>(&text).ok_or(CodeProblem::UnsupportedDigits)?,
        None => CodeParameters::DEFAULT_DIGITS,
    };
    let period = match take_parameter(&mut parameters, "period") {
        Some(text) => number::<u32>(&text).ok_or(CodeProblem::UnsupportedPeriod)?,
        None => CodeParameters::DEFAULT_PERIOD,
    };
    let code_parameters = CodeParameters::totp(algorithm, digits, period)?;
    let (label_issuer, account) = match label.split_once(':') {
        Some((issuer, account)) => (issuer.to_string(), account.to_string()),
        None => (String::new(), label.clone()),
    };
    // The parameter is the issuer Google's format trusts; the label's
    // prefix is the older way of saying it.
    let issuer = take_parameter(&mut parameters, "issuer").unwrap_or(label_issuer);
    Ok(CodeEntry {
        issuer: clean_name(&issuer).ok_or(CodeProblem::BadName)?,
        account: clean_name(&account).ok_or(CodeProblem::BadName)?,
        parameters: code_parameters,
        key,
    })
}

/// A number written in ASCII digits only (no sign, no spaces, no
/// leading `+`), when it fits `T`.
fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    let digits_only =
        !text.is_empty() && text.len() <= 10 && text.bytes().all(|byte| byte.is_ascii_digit());
    digits_only.then(|| text.parse().ok()).flatten()
}

/// The query's parameters, names in lower case, values decoded. A name
/// given twice, too many parameters, or broken percent escapes are
/// refused.
fn query_parameters(query: &str) -> Result<Vec<(String, String)>, CodeProblem> {
    let mut parameters = Vec::new();
    read_query_parameters(query, &mut parameters)?;
    Ok(parameters)
}

/// Decodes the query's parameters into `parameters`. When it refuses
/// the query, every name and value decoded so far is wiped and emptied
/// first, whatever the reason: one of them may be the secret.
fn read_query_parameters(
    query: &str,
    parameters: &mut Vec<(String, String)>,
) -> Result<(), CodeProblem> {
    let result = decode_query_parameters(query, parameters);
    if result.is_err() {
        for (name, value) in parameters.iter_mut() {
            wipe_string(name);
            wipe_string(value);
        }
    }
    result
}

/// Appends the query's parameters to `parameters` until the first
/// problem; [`read_query_parameters`] wipes what it appended on a
/// problem.
fn decode_query_parameters(
    query: &str,
    parameters: &mut Vec<(String, String)>,
) -> Result<(), CodeProblem> {
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        if parameters.len() >= PARAMETER_LIMIT {
            return Err(CodeProblem::Malformed);
        }
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let mut name = percent_decode(name, true).ok_or(CodeProblem::Malformed)?;
        name.make_ascii_lowercase();
        let Some(mut value) = percent_decode(value, true) else {
            wipe_string(&mut name);
            return Err(CodeProblem::Malformed);
        };
        if parameters.iter().any(|(seen, _)| *seen == name) {
            wipe_string(&mut name);
            wipe_string(&mut value);
            return Err(CodeProblem::RepeatedParameter);
        }
        parameters.push((name, value));
    }
    Ok(())
}

/// Takes the value of `name` out of `parameters`.
fn take_parameter(parameters: &mut Vec<(String, String)>, name: &str) -> Option<String> {
    let position = parameters.iter().position(|(seen, _)| seen == name)?;
    Some(parameters.remove(position).1)
}

/// `text` with its `%XX` escapes decoded, and in a query (`plus_is_space`)
/// `+` read as a space, as form encoding writes it. `None` for a broken
/// escape or bytes that are not UTF-8; what was decoded before the
/// problem is wiped either way, since the text may be a secret.
pub fn percent_decode(text: &str, plus_is_space: bool) -> Option<String> {
    // Decoding never makes the text longer, so the buffer never grows
    // and leaves no copy behind in freed memory.
    let mut decoded = Vec::with_capacity(text.len());
    decode_escapes(text.as_bytes(), plus_is_space, &mut decoded)?;
    match String::from_utf8(decoded) {
        Ok(text) => Some(text),
        Err(error) => {
            wipe_vec(&mut error.into_bytes());
            None
        }
    }
}

/// Appends `bytes` with their escapes decoded to `decoded`, as
/// [`percent_decode`] reads them. On a broken escape, `decoded` is wiped
/// and emptied and the answer is `None`.
fn decode_escapes(bytes: &[u8], plus_is_space: bool, decoded: &mut Vec<u8>) -> Option<()> {
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                let Some(value) = escape_value(bytes, index) else {
                    wipe_vec(decoded);
                    return None;
                };
                decoded.push(value);
                index += 3;
            }
            b'+' if plus_is_space => {
                decoded.push(b' ');
                index += 1;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    Some(())
}

/// The byte the `%XX` escape starting at `bytes[percent]` stands for, or
/// `None` when the two hexadecimal digits are not both there.
fn escape_value(bytes: &[u8], percent: usize) -> Option<u8> {
    let high = hex_value(*bytes.get(percent + 1)?)?;
    let low = hex_value(*bytes.get(percent + 2)?)?;
    Some(high * 16 + low)
}

/// The value of one hexadecimal digit, in either case.
fn hex_value(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}

/// `text` percent-encoded for a URI: letters, digits and `-._~` stay,
/// everything else becomes `%XX` of its UTF-8 bytes.
fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// The code as a URI that `parse` (and Bitwarden) read back the same:
/// `otpauth://totp/Issuer:account?secret=…&issuer=…&algorithm=…&digits=…&period=…`
/// with every parameter written out, or `steam://SECRET`. A secret
/// itself, so it is returned as a [`Secret`].
pub fn to_uri(issuer: &str, account: &str, parameters: &CodeParameters, key: &CodeKey) -> Secret {
    let mut secret = base32::encode(key.expose());
    let uri = match parameters.kind() {
        CodeKind::Steam => format!("steam://{secret}"),
        CodeKind::Totp => {
            let label = if issuer.is_empty() {
                percent_encode(account)
            } else {
                format!("{}:{}", percent_encode(issuer), percent_encode(account))
            };
            let mut uri = format!("otpauth://totp/{label}?secret={secret}");
            if !issuer.is_empty() {
                uri.push_str("&issuer=");
                uri.push_str(&percent_encode(issuer));
            }
            uri.push_str(&format!(
                "&algorithm={}&digits={}&period={}",
                parameters.algorithm().name(),
                parameters.digits(),
                parameters.period()
            ));
            uri
        }
    };
    wipe_string(&mut secret);
    Secret::new(uri)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::passwords::secret::spare_capacity_is_zero;

    /// The RFC 6238 SHA-1 seed in Base32: a test key, not anyone's secret.
    const SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    fn parsed(text: &str) -> CodeEntry {
        parse(text).unwrap_or_else(|problem| panic!("{text}: {problem:?}"))
    }

    #[test]
    fn a_full_otpauth_uri_is_read() {
        let entry = parsed(&format!(
            "otpauth://totp/Example%20Co:alice%40example.com?secret={SEED}&issuer=Example%20Co&algorithm=SHA256&digits=8&period=60"
        ));
        assert_eq!(entry.issuer, "Example Co");
        assert_eq!(entry.account, "alice@example.com");
        assert_eq!(entry.parameters.algorithm(), Algorithm::Sha256);
        assert_eq!(entry.parameters.digits(), 8);
        assert_eq!(entry.parameters.period(), 60);
        assert_eq!(entry.key.expose(), b"12345678901234567890");
    }

    #[test]
    fn defaults_case_and_spacing_are_forgiven() {
        let entry = parsed(&format!(
            "OTPAUTH://TOTP/alice?SECRET={}&Issuer=Example+Co",
            SEED.to_lowercase()
        ));
        assert_eq!(entry.issuer, "Example Co");
        assert_eq!(entry.account, "alice");
        assert_eq!(
            entry.parameters,
            CodeParameters::totp(Algorithm::Sha1, 6, 30).unwrap()
        );
        let spaced =
            parsed("otpauth://totp/x?secret=GEZD%20GNBV%20GY3T%20QOJQ%20GEZD%20GNBV%20GY3T%20QOJQ");
        assert_eq!(spaced.key.expose(), b"12345678901234567890");
        let labelled = parsed(&format!("otpauth://totp/Label%3Aaccount?secret={SEED}"));
        assert_eq!(
            (labelled.issuer.as_str(), labelled.account.as_str()),
            ("Label", "account")
        );
        let no_label = parsed(&format!("otpauth://totp/?secret={SEED}"));
        assert_eq!(
            (no_label.issuer.as_str(), no_label.account.as_str()),
            ("", "")
        );
        let unknown_parameter = parsed(&format!(
            "otpauth://totp/x?secret={SEED}&image=https%3A%2F%2Fexample.com%2Fa.png"
        ));
        assert_eq!(unknown_parameter.account, "x");
    }

    #[test]
    fn bare_and_steam_secrets_are_read() {
        let bare = parsed(&format!("  {SEED}\n"));
        assert_eq!(
            bare.parameters,
            CodeParameters::totp(Algorithm::Sha1, 6, 30).unwrap()
        );
        let spaced = parsed("gezd gnbv gy3t qojq gezd gnbv gy3t qojq");
        assert!(spaced.key.same_as(&bare.key));
        let steam = parsed("StEaM://HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ");
        assert_eq!(steam.parameters, CodeParameters::STEAM);
        assert_eq!(steam.issuer, "Steam");
    }

    #[test]
    fn everything_outside_8a_is_refused() {
        let cases = [
            (String::new(), CodeProblem::Empty),
            ("   ".to_string(), CodeProblem::Empty),
            (
                format!("otpauth://hotp/x?secret={SEED}&counter=1"),
                CodeProblem::Hotp,
            ),
            (
                format!("otpauth://yotp/x?secret={SEED}"),
                CodeProblem::Malformed,
            ),
            (
                "otpauth-migration://offline?data=AA".to_string(),
                CodeProblem::Migration,
            ),
            (
                format!("https://example.com/?secret={SEED}"),
                CodeProblem::UnknownForm,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&algorithm=MD5"),
                CodeProblem::UnsupportedAlgorithm,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&digits=5"),
                CodeProblem::UnsupportedDigits,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&digits=9"),
                CodeProblem::UnsupportedDigits,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&digits=-6"),
                CodeProblem::UnsupportedDigits,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&digits=+6"),
                CodeProblem::UnsupportedDigits,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&digits=99999999999"),
                CodeProblem::UnsupportedDigits,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&period=0"),
                CodeProblem::UnsupportedPeriod,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&period=301"),
                CodeProblem::UnsupportedPeriod,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&period=1e3"),
                CodeProblem::UnsupportedPeriod,
            ),
            (
                "otpauth://totp/x?issuer=a".to_string(),
                CodeProblem::MissingSecret,
            ),
            (
                "otpauth://totp/x?secret=ABC1".to_string(),
                CodeProblem::BadSecret,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&secret={SEED}"),
                CodeProblem::RepeatedParameter,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&DIGITS=6&digits=7"),
                CodeProblem::RepeatedParameter,
            ),
            // 72 and 64 bits: below the 80-bit floor.
            (
                "otpauth://totp/x?secret=GEZDGNBVGY3TQOI".to_string(),
                CodeProblem::ShortSecret,
            ),
            ("GEZDGNBVGY3TQ".to_string(), CodeProblem::ShortSecret),
            (
                format!("otpauth://totp/x?secret={}", "A".repeat(208)),
                CodeProblem::LongSecret,
            ),
            (
                format!("otpauth://totp/a%00b?secret={SEED}"),
                CodeProblem::BadName,
            ),
            (
                format!("otpauth://totp/x?secret={SEED}&issuer={}", "x".repeat(300)),
                CodeProblem::BadName,
            ),
            (
                format!("otpauth://totp/%E0%A4?secret={SEED}"),
                CodeProblem::Malformed,
            ),
            (
                format!("otpauth://totp/%4?secret={SEED}"),
                CodeProblem::Malformed,
            ),
            (
                format!(
                    "otpauth://totp/x?secret={SEED}{}",
                    (0..40)
                        .map(|index| format!("&a{index}=b"))
                        .collect::<String>()
                ),
                CodeProblem::Malformed,
            ),
            ("A".repeat(TEXT_LIMIT + 1), CodeProblem::TooLong),
            ("steam://".to_string(), CodeProblem::BadSecret),
            ("mailto:a@b".to_string(), CodeProblem::UnknownForm),
        ];
        for (text, problem) in cases {
            assert_eq!(parse(&text).err(), Some(problem), "{text}");
        }
    }

    #[test]
    fn a_refused_query_leaves_nothing_it_decoded() {
        let too_many = format!(
            "secret={SEED}{}",
            (0..40)
                .map(|index| format!("&a{index}=b"))
                .collect::<String>()
        );
        for (query, problem) in [
            (format!("secret={SEED}&issuer=%4"), CodeProblem::Malformed),
            (format!("secret={SEED}&%ZZ=x"), CodeProblem::Malformed),
            (too_many, CodeProblem::Malformed),
            (
                format!("secret={SEED}&Secret=x"),
                CodeProblem::RepeatedParameter,
            ),
        ] {
            let mut parameters = Vec::new();
            assert_eq!(
                read_query_parameters(&query, &mut parameters),
                Err(problem),
                "{query}"
            );
            assert!(!parameters.is_empty(), "{query}");
            assert!(
                parameters
                    .iter()
                    .all(|(name, value)| name.is_empty() && value.is_empty()),
                "{query}"
            );
        }
    }

    #[test]
    fn a_broken_escape_wipes_what_was_decoded() {
        for text in ["fake-secret%4", "fake-secret%G0", "fake%2Dsecret%"] {
            let mut decoded = Vec::with_capacity(text.len());
            assert_eq!(decode_escapes(text.as_bytes(), true, &mut decoded), None);
            assert!(decoded.is_empty(), "{text}");
            assert!(spare_capacity_is_zero(&mut decoded), "{text}");
            assert_eq!(percent_decode(text, true), None, "{text}");
        }
        assert_eq!(
            percent_decode("fake%2Dsecret+x", true).as_deref(),
            Some("fake-secret x")
        );
    }

    #[test]
    fn eighty_bit_secrets_are_accepted_and_marked_short() {
        // 16 Base32 characters are 80 bits.
        let entry = parsed("otpauth://totp/x?secret=GEZDGNBVGY3TQOJQ");
        assert_eq!(entry.key.bits(), 80);
        assert!(entry.key.is_short());
        assert!(!parsed(SEED).key.is_short());
    }

    #[test]
    fn uris_round_trip() {
        for text in [
            format!(
                "otpauth://totp/Example%20Co:alice%40example.com?secret={SEED}&issuer=Example%20Co&algorithm=SHA512&digits=7&period=45"
            ),
            format!(
                "otpauth://totp/a%2Fb%3Fc%26d:%C3%BCser%20%2B%20x?secret={SEED}&issuer=a%2Fb%3Fc%26d"
            ),
            format!("otpauth://totp/only-account?secret={SEED}"),
            SEED.to_string(),
            "steam://HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ".to_string(),
        ] {
            let entry = parsed(&text);
            let written = to_uri(&entry.issuer, &entry.account, &entry.parameters, &entry.key);
            let back = parsed(written.expose());
            assert_eq!(back.issuer, entry.issuer, "{text}");
            assert_eq!(back.account, entry.account, "{text}");
            assert_eq!(back.parameters, entry.parameters, "{text}");
            assert!(back.key.same_as(&entry.key), "{text}");
        }
    }

    #[test]
    fn hostile_text_never_panics() {
        let mut pieces = vec![
            "otpauth://".to_string(),
            "otpauth://totp".to_string(),
            "otpauth://totp/".to_string(),
            "otpauth://totp/?".to_string(),
            "otpauth://totp/?&&&=&=".to_string(),
            "otpauth://totp/%".to_string(),
            "otpauth://totp/%%%%?secret=%".to_string(),
            "otpauth://totp/x?secret=%FF%FE".to_string(),
            "otpauth://totp/x?=secret".to_string(),
            "otpauth://totp/:::?secret=:::".to_string(),
            "otpauth://totp/x#?secret=AAAA".to_string(),
            "🙂".repeat(100),
            "=".repeat(100),
        ];
        // Every prefix of a valid URI.
        let valid = format!("otpauth://totp/Ex:al?secret={SEED}&issuer=Ex&digits=8&period=60");
        for end in 0..valid.len() {
            pieces.push(valid[..end].to_string());
        }
        for text in pieces {
            let _ = parse(&text);
        }
    }
}
