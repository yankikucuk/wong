//! How a login's metadata is written into its Keychain item (ADR 0048,
//! "The items").
//!
//! The service layer stores one generic-password item per login: the
//! password is the item's secret, the id its account, and everything else
//! is this module's JSON in the item's generic attribute. Reading is
//! strict. Anything that is not exactly what wong writes (another
//! version, a missing part, an origin that is not https, an oversized
//! blob) is unreadable: wong lists it as such and never fills, rewrites or
//! deletes it on its own.

use serde::{Deserialize, Serialize};

use super::login::{LoginId, LoginMetadata};
use super::origin::Origin;

/// The metadata format this build writes and reads.
pub const FORMAT_VERSION: u32 = 1;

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

/// The login an item holds: `account` is its account attribute and
/// `generic` its generic attribute.
pub fn decode(account: &str, generic: Option<&[u8]>) -> Result<LoginMetadata, RecordProblem> {
    let id = LoginId::parse(account).ok_or(RecordProblem::BadId)?;
    let generic = generic
        .filter(|bytes| !bytes.is_empty() && bytes.len() <= METADATA_LIMIT)
        .ok_or(RecordProblem::BadSize)?;
    let version: serde_json::Value =
        serde_json::from_slice(generic).map_err(|_| RecordProblem::Malformed)?;
    if version.get("v").and_then(serde_json::Value::as_u64) != Some(u64::from(FORMAT_VERSION)) {
        return Err(RecordProblem::UnknownVersion);
    }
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
    Ok(LoginMetadata {
        id,
        origin,
        username: stored.username,
        container: stored.container.to_ascii_lowercase(),
        all_containers: stored.all_containers,
        subdomains: stored.subdomains,
        created: stored.created,
        last_used: stored.last_used,
    })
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
        assert_eq!(decode(login.id.as_str(), Some(&encoded)), Ok(login));
    }

    #[test]
    fn the_encoding_is_the_documented_json() {
        let encoded = String::from_utf8(encode(&login())).unwrap();
        assert_eq!(
            encoded,
            "{\"v\":1,\"scheme\":\"https\",\"host\":\"accounts.example.com\",\"port\":8443,\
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
        let newer = good.replace("\"v\":1", "\"v\":2");
        assert_eq!(
            decode(id, Some(newer.as_bytes())),
            Err(RecordProblem::UnknownVersion)
        );
        let extra = good.replace("\"v\":1,", "\"v\":1,\"extra\":true,");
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
    fn the_label_names_the_site_only() {
        assert_eq!(label(&login()), "wong: accounts.example.com:8443");
    }
}
