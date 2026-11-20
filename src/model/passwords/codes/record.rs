//! How a code is written into its Keychain item, and the check every read
//! makes (decision 82, 3B; ADR 0049, "Storage").
//!
//! One generic-password item per code, in the same Keychain service as the
//! logins (so a debug build's `….dev.<executable>` service covers codes
//! too), with the account `code.<login id>`: one code per login, found
//! without listing anything else. Like a login's item it has two parts:
//!
//! - the **secret** (`kSecValueData`, encrypted by the Keychain) is the
//!   authority: `{version, login_id, origin, container, issuer, label,
//!   algorithm, digits, period, kind, secret}` ([`encode_secret`]);
//! - the **generic attribute** repeats what Settings lists without
//!   reading any secret: `{v, login_id, issuer, label, algorithm, digits,
//!   period, kind, created}` ([`encode_metadata`]).
//!
//! Attributes may be changed by another program of the user without a
//! prompt, so before a code is filled, copied or exported, [`binding_holds`]
//! compares the secret with the item's attributes *and* with the login it
//! belongs to (its id, origin and container, as listed). Any difference
//! makes the item damaged: never used. The store also checks the login's
//! own binding first (`LoginStore::verify_binding`), so a login whose
//! attributes were changed cannot lend its code to another site.
//!
//! `label` is the account name of the `otpauth` format (`alice@example.com`),
//! called `account` in the code; the record keeps the format's word.

use serde::{Deserialize, Serialize};

use super::{Algorithm, CodeKey, CodeKind, CodeParameters, base32};
use crate::model::passwords::keychain_record::RecordProblem;
use crate::model::passwords::login::{LoginId, LoginMetadata};
use crate::model::passwords::origin::Origin;
use crate::model::passwords::secret::{wipe, wipe_string};

/// The format this build writes.
pub const FORMAT_VERSION: u32 = 1;

/// What a code item's account starts with; the login's id follows.
pub const ACCOUNT_PREFIX: &str = "code.";

/// The item's description, shown in Keychain Access as its kind.
pub const ITEM_DESCRIPTION: &str = "wong verification code";

/// The largest secret wong reads; anything longer is damaged.
pub const SECRET_LIMIT: usize = 4 * 1024;
/// The largest generic attribute wong reads; anything longer is damaged.
pub const METADATA_LIMIT: usize = 2 * 1024;

/// A saved code without its key: what Settings lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeMetadata {
    /// The login it belongs to.
    pub login: LoginId,
    pub issuer: String,
    pub account: String,
    pub parameters: CodeParameters,
    /// When it was added, in seconds since 1970.
    pub created: i64,
}

/// The account of the code item of `login`.
pub fn account_for(login: &LoginId) -> String {
    format!("{ACCOUNT_PREFIX}{}", login.as_str())
}

/// Whether an item's account is a code's (and so not a login's).
pub fn is_code_account(account: &str) -> bool {
    account.starts_with(ACCOUNT_PREFIX)
}

/// The login a code item's account names.
pub fn login_of_account(account: &str) -> Option<LoginId> {
    LoginId::parse(account.strip_prefix(ACCOUNT_PREFIX)?)
}

/// The logins named by `codes` that are not among `logins`: code items
/// left without their login (deleted by an older build, or by another
/// program). wong never removes them on its own; Settings lists them and
/// the user removes them (ADR 0049, "Orphan codes").
pub fn orphans(codes: &[CodeMetadata], logins: &[LoginMetadata]) -> Vec<LoginId> {
    let known: std::collections::HashSet<&LoginId> = logins.iter().map(|login| &login.id).collect();
    codes
        .iter()
        .filter(|code| !known.contains(&code.login))
        .map(|code| code.login.clone())
        .collect()
}

/// The item's label, which Keychain Access lists.
pub fn label(login: &LoginMetadata) -> String {
    format!("wong code: {}", login.origin.display_host())
}

/// The generic attribute as stored.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredMetadata {
    v: u32,
    login_id: String,
    issuer: String,
    label: String,
    algorithm: String,
    digits: u8,
    period: u32,
    kind: String,
    created: i64,
}

/// The parameters a record's fields name, when wong would have written
/// them.
fn parameters_of(kind: &str, algorithm: &str, digits: u8, period: u32) -> Option<CodeParameters> {
    let kind = CodeKind::from_name(kind)?;
    // Exactly the names wong writes, in its case.
    let algorithm = Algorithm::from_name(algorithm).filter(|found| found.name() == algorithm)?;
    CodeParameters::from_parts(kind, algorithm, digits, period)
}

/// The generic attribute for `code`.
pub fn encode_metadata(code: &CodeMetadata) -> Vec<u8> {
    let stored = StoredMetadata {
        v: FORMAT_VERSION,
        login_id: code.login.as_str().to_string(),
        issuer: code.issuer.clone(),
        label: code.account.clone(),
        algorithm: code.parameters.algorithm().name().to_string(),
        digits: code.parameters.digits(),
        period: code.parameters.period(),
        kind: code.parameters.kind().name().to_string(),
        created: code.created,
    };
    // Serialising plain strings and numbers cannot fail.
    serde_json::to_vec(&stored).unwrap_or_default()
}

/// The code an item lists: `account` is its account attribute and
/// `generic` its generic attribute. The login id inside must be the
/// account's.
pub fn decode_metadata(
    account: &str,
    generic: Option<&[u8]>,
) -> Result<CodeMetadata, RecordProblem> {
    let login = login_of_account(account).ok_or(RecordProblem::BadId)?;
    let generic = generic
        .filter(|bytes| !bytes.is_empty() && bytes.len() <= METADATA_LIMIT)
        .ok_or(RecordProblem::BadSize)?;
    let stored: StoredMetadata =
        serde_json::from_slice(generic).map_err(|_| RecordProblem::Malformed)?;
    if stored.v != FORMAT_VERSION {
        return Err(RecordProblem::UnknownVersion);
    }
    if stored.login_id != login.as_str() {
        return Err(RecordProblem::Malformed);
    }
    let parameters = parameters_of(
        &stored.kind,
        &stored.algorithm,
        stored.digits,
        stored.period,
    )
    .ok_or(RecordProblem::Malformed)?;
    let names_clean = [&stored.issuer, &stored.label]
        .iter()
        .all(|name| super::clean_name(name).as_deref() == Some(name.as_str()));
    if !names_clean {
        return Err(RecordProblem::Malformed);
    }
    Ok(CodeMetadata {
        login,
        issuer: stored.issuer,
        account: stored.label,
        parameters,
        created: stored.created,
    })
}

/// What a code's key is bound to inside its secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeBinding {
    pub login: LoginId,
    pub origin: Origin,
    pub container: String,
    pub issuer: String,
    pub account: String,
    pub parameters: CodeParameters,
}

impl CodeBinding {
    /// The binding `code` of `login` must have.
    pub fn of(code: &CodeMetadata, login: &LoginMetadata) -> CodeBinding {
        CodeBinding {
            login: login.id.clone(),
            origin: login.origin.clone(),
            container: login.container.to_ascii_lowercase(),
            issuer: code.issuer.clone(),
            account: code.account.clone(),
            parameters: code.parameters,
        }
    }
}

/// A secret read back: the key and what it is bound to.
#[derive(Debug)]
pub struct CodeSecretRecord {
    pub binding: CodeBinding,
    pub key: CodeKey,
}

/// The secret as written, borrowed so the key's text is made once.
#[derive(Serialize)]
struct SecretOut<'a> {
    version: u32,
    login_id: &'a str,
    origin: &'a str,
    container: &'a str,
    issuer: &'a str,
    label: &'a str,
    algorithm: &'a str,
    digits: u8,
    period: u32,
    kind: &'a str,
    secret: &'a str,
}

/// The secret as read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SecretIn {
    version: u32,
    login_id: String,
    origin: String,
    container: String,
    issuer: String,
    label: String,
    algorithm: String,
    digits: u8,
    period: u32,
    kind: String,
    secret: String,
}

/// The secret of `code`, which belongs to `login`, with `key`. The caller
/// wipes the bytes once the Keychain has them.
pub fn encode_secret(code: &CodeMetadata, login: &LoginMetadata, key: &CodeKey) -> Vec<u8> {
    let origin = login.origin.serialized();
    let container = login.container.to_ascii_lowercase();
    let mut secret = base32::encode(key.expose());
    let out = SecretOut {
        version: FORMAT_VERSION,
        login_id: login.id.as_str(),
        origin: &origin,
        container: &container,
        issuer: &code.issuer,
        label: &code.account,
        algorithm: code.parameters.algorithm().name(),
        digits: code.parameters.digits(),
        period: code.parameters.period(),
        kind: code.parameters.kind().name(),
        secret: &secret,
    };
    // Serialising plain strings and numbers cannot fail.
    let bytes = serde_json::to_vec(&out).unwrap_or_default();
    wipe_string(&mut secret);
    bytes
}

/// The record in a secret. `bytes` are wiped afterwards.
pub fn decode_secret(mut bytes: Vec<u8>) -> Result<CodeSecretRecord, RecordProblem> {
    let parsed = if bytes.len() <= SECRET_LIMIT {
        serde_json::from_slice::<SecretIn>(&bytes).map_err(|_| RecordProblem::Malformed)
    } else {
        Err(RecordProblem::BadSize)
    };
    wipe(&mut bytes);
    let mut stored = parsed?;
    let record = read_secret(&stored);
    wipe_string(&mut stored.secret);
    record
}

/// The record a parsed secret holds, when every field is one wong would
/// have written: its version, an id, an https origin, supported
/// parameters and a key of an allowed length. The caller wipes the
/// secret's text afterwards, whatever the answer.
fn read_secret(stored: &SecretIn) -> Result<CodeSecretRecord, RecordProblem> {
    if stored.version != FORMAT_VERSION {
        return Err(RecordProblem::UnknownVersion);
    }
    let login = LoginId::parse(&stored.login_id).ok_or(RecordProblem::BadId)?;
    let origin = Origin::parse(&stored.origin)
        .filter(Origin::is_https)
        .ok_or(RecordProblem::BadOrigin)?;
    let parameters = parameters_of(
        &stored.kind,
        &stored.algorithm,
        stored.digits,
        stored.period,
    )
    .ok_or(RecordProblem::Malformed)?;
    let key_bytes = base32::decode(&stored.secret).map_err(|_| RecordProblem::Malformed)?;
    let key = CodeKey::new(key_bytes).map_err(|_| RecordProblem::Malformed)?;
    Ok(CodeSecretRecord {
        binding: CodeBinding {
            login,
            origin,
            container: stored.container.to_ascii_lowercase(),
            issuer: stored.issuer.clone(),
            account: stored.label.clone(),
            parameters,
        },
        key,
    })
}

/// Whether the code item listed as `code` may be used for `login`: it
/// names that login, and its secret says exactly what its attributes and
/// the login's listed origin and container say. Anything else means an
/// attribute was changed outside wong.
pub fn binding_holds(
    code: &CodeMetadata,
    login: &LoginMetadata,
    record: &CodeSecretRecord,
) -> bool {
    code.login == login.id && record.binding == CodeBinding::of(code, login)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> LoginMetadata {
        LoginMetadata::new(
            LoginId::from_random_bytes([0x5a; 16]),
            Origin::parse("https://accounts.example.com:8443").unwrap(),
            "alice@example.com",
            "work",
            1_795_046_400,
        )
    }

    fn code(login: &LoginMetadata) -> CodeMetadata {
        CodeMetadata {
            login: login.id.clone(),
            issuer: "Example".to_string(),
            account: "alice@example.com".to_string(),
            parameters: CodeParameters::totp(Algorithm::Sha256, 8, 60).unwrap(),
            created: 1_795_046_500,
        }
    }

    fn key() -> CodeKey {
        CodeKey::new(b"12345678901234567890".to_vec()).unwrap()
    }

    #[test]
    fn codes_without_their_login_are_orphans() {
        let kept = login();
        let mut gone = login();
        gone.id = LoginId::from_random_bytes([0x77; 16]);
        let codes = [code(&kept), code(&gone)];
        assert_eq!(
            orphans(&codes, std::slice::from_ref(&kept)),
            [gone.id.clone()]
        );
        assert!(orphans(&codes, &[kept, gone]).is_empty());
    }

    #[test]
    fn accounts_name_the_login() {
        let login = login();
        let account = account_for(&login.id);
        assert!(is_code_account(&account));
        assert!(!is_code_account(login.id.as_str()));
        assert_eq!(login_of_account(&account), Some(login.id.clone()));
        assert_eq!(login_of_account(login.id.as_str()), None);
        assert_eq!(login_of_account("code.xyz"), None);
        // An older build reads a code item's account as no login id, so
        // it lists the item as unreadable and leaves it alone.
        assert_eq!(LoginId::parse(&account), None);
    }

    #[test]
    fn metadata_round_trips_and_binds_its_account() {
        let login = login();
        let code = code(&login);
        let encoded = encode_metadata(&code);
        let account = account_for(&login.id);
        assert_eq!(decode_metadata(&account, Some(&encoded)), Ok(code.clone()));
        let other = account_for(&LoginId::from_random_bytes([1; 16]));
        assert_eq!(
            decode_metadata(&other, Some(&encoded)),
            Err(RecordProblem::Malformed)
        );
        assert_eq!(decode_metadata(&account, None), Err(RecordProblem::BadSize));
        assert_eq!(
            decode_metadata(&account, Some(&vec![b' '; METADATA_LIMIT + 1])),
            Err(RecordProblem::BadSize)
        );
        for (from, to, problem) in [
            ("\"v\":1", "\"v\":2", RecordProblem::UnknownVersion),
            ("SHA256", "sha256", RecordProblem::Malformed),
            ("SHA256", "MD5", RecordProblem::Malformed),
            ("\"digits\":8", "\"digits\":9", RecordProblem::Malformed),
            (
                "\"kind\":\"totp\"",
                "\"kind\":\"hotp\"",
                RecordProblem::Malformed,
            ),
            (
                "\"kind\":\"totp\"",
                "\"kind\":\"steam\"",
                RecordProblem::Malformed,
            ),
            (
                "\"issuer\":\"Example\"",
                "\"issuer\":\"Ex\\u0001\"",
                RecordProblem::Malformed,
            ),
            (
                "\"created\"",
                "\"extra\":1,\"created\"",
                RecordProblem::Malformed,
            ),
        ] {
            let changed = String::from_utf8(encoded.clone())
                .unwrap()
                .replace(from, to);
            assert_eq!(
                decode_metadata(&account, Some(changed.as_bytes())),
                Err(problem),
                "{to}"
            );
        }
    }

    #[test]
    fn a_secret_round_trips_and_its_binding_holds() {
        let login = login();
        let code = code(&login);
        let bytes = encode_secret(&code, &login, &key());
        let text = String::from_utf8(bytes.clone()).unwrap();
        for field in [
            "\"version\":1",
            "\"login_id\":",
            "\"origin\":\"https://accounts.example.com:8443\"",
            "\"container\":\"work\"",
            "\"issuer\":\"Example\"",
            "\"label\":\"alice@example.com\"",
            "\"algorithm\":\"SHA256\"",
            "\"digits\":8",
            "\"period\":60",
            "\"kind\":\"totp\"",
            "\"secret\":\"GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ\"",
        ] {
            assert!(text.contains(field), "{field}");
        }
        let record = decode_secret(bytes).unwrap();
        assert!(record.key.same_as(&key()));
        assert!(binding_holds(&code, &login, &record));
    }

    /// Security review M5's rule, for codes: a change to any attribute,
    /// the code's or its login's, makes the item damaged.
    #[test]
    fn any_changed_attribute_breaks_the_binding() {
        let login = login();
        let code = code(&login);
        let record = decode_secret(encode_secret(&code, &login, &key())).unwrap();
        let mut moved_login = login.clone();
        moved_login.origin = Origin::parse("https://evil.example").unwrap();
        let mut other_container = login.clone();
        other_container.container = "home".to_string();
        let mut other_login = login.clone();
        other_login.id = LoginId::from_random_bytes([9; 16]);
        assert!(!binding_holds(&code, &moved_login, &record));
        assert!(!binding_holds(&code, &other_container, &record));
        assert!(!binding_holds(&code, &other_login, &record));
        let mut renamed = code.clone();
        renamed.issuer = "Evil".to_string();
        assert!(!binding_holds(&renamed, &login, &record));
        let mut retimed = code.clone();
        retimed.parameters = CodeParameters::totp(Algorithm::Sha256, 8, 30).unwrap();
        assert!(!binding_holds(&retimed, &login, &record));
        let mut relabelled = code.clone();
        relabelled.account = "mallory".to_string();
        assert!(!binding_holds(&relabelled, &login, &record));
        // The creation time is not bound, like a login's times.
        let mut later = code.clone();
        later.created += 10;
        assert!(binding_holds(&later, &login, &record));
    }

    #[test]
    fn broken_secrets_are_refused() {
        let login = login();
        let code = code(&login);
        let good = String::from_utf8(encode_secret(&code, &login, &key())).unwrap();
        for (from, to, problem) in [
            (
                "\"version\":1",
                "\"version\":7",
                RecordProblem::UnknownVersion,
            ),
            (
                "https://accounts",
                "http://accounts",
                RecordProblem::BadOrigin,
            ),
            (
                "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
                "GEZD!",
                RecordProblem::Malformed,
            ),
            (
                "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
                "GEZDGNBV",
                RecordProblem::Malformed,
            ),
            ("\"period\":60", "\"period\":0", RecordProblem::Malformed),
            (
                "\"kind\":\"totp\"",
                "\"kind\":\"totp\",\"more\":1",
                RecordProblem::Malformed,
            ),
        ] {
            let changed = good.replace(from, to);
            assert_eq!(
                decode_secret(changed.into_bytes()).err(),
                Some(problem),
                "{to}"
            );
        }
        assert_eq!(
            decode_secret(vec![b' '; SECRET_LIMIT + 1]).err(),
            Some(RecordProblem::BadSize)
        );
    }
}
