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
//! Its items are read as [`SecretFormat::Legacy`] and rewritten in the
//! current format by the store the first time their password is read.
//! Format 2 (phase 1) had no auto-fill switch; format 3 (phase 2) adds
//! `auto_fill` to both parts. A format-2 item reads as "auto-fill off" in
//! both parts, so it still matches its secret, and is written in format 3
//! the next time wong changes it.

use serde::{Deserialize, Serialize};

use super::login::{LoginId, LoginMetadata};
use super::origin::Origin;
use super::page_messages::USERNAME_LIMIT;
use super::secret::{Secret, wipe, wipe_string};

/// The format this build writes.
pub const FORMAT_VERSION: u32 = 3;

/// The format of phase 1: bound, without the auto-fill switch.
pub const PHASE_ONE_VERSION: u32 = 2;

/// The format of the first phase-1 build: a bare password as the secret.
pub const LEGACY_VERSION: u32 = 1;

/// The largest secret wong reads: the password limit plus the binding.
pub const SECRET_LIMIT: usize = 8 * 1024;

/// The largest generic attribute wong reads; its own are a few hundred
/// bytes.
pub const METADATA_LIMIT: usize = 4 * 1024;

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
    /// Present from format 3 on, absent before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    auto_fill: Option<bool>,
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

/// The auto-fill switch as format `version` stores it: required from
/// format 3 on, absent before (and then off). Anything else is not what
/// wong writes.
fn auto_fill_for_version(version: u32, stored: Option<bool>) -> Result<bool, RecordProblem> {
    match (version >= FORMAT_VERSION, stored) {
        (true, Some(auto_fill)) => Ok(auto_fill),
        (false, None) => Ok(false),
        _ => Err(RecordProblem::Malformed),
    }
}

/// How an item's secret is written, which its generic attribute's version
/// says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretFormat {
    /// Format 1: the bare password, bound to nothing.
    Legacy,
    /// Format 2 or 3: the password with its binding ([`encode_secret`]).
    Bound,
}

/// A login read from an item's attributes, and how its secret is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredLogin {
    /// What the generic attribute says, not yet checked against the secret.
    pub metadata: LoginMetadata,
    /// How the secret is written, from the attribute's version.
    pub format: SecretFormat,
}

/// What a password is bound to inside the secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    /// The https origin the password may be filled on.
    pub origin: Origin,
    /// The container, in lower case; empty for the shared store.
    pub container: String,
    /// Offered in every container and private window.
    pub all_containers: bool,
    /// Also offered on hosts under the saved one.
    pub subdomains: bool,
    /// Filled without a click; off for format 2.
    pub auto_fill: bool,
    /// The user name the password belongs to.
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
            auto_fill: login.auto_fill,
            username: login.username.clone(),
        }
    }
}

/// A secret read back: the password and what it is bound to.
#[derive(Debug)]
pub struct SecretRecord {
    /// What the password is bound to, compared with the attributes by [`binding_matches`].
    pub binding: Binding,
    /// The password itself.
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
    auto_fill: bool,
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
    /// Present from format 3 on, absent in format 2.
    #[serde(default)]
    auto_fill: Option<bool>,
    username: String,
    password: String,
}

/// The secret for `login` with `password`:
/// `{version, origin, container, all_containers, subdomains, auto_fill,
/// username, password}`. The caller wipes the bytes once the Keychain has them.
pub fn encode_secret(login: &LoginMetadata, password: &Secret) -> Vec<u8> {
    let origin = login.origin.serialized();
    let container = login.container.to_ascii_lowercase();
    let out = SecretOut {
        version: FORMAT_VERSION,
        origin: &origin,
        container: &container,
        all_containers: login.all_containers,
        subdomains: login.subdomains,
        auto_fill: login.auto_fill,
        username: &login.username,
        password: password.expose(),
    };
    // Serialising plain strings, numbers and booleans cannot fail.
    serde_json::to_vec(&out).unwrap_or_default()
}

/// The record in a format-2 or format-3 secret. `bytes` is wiped afterwards.
pub fn decode_secret(mut bytes: Vec<u8>) -> Result<SecretRecord, RecordProblem> {
    let parsed = if bytes.len() <= SECRET_LIMIT {
        serde_json::from_slice::<SecretIn>(&bytes).map_err(|_| RecordProblem::Malformed)
    } else {
        Err(RecordProblem::BadSize)
    };
    wipe(&mut bytes);
    let mut stored = parsed?;
    let record = read_secret(&mut stored);
    // Wipes the password when `read_secret` refused it before taking it.
    wipe_string(&mut stored.password);
    record
}

/// The record in `stored`; the password is moved into the [`Secret`], not
/// copied, so no second plain copy is left behind.
fn read_secret(stored: &mut SecretIn) -> Result<SecretRecord, RecordProblem> {
    if stored.version != FORMAT_VERSION && stored.version != PHASE_ONE_VERSION {
        return Err(RecordProblem::UnknownVersion);
    }
    let auto_fill = auto_fill_for_version(stored.version, stored.auto_fill)?;
    let origin = Origin::parse(&stored.origin)
        .filter(Origin::is_https)
        .ok_or(RecordProblem::BadOrigin)?;
    Ok(SecretRecord {
        binding: Binding {
            origin,
            container: stored.container.to_ascii_lowercase(),
            all_containers: stored.all_containers,
            subdomains: stored.subdomains,
            auto_fill,
            username: stored.username.clone(),
        },
        password: Secret::new(std::mem::take(&mut stored.password)),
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
        auto_fill: Some(login.auto_fill),
        created: login.created,
        last_used: login.last_used,
    };
    // Serialising plain strings, numbers and booleans cannot fail.
    serde_json::to_vec(&stored).unwrap_or_default()
}

/// The login an item lists: `account` is its account attribute and
/// `generic` its generic attribute. Formats 1 and 2 have the same fields,
/// format 3 adds `auto_fill`; the version says how the secret is written.
pub fn decode(account: &str, generic: Option<&[u8]>) -> Result<StoredLogin, RecordProblem> {
    let id = LoginId::parse(account).ok_or(RecordProblem::BadId)?;
    let generic = generic
        .filter(|bytes| !bytes.is_empty() && bytes.len() <= METADATA_LIMIT)
        .ok_or(RecordProblem::BadSize)?;
    let version: serde_json::Value =
        serde_json::from_slice(generic).map_err(|_| RecordProblem::Malformed)?;
    let number = version
        .get("v")
        .and_then(serde_json::Value::as_u64)
        .and_then(|number| u32::try_from(number).ok())
        .ok_or(RecordProblem::UnknownVersion)?;
    let format = match number {
        FORMAT_VERSION | PHASE_ONE_VERSION => SecretFormat::Bound,
        LEGACY_VERSION => SecretFormat::Legacy,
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
    let auto_fill = auto_fill_for_version(number, stored.auto_fill)?;
    let metadata = LoginMetadata {
        id,
        origin,
        username: stored.username,
        container: stored.container.to_ascii_lowercase(),
        all_containers: stored.all_containers,
        subdomains: stored.subdomains,
        auto_fill,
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
            "{\"v\":3,\"scheme\":\"https\",\"host\":\"accounts.example.com\",\"port\":8443,\
             \"username\":\"alice@example.com\",\"container\":\"0f0e0d0c-aaaa-bbbb-cccc-000000000001\",\
             \"all_containers\":false,\"subdomains\":true,\"auto_fill\":false,\
             \"created\":1795046400,\"last_used\":1795050000}"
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
        let newer = good.replace("\"v\":3", "\"v\":4");
        assert_eq!(
            decode(id, Some(newer.as_bytes())),
            Err(RecordProblem::UnknownVersion)
        );
        let extra = good.replace("\"v\":3,", "\"v\":3,\"extra\":true,");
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
        let no_switch = good.replace(",\"auto_fill\":false", "");
        assert_eq!(
            decode(id, Some(no_switch.as_bytes())),
            Err(RecordProblem::Malformed),
            "format 3 must say whether it auto-fills"
        );
        let early_switch = good.replace("\"v\":3", "\"v\":2");
        assert_eq!(
            decode(id, Some(early_switch.as_bytes())),
            Err(RecordProblem::Malformed),
            "format 2 never had the switch"
        );
    }

    /// The attributes as an older format wrote them: no auto-fill switch.
    fn older_metadata(login: &LoginMetadata, version: u32) -> String {
        String::from_utf8(encode(login))
            .unwrap()
            .replace("\"v\":3", &format!("\"v\":{version}"))
            .replace(",\"auto_fill\":false", "")
    }

    #[test]
    fn format_1_items_are_read_as_legacy() {
        let login = login();
        let legacy = older_metadata(&login, 1);
        let read = decode(login.id.as_str(), Some(legacy.as_bytes())).unwrap();
        assert_eq!(read.format, SecretFormat::Legacy);
        assert_eq!(read.metadata, login);
    }

    #[test]
    fn phase_one_items_read_with_auto_fill_off() {
        let login = login();
        let attributes = older_metadata(&login, 2);
        let read = decode(login.id.as_str(), Some(attributes.as_bytes())).unwrap();
        assert_eq!(read.format, SecretFormat::Bound);
        assert!(!read.metadata.auto_fill);
        let secret = String::from_utf8(encode_secret(&login, &Secret::new("fake".to_string())))
            .unwrap()
            .replace("\"version\":3", "\"version\":2")
            .replace(",\"auto_fill\":false", "");
        let record = decode_secret(secret.into_bytes()).unwrap();
        assert!(!record.binding.auto_fill);
        assert!(binding_matches(&read.metadata, &record));
    }

    #[test]
    fn the_secret_binds_the_password_to_its_login() {
        let login = login();
        let bytes = encode_secret(&login, &Secret::new("fake-pass".to_string()));
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(
            text,
            "{\"version\":3,\"origin\":\"https://accounts.example.com:8443\",\
             \"container\":\"0f0e0d0c-aaaa-bbbb-cccc-000000000001\",\"all_containers\":false,\
             \"subdomains\":true,\"auto_fill\":false,\"username\":\"alice@example.com\",\
             \"password\":\"fake-pass\"}"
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
        let mut filling_by_itself = login.clone();
        filling_by_itself.auto_fill = true;
        for changed in [
            moved,
            other_container,
            everywhere,
            wider,
            renamed,
            filling_by_itself,
        ] {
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
        let newer = good.replace("\"version\":3", "\"version\":4");
        assert_eq!(
            decode_secret(newer.into_bytes()).err(),
            Some(RecordProblem::UnknownVersion)
        );
        let plain = good.replace("https://", "http://");
        assert_eq!(
            decode_secret(plain.into_bytes()).err(),
            Some(RecordProblem::BadOrigin)
        );
        let no_switch = good.replace(",\"auto_fill\":false", "");
        assert_eq!(
            decode_secret(no_switch.into_bytes()).err(),
            Some(RecordProblem::Malformed)
        );
    }

    #[test]
    fn the_label_names_the_site_only() {
        assert_eq!(label(&login()), "wong: accounts.example.com:8443");
    }
}
