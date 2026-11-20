//! Bitwarden's unencrypted exports, JSON and CSV (project decision 80,
//! 8A; ADR 0048, "Import from Bitwarden").
//!
//! Both formats come down to the same list of [`ImportedLogin`]s: one per
//! https address of each login item. Everything else is counted, not
//! guessed at: secure notes, cards, identities and keys are not logins;
//! a login without an https address (an app, plain http, a regular
//! expression, "never") cannot be filled by wong's rules; a login without
//! a password has nothing to import. Encrypted exports are recognised and
//! refused, since wong does not hold the key to them.

use serde::Deserialize;

use super::{ImportError, ParsedImport};
use crate::model::passwords::secret::wipe_string;

/// Bitwarden's item type for logins (`CipherType.Login`).
const LOGIN_TYPE: u64 = 1;
/// URI match kinds that cannot become an exact origin: regular expression
/// and "never" (`UriMatchStrategy.RegularExpression`, `.Never`).
const UNUSABLE_MATCHES: [u64; 2] = [4, 5];

// The parts of the export wong reads. Every field is an `Option`, which
// serde leaves `None` when the field is missing: an export from another
// version of Bitwarden still reads, and what it lacks is decided below.

/// The whole export file.
#[derive(Deserialize)]
struct Export {
    encrypted: Option<bool>,
    #[serde(rename = "passwordProtected")]
    password_protected: Option<bool>,
    items: Option<Vec<Item>>,
    /// Present (as cipher text) in password-protected exports.
    data: Option<serde_json::Value>,
}

/// One item of the vault: a login, or a note, card, identity or key.
#[derive(Deserialize)]
struct Item {
    #[serde(rename = "type")]
    kind: Option<u64>,
    login: Option<LoginPart>,
}

/// The login part of a login item.
#[derive(Deserialize)]
struct LoginPart {
    username: Option<String>,
    password: Option<String>,
    uris: Option<Vec<UriPart>>,
    /// The verification code: an `otpauth` or `steam` URI or a bare
    /// Base32 secret (ADR 0049).
    totp: Option<String>,
}

/// One address of a login, with how Bitwarden matches it.
#[derive(Deserialize)]
struct UriPart {
    uri: Option<String>,
    #[serde(rename = "match")]
    match_kind: Option<u64>,
}

/// The logins of a Bitwarden JSON export. `text` is wiped afterwards.
pub fn parse_json(mut text: String) -> Result<ParsedImport, ImportError> {
    let parsed = serde_json::from_str::<Export>(text.trim_start_matches('\u{feff}'));
    wipe_string(&mut text);
    let export = parsed.map_err(|_| ImportError::UnknownFormat)?;
    if export.encrypted == Some(true)
        || export.password_protected == Some(true)
        || (export.items.is_none() && export.data.is_some())
    {
        return Err(ImportError::Encrypted);
    }
    let items = export.items.ok_or(ImportError::UnknownFormat)?;
    if items.len() > super::ENTRY_LIMIT {
        return Err(ImportError::TooManyEntries);
    }
    let mut result = ParsedImport::default();
    for item in items {
        add_json_item(item, &mut result);
    }
    Ok(result)
}

/// Adds `item` to `result`: its logins when it is a login item, counted
/// as not a login otherwise. The code's text is wiped once it is read.
fn add_json_item(item: Item, result: &mut ParsedImport) {
    let Some(mut login) = item.login.filter(|_| item.kind == Some(LOGIN_TYPE)) else {
        result.skipped.not_login += 1;
        return;
    };
    let addresses: Vec<String> = login
        .uris
        .take()
        .unwrap_or_default()
        .into_iter()
        .filter(|uri| {
            uri.match_kind
                .is_none_or(|kind| !UNUSABLE_MATCHES.contains(&kind))
        })
        .filter_map(|uri| uri.uri)
        .collect();
    let username = login.username.take().unwrap_or_default();
    let password = login.password.take().unwrap_or_default();
    let mut totp = login.totp.take().unwrap_or_default();
    result.add_login(&addresses, &username, password, &totp);
    wipe_string(&mut totp);
}

/// The logins of a Bitwarden CSV export (and only of one). `text` is
/// wiped afterwards. The columns are read by `import::csv_exports`,
/// which knows the other browsers' exports too. The interface uses that
/// module directly; this one is for the tests of the Bitwarden format.
#[cfg(test)]
pub fn parse_csv(text: String) -> Result<ParsedImport, ImportError> {
    match super::csv_exports::parse(text)? {
        (super::csv_exports::CsvFormat::Bitwarden, parsed) => Ok(parsed),
        _ => Err(ImportError::UnknownFormat),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::passwords::import::address_origin;
    use crate::model::passwords::import::csv::CsvError;
    use crate::model::passwords::origin::Origin;
    use crate::model::passwords::page_messages::USERNAME_LIMIT;

    fn origin(address: &str) -> Origin {
        Origin::parse(address).unwrap()
    }

    const JSON_EXPORT: &str = r#"{
      "encrypted": false,
      "folders": [{"id": "f1", "name": "Work"}],
      "items": [
        {"id": "1", "type": 1, "name": "Example", "favorite": false,
         "login": {"username": "alice", "password": "fake-pass-1", "totp": null,
                   "uris": [{"match": null, "uri": "https://example.com/login"},
                            {"match": 0, "uri": "accounts.example.com"},
                            {"match": 4, "uri": "^https://.*\\.example\\.com"},
                            {"match": null, "uri": "androidapp://com.example"}]}},
        {"id": "2", "type": 1, "name": "Plain",
         "login": {"username": "bob", "password": "fake-pass-2",
                   "uris": [{"uri": "http://insecure.example"}]}},
        {"id": "3", "type": 2, "name": "A note", "secureNote": {"type": 0}},
        {"id": "4", "type": 3, "name": "A card", "card": {"number": "0000"}},
        {"id": "5", "type": 1, "name": "No password",
         "login": {"username": "carol", "password": null,
                   "uris": [{"uri": "https://example.org"}]}},
        {"id": "6", "type": 1, "name": "Twice",
         "login": {"username": "alice", "password": "fake-pass-3",
                   "uris": [{"uri": "https://example.com"}]}}
      ]
    }"#;

    #[test]
    fn a_json_export_becomes_logins_and_counts() {
        let parsed = parse_json(JSON_EXPORT.to_string()).unwrap();
        let found: Vec<(String, &str, &str)> = parsed
            .logins
            .iter()
            .map(|login| {
                (
                    login.origin.serialized(),
                    login.username.as_str(),
                    login.password.expose(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                (
                    "https://accounts.example.com".to_string(),
                    "alice",
                    "fake-pass-1"
                ),
                ("https://example.com".to_string(), "alice", "fake-pass-1"),
            ]
        );
        assert_eq!(parsed.skipped.not_login, 2);
        assert_eq!(parsed.skipped.no_https_address, 1);
        assert_eq!(parsed.skipped.no_password, 1);
        assert_eq!(parsed.skipped.repeated_in_file, 1);
    }

    #[test]
    fn encrypted_json_exports_are_recognised() {
        for text in [
            r#"{"encrypted": true, "encKeyValidation_DO_NOT_EDIT": "2.x|y|z", "items": []}"#,
            r#"{"encrypted": true, "passwordProtected": true, "salt": "s", "data": "2.x|y|z"}"#,
            r#"{"passwordProtected": true, "data": "2.x"}"#,
            r#"{"data": "2.x|y|z"}"#,
        ] {
            assert_eq!(
                parse_json(text.to_string()).err(),
                Some(ImportError::Encrypted),
                "{text}"
            );
        }
    }

    #[test]
    fn other_json_is_not_an_export() {
        for text in [
            "",
            "[]",
            "{}",
            "{\"items\": 3}",
            "{\"items\": [",
            "not json",
        ] {
            assert_eq!(
                parse_json(text.to_string()).err(),
                Some(ImportError::UnknownFormat),
                "{text}"
            );
        }
    }

    #[test]
    fn a_json_export_may_start_with_a_byte_order_mark() {
        let text = format!("\u{feff}{JSON_EXPORT}");
        assert_eq!(parse_json(text).unwrap().logins.len(), 2);
    }

    const CSV_EXPORT: &str = "\u{feff}folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\r\n\
        ,,login,Example,,,0,\"https://example.com,https://www.example.com\",alice,\"fake,with \"\"quotes\"\"\",\r\n\
        Work,1,login,Multi,\"line one\nline two\",,0,example.net,bob,fake-pass-2,\r\n\
        ,,note,Secret note,\"just text\",,0,,,,\r\n\
        ,,login,App,,,0,androidapp://com.example,carol,fake-pass-3,\r\n\
        ,,login,Empty,,,0,https://example.org,dave,,\r\n";

    #[test]
    fn a_csv_export_becomes_logins_and_counts() {
        let parsed = parse_csv(CSV_EXPORT.to_string()).unwrap();
        let found: Vec<(String, &str, &str)> = parsed
            .logins
            .iter()
            .map(|login| {
                (
                    login.origin.serialized(),
                    login.username.as_str(),
                    login.password.expose(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                (
                    "https://example.com".to_string(),
                    "alice",
                    "fake,with \"quotes\""
                ),
                (
                    "https://www.example.com".to_string(),
                    "alice",
                    "fake,with \"quotes\""
                ),
                ("https://example.net".to_string(), "bob", "fake-pass-2"),
            ]
        );
        assert_eq!(parsed.skipped.not_login, 1);
        assert_eq!(parsed.skipped.no_https_address, 1);
        assert_eq!(parsed.skipped.no_password, 1);
    }

    #[test]
    fn an_organisation_csv_export_is_read_too() {
        let text = "collections,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
                    Team,login,Shared,,,0,https://team.example,ops,fake-pass,\n";
        let parsed = parse_csv(text.to_string()).unwrap();
        assert_eq!(parsed.logins.len(), 1);
        assert_eq!(parsed.logins[0].origin, origin("https://team.example"));
    }

    #[test]
    fn malformed_csv_is_refused_with_the_reason() {
        assert_eq!(
            parse_csv("name,password\nx".to_string()).err(),
            Some(ImportError::UnknownFormat)
        );
        assert_eq!(
            parse_csv(String::new()).err(),
            Some(ImportError::UnknownFormat)
        );
        let broken = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
                      ,,login,\"open,,0,https://a.example,a,b,\n";
        assert_eq!(
            parse_csv(broken.to_string()).err(),
            Some(ImportError::Csv(CsvError::UnterminatedQuote { line: 2 }))
        );
    }

    #[test]
    fn user_names_a_capture_would_refuse_are_skipped_and_counted() {
        let long = "a".repeat(USERNAME_LIMIT + 1);
        let text = format!(
            r#"{{"encrypted": false, "items": [
              {{"type": 1, "login": {{"username": "{long}", "password": "fake", "uris": [{{"uri": "https://a.example"}}]}}}},
              {{"type": 1, "login": {{"username": "bad\u0007name", "password": "fake", "uris": [{{"uri": "https://b.example"}}]}}}},
              {{"type": 1, "login": {{"username": "fine", "password": "fake", "uris": [{{"uri": "https://c.example"}}]}}}}
            ]}}"#
        );
        let parsed = parse_json(text).unwrap();
        assert_eq!(parsed.logins.len(), 1);
        assert_eq!(parsed.skipped.bad_username, 2);
        let csv = "type,name,login_uri,login_username,login_password\nlogin,x,https://d.example,\"tab\there\",fake\n";
        assert_eq!(parse_csv(csv.to_string()).unwrap().skipped.bad_username, 1);
    }

    #[test]
    fn exports_with_too_many_entries_are_refused() {
        let items = vec![r#"{"type": 2}"#; super::super::ENTRY_LIMIT + 1].join(",");
        let text = format!(r#"{{"encrypted": false, "items": [{items}]}}"#);
        assert_eq!(parse_json(text).err(), Some(ImportError::TooManyEntries));
        let mut csv = String::from("type,name,login_uri,login_username,login_password\n");
        for _ in 0..=super::super::ENTRY_LIMIT {
            csv.push_str("note,x,,,\n");
        }
        assert_eq!(parse_csv(csv).err(), Some(ImportError::TooManyEntries));
    }

    #[test]
    fn addresses_without_a_scheme_are_read_as_https() {
        assert_eq!(
            address_origin("example.com"),
            Some(origin("https://example.com"))
        );
        assert_eq!(
            address_origin("example.com:8443/login"),
            Some(origin("https://example.com:8443"))
        );
        assert_eq!(address_origin("http://example.com"), None);
        assert_eq!(address_origin("androidapp://com.example"), None);
        assert_eq!(address_origin("iosapp:com.example"), None);
        assert_eq!(address_origin("mailto:a@example.com"), None);
        assert_eq!(address_origin(""), None);
        assert_eq!(
            address_origin("https://bücher.example"),
            Some(origin("https://xn--bcher-kva.example"))
        );
    }
}
