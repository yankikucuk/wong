//! How a login is written into its Keychain item (ADR 0048, "The items").
//!
//! The service layer stores one generic-password item per login, in two
//! parts:
//!
//! - the **secret** (`kSecValueData`, encrypted by the Keychain) holds the
//!   password *together with* what it is bound to: origin, container, the
//!   two switches and the user name ([`encode_secret`]). This is the
//!   authority (security review M5);
//! - the **generic attribute** holds the same metadata plus the times, so
//!   the list can be shown without reading any secret ([`encode`]). Other
//!   programs of the user may be able to change an attribute without a
//!   prompt, so it is never trusted on its own: before a fill or a reveal,
//!   [`binding_matches`] compares it with the secret, and a mismatch makes
//!   the item damaged (never filled).
//!
//! Reading is strict. Anything that is not exactly what wong writes
//! (another version, a missing part, an origin that is not https, an
//! oversized blob) is unreadable: wong lists it as such and never fills,
//! rewrites or deletes it on its own.
//!
//! Format 1 (the first phase-1 build) kept the bare password as the secret.
//! Its items are read as [`SecretFormat::Legacy`] and rewritten in format 2
//! by the store the first time their password is read.

use serde::{Deserialize, Serialize};

use super::login::{LoginId, LoginMetadata};
use super::origin::Origin;
use super::secret::{Secret, wipe, wipe_string};

/// The format this build writes.
pub const FORMAT_VERSION: u32 = 2;

/// The format of the first phase-1 build: a bare password as the secret.
pub const LEGACY_VERSION: u32 = 1;

/// The largest secret wong reads: the password limit plus the binding.
pub const SECRET_LIMIT: usize = 8 * 1024;

/// The largest generic attribute wong reads; its own are a few hundred
/// bytes.
pub const METADATA_LIMIT: usize = 4 * 1024;

/// The longest user name kept.
pub const USERNAME_LIMIT: usize = 512;

/// The item's description, shown in Keychain Access as its kind.
pub const ITEM_DESCRIPTION: &str = "wong web login";

/// The metadata as stored, field for field.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredMetadata {
    v: u32,
    scheme: String,
    host: String,
    port: u16,
    username: String,
    container: String,
    all_containers: bool,
    subdomains: bool,
    created: i64,
    last_used: Option<i64>,
}

/// Why an item could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordProblem {
    /// The account is not an id wong makes.
    BadId,
    /// The generic attribute is missing or too large.
    BadSize,
    /// It is not the JSON wong writes.
    Malformed,
    /// Written by a newer (or unknown) format.
    UnknownVersion,
    /// The origin is not well formed or not https.
    BadOrigin,
}

/// How an item's secret is written, which its generic attribute's version
/// says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretFormat {
    /// Format 1: the bare password, bound to nothing.
    Legacy,
    /// Format 2: the password with its binding ([`encode_secret`]).
    Bound,
}

/// A login read from an item's attributes, and how its secret is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredLogin {
    pub metadata: LoginMetadata,
    pub format: SecretFormat,
}

/// What a password is bound to inside the secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub origin: Origin,
    pub container: String,
    pub all_containers: bool,
    pub subdomains: bool,
    pub username: String,
}

impl Binding {
    /// The binding `login` must have.
    pub fn of(login: &LoginMetadata) -> Binding {
        Binding {
            origin: login.origin.clone(),
            container: login.container.to_ascii_lowercase(),
            all_containers: login.all_containers,
            subdomains: login.subdomains,
            username: login.username.clone(),
        }
    }
}

/// A secret read back: the password and what it is bound to.
#[derive(Debug)]
pub struct SecretRecord {
    pub binding: Binding,
    pub password: Secret,
}

/// The secret as written. Borrowed for writing, so the password is not
/// copied into another `String` on the way out.
#[derive(Serialize)]
struct SecretOut<'a> {
    version: u32,
    origin: &'a str,
    container: &'a str,
    all_containers: bool,
    subdomains: bool,
    username: &'a str,
    password: &'a str,
}

/// The secret as read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SecretIn {
    version: u32,
    origin: String,
    container: String,
    all_containers: bool,
    subdomains: bool,
    username: String,
    password: String,
}

/// The secret for `login` with `password`:
/// `{version, origin, container, all_containers, subdomains, username,
/// password}`. The caller wipes the bytes once the Keychain has them.
pub fn encode_secret(login: &LoginMetadata, password: &Secret) -> Vec<u8> {
    let origin = login.origin.serialized();
    let container = login.container.to_ascii_lowercase();
    let out = SecretOut {
        version: FORMAT_VERSION,
        origin: &origin,
        container: &container,
        all_containers: login.all_containers,
        subdomains: login.subdomains,
        username: &login.username,
        password: password.expose(),
    };
    // Serialising plain strings, numbers and booleans cannot fail.
    serde_json::to_vec(&out).unwrap_or_default()
}

/// The record in a format-2 secret. `bytes` is wiped afterwards.
pub fn decode_secret(mut bytes: Vec<u8>) -> Result<SecretRecord, RecordProblem> {
    let parsed = if bytes.len() <= SECRET_LIMIT {
        serde_json::from_slice::<SecretIn>(&bytes).map_err(|_| RecordProblem::Malformed)
    } else {
        Err(RecordProblem::BadSize)
    };
    wipe(&mut bytes);
    let mut stored = parsed?;
    let record = read_secret(&stored);
    wipe_string(&mut stored.password);
    record
}

fn read_secret(stored: &SecretIn) -> Result<SecretRecord, RecordProblem> {
    if stored.version != FORMAT_VERSION {
        return Err(RecordProblem::UnknownVersion);
    }
    let origin = Origin::parse(&stored.origin)
        .filter(Origin::is_https)
        .ok_or(RecordProblem::BadOrigin)?;
    Ok(SecretRecord {
        binding: Binding {
            origin,
            container: stored.container.to_ascii_lowercase(),
            all_containers: stored.all_containers,
            subdomains: stored.subdomains,
            username: stored.username.clone(),
        },
        password: Secret::new(stored.password.clone()),
    })
}

/// Whether the listed `login` (from the attributes) says exactly what its
/// secret says. Anything else means the attributes were changed outside
/// wong: the item must not be filled or shown.
pub fn binding_matches(login: &LoginMetadata, record: &SecretRecord) -> bool {
    Binding::of(login) == record.binding
}

/// The generic attribute for `login`.
pub fn encode(login: &LoginMetadata) -> Vec<u8> {
    let stored = StoredMetadata {
        v: FORMAT_VERSION,
        scheme: login.origin.scheme().to_string(),
        host: login.origin.host().to_string(),
        port: login.origin.port(),
        username: login.username.clone(),
        container: login.container.clone(),
        all_containers: login.all_containers,
        subdomains: login.subdomains,
        created: login.created,
        last_used: login.last_used,
    };
    // Serialising plain strings, numbers and booleans cannot fail.
    serde_json::to_vec(&stored).unwrap_or_default()
}

/// The login an item lists: `account` is its account attribute and
/// `generic` its generic attribute. Format 1 and 2 attributes have the
/// same fields; the version says how the secret is written.
pub fn decode(account: &str, generic: Option<&[u8]>) -> Result<StoredLogin, RecordProblem> {
    let id = LoginId::parse(account).ok_or(RecordProblem::BadId)?;
    let generic = generic
        .filter(|bytes| !bytes.is_empty() && bytes.len() <= METADATA_LIMIT)
        .ok_or(RecordProblem::BadSize)?;
    let version: serde_json::Value =
        serde_json::from_slice(generic).map_err(|_| RecordProblem::Malformed)?;
    let format = match version.get("v").and_then(serde_json::Value::as_u64) {
        Some(number) if number == u64::from(FORMAT_VERSION) => SecretFormat::Bound,
        Some(number) if number == u64::from(LEGACY_VERSION) => SecretFormat::Legacy,
        _ => return Err(RecordProblem::UnknownVersion),
    };
    let stored: StoredMetadata =
        serde_json::from_value(version).map_err(|_| RecordProblem::Malformed)?;
    let origin = Origin::from_parts(&stored.scheme, &stored.host, Some(stored.port))
        .filter(Origin::is_https)
        .ok_or(RecordProblem::BadOrigin)?;
    // Only exactly what wong would have written: a host that changes when
    // normalised was not written by wong.
    if origin.host() != stored.host || stored.username.len() > USERNAME_LIMIT {
        return Err(RecordProblem::Malformed);
    }
    let metadata = LoginMetadata {
        id,
        origin,
        username: stored.username,
        container: stored.container.to_ascii_lowercase(),
        all_containers: stored.all_containers,
        subdomains: stored.subdomains,
        created: stored.created,
        last_used: stored.last_used,
    };
    Ok(StoredLogin { metadata, format })
}

/// The item's label, which Keychain Access lists: `wong: example.com`.
pub fn label(login: &LoginMetadata) -> String {
    format!("wong: {}", login.origin.display_host())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> LoginMetadata {
        let mut login = LoginMetadata::new(
            LoginId::from_random_bytes([0x5a; 16]),
            Origin::parse("https://accounts.example.com:8443").unwrap(),
            "alice@example.com",
            "0f0e0d0c-aaaa-bbbb-cccc-000000000001",
            1_795_046_400,
        );
        login.subdomains = true;
        login.last_used = Some(1_795_050_000);
        login
    }

    #[test]
    fn metadata_round_trips() {
        let login = login();
        let encoded = encode(&login);
        assert_eq!(
            decode(login.id.as_str(), Some(&encoded)),
            Ok(StoredLogin {
                metadata: login,
                format: SecretFormat::Bound
            })
        );
    }

    #[test]
    fn the_encoding_is_the_documented_json() {
        let encoded = String::from_utf8(encode(&login())).unwrap();
        assert_eq!(
            encoded,
            "{\"v\":2,\"scheme\":\"https\",\"host\":\"accounts.example.com\",\"port\":8443,\
             \"username\":\"alice@example.com\",\"container\":\"0f0e0d0c-aaaa-bbbb-cccc-000000000001\",\
             \"all_containers\":false,\"subdomains\":true,\"created\":1795046400,\"last_used\":1795050000}"
        );
    }

    #[test]
    fn the_password_is_never_part_of_the_metadata() {
        let encoded = String::from_utf8(encode(&login())).unwrap();
        assert!(!encoded.contains("password"));
    }

    #[test]
    fn foreign_or_damaged_items_are_unreadable() {
        let login = login();
        let good = String::from_utf8(encode(&login)).unwrap();
        let id = login.id.as_str();
        assert_eq!(
            decode("not-an-id", Some(good.as_bytes())),
            Err(RecordProblem::BadId)
        );
        assert_eq!(decode(id, None), Err(RecordProblem::BadSize));
        assert_eq!(decode(id, Some(b"")), Err(RecordProblem::BadSize));
        assert_eq!(
            decode(id, Some(&vec![b' '; METADATA_LIMIT + 1])),
            Err(RecordProblem::BadSize)
        );
        assert_eq!(
            decode(id, Some(b"{not json")),
            Err(RecordProblem::Malformed)
        );
        let newer = good.replace("\"v\":2", "\"v\":3");
        assert_eq!(
            decode(id, Some(newer.as_bytes())),
            Err(RecordProblem::UnknownVersion)
        );
        let extra = good.replace("\"v\":2,", "\"v\":2,\"extra\":true,");
        assert_eq!(
            decode(id, Some(extra.as_bytes())),
            Err(RecordProblem::Malformed)
        );
        let plain = good.replace("\"https\"", "\"http\"");
        assert_eq!(
            decode(id, Some(plain.as_bytes())),
            Err(RecordProblem::BadOrigin)
        );
        let shouting = good.replace("accounts.example.com", "Accounts.Example.com");
        assert_eq!(
            decode(id, Some(shouting.as_bytes())),
            Err(RecordProblem::Malformed)
        );
        let missing = good.replace(",\"subdomains\":true", "");
        assert_eq!(
            decode(id, Some(missing.as_bytes())),
            Err(RecordProblem::Malformed)
        );
    }

    #[test]
    fn format_1_items_are_read_as_legacy() {
        let login = login();
        let legacy = String::from_utf8(encode(&login))
            .unwrap()
            .replace("\"v\":2", "\"v\":1");
        let read = decode(login.id.as_str(), Some(legacy.as_bytes())).unwrap();
        assert_eq!(read.format, SecretFormat::Legacy);
        assert_eq!(read.metadata, login);
    }

    #[test]
    fn the_secret_binds_the_password_to_its_login() {
        let login = login();
        let bytes = encode_secret(&login, &Secret::new("fake-pass".to_string()));
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(
            text,
            "{\"version\":2,\"origin\":\"https://accounts.example.com:8443\",\
             \"container\":\"0f0e0d0c-aaaa-bbbb-cccc-000000000001\",\"all_containers\":false,\
             \"subdomains\":true,\"username\":\"alice@example.com\",\"password\":\"fake-pass\"}"
        );
        let record = decode_secret(bytes).unwrap();
        assert_eq!(record.password.expose(), "fake-pass");
        assert!(binding_matches(&login, &record));
    }

    #[test]
    fn changed_attributes_no_longer_match_the_secret() {
        let login = login();
        let record =
            decode_secret(encode_secret(&login, &Secret::new("fake".to_string()))).unwrap();
        let mut moved = login.clone();
        moved.origin = Origin::parse("https://evil.example").unwrap();
        let mut other_container = login.clone();
        other_container.container = "another".to_string();
        let mut everywhere = login.clone();
        everywhere.all_containers = true;
        let mut wider = login.clone();
        wider.subdomains = false;
        let mut renamed = login.clone();
        renamed.username = "mallory".to_string();
        for changed in [moved, other_container, everywhere, wider, renamed] {
            assert!(!binding_matches(&changed, &record), "{changed:?}");
        }
        let mut used = login.clone();
        used.last_used = Some(9);
        assert!(binding_matches(&used, &record), "times are not bound");
    }

    #[test]
    fn damaged_secrets_are_refused() {
        assert_eq!(
            decode_secret(b"fake-bare-password".to_vec()).err(),
            Some(RecordProblem::Malformed)
        );
        assert_eq!(
            decode_secret(vec![b' '; SECRET_LIMIT + 1]).err(),
            Some(RecordProblem::BadSize)
        );
        let login = login();
        let good =
            String::from_utf8(encode_secret(&login, &Secret::new("fake".to_string()))).unwrap();
        let newer = good.replace("\"version\":2", "\"version\":3");
        assert_eq!(
            decode_secret(newer.into_bytes()).err(),
            Some(RecordProblem::UnknownVersion)
        );
        let plain = good.replace("https://", "http://");
        assert_eq!(
            decode_secret(plain.into_bytes()).err(),
            Some(RecordProblem::BadOrigin)
        );
    }

    #[test]
    fn the_label_names_the_site_only() {
        assert_eq!(label(&login()), "wong: accounts.example.com:8443");
    }
}
