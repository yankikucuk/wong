//! The CSV exports wong reads, told apart by their header row (project
//! decision 80, 8A; ADR 0048, "Phase 2: imports").
//!
//! | Format | Header (columns wong reads in bold) |
//! |---|---|
//! | Bitwarden | `folder,favorite,`**`type`**`,name,notes,fields,reprompt,`**`login_uri,login_username,login_password`**`,login_totp` |
//! | Chrome, Edge, Brave and other Chromium browsers | `name,`**`url,username,password`**`,note` |
//! | Firefox | **`"url","username","password","httpRealm"`**`,"formActionOrigin","guid","timeCreated","timeLastUsed","timePasswordChanged"` |
//! | Safari and the Passwords app | `Title,`**`URL,Username,Password`**`,Notes,OTPAuth` |
//!
//! Column names are compared without case or surrounding spaces, their
//! order does not matter, and columns wong does not know are ignored, so a
//! newer export with an extra column still reads. Formats are tried from
//! the most specific header to the least: Bitwarden (`login_uri`),
//! Firefox (`httpRealm`), Safari (`title`), Chrome (`name`).
//!
//! What each row becomes:
//!
//! - Bitwarden: a row whose `type` is not `login` is not a login; its
//!   `login_uri` may hold several addresses separated by commas.
//! - Firefox: a row with an `httpRealm` is an HTTP authentication login,
//!   which wong does not fill from its store, so it is counted as not a
//!   login.
//! - Chrome and Safari: one address per row.

use super::csv::{self, CsvError};
use super::{ImportError, ParsedImport};
use crate::model::passwords::secret::wipe_string;

/// Which export a CSV file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsvFormat {
    Bitwarden,
    Chrome,
    Firefox,
    Safari,
}

/// Where the columns wong reads are in a header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Columns {
    url: usize,
    username: usize,
    password: usize,
    /// Bitwarden's `type`.
    kind: Option<usize>,
    /// Firefox's `httpRealm`.
    http_realm: Option<usize>,
    /// Bitwarden's `login_totp` (ADR 0049).
    totp: Option<usize>,
}

/// The format of an export whose first row is `header`, and its columns.
fn detect(header: &[String]) -> Option<(CsvFormat, Columns)> {
    let find = |name: &str| {
        header
            .iter()
            .position(|title| title.trim().eq_ignore_ascii_case(name))
    };
    let columns = |url: &str, username: &str, password: &str| {
        Some(Columns {
            url: find(url)?,
            username: find(username)?,
            password: find(password)?,
            kind: None,
            http_realm: None,
            totp: None,
        })
    };
    if let (Some(kind), Some(mut found)) = (
        find("type"),
        columns("login_uri", "login_username", "login_password"),
    ) {
        found.kind = Some(kind);
        found.totp = find("login_totp");
        return Some((CsvFormat::Bitwarden, found));
    }
    if let (Some(realm), Some(_), Some(mut found)) = (
        find("httpRealm"),
        find("formActionOrigin"),
        columns("url", "username", "password"),
    ) {
        found.http_realm = Some(realm);
        return Some((CsvFormat::Firefox, found));
    }
    if find("title").is_some() {
        return Some((CsvFormat::Safari, columns("url", "username", "password")?));
    }
    if find("name").is_some() {
        return Some((CsvFormat::Chrome, columns("url", "username", "password")?));
    }
    None
}

/// The logins of a CSV export of any format wong knows, and which format
/// it is. `text`, and every field read from it, is wiped afterwards.
pub fn parse(mut text: String) -> Result<(CsvFormat, ParsedImport), ImportError> {
    let parsed = csv::parse(&text);
    wipe_string(&mut text);
    let mut rows = parsed.map_err(|problem| match problem {
        CsvError::TooManyRows => ImportError::TooManyEntries,
        other => ImportError::Csv(other),
    })?;
    let result = read_rows(&rows);
    for row in &mut rows {
        for field in row {
            wipe_string(field);
        }
    }
    result
}

/// The logins of `rows`, the first being the header that names the
/// format. A row shorter than the header reads its missing fields as
/// empty.
fn read_rows(rows: &[Vec<String>]) -> Result<(CsvFormat, ParsedImport), ImportError> {
    let (header, records) = rows.split_first().ok_or(ImportError::UnknownFormat)?;
    let (format, columns) = detect(header).ok_or(ImportError::UnknownFormat)?;
    let mut result = ParsedImport::default();
    for record in records {
        let field = |index: usize| record.get(index).map_or("", String::as_str);
        let is_login = match (columns.kind, columns.http_realm) {
            (Some(kind), _) => field(kind).trim() == "login",
            (_, Some(realm)) => field(realm).trim().is_empty(),
            _ => true,
        };
        if !is_login {
            result.skipped.not_login += 1;
            continue;
        }
        let addresses: Vec<String> = if format == CsvFormat::Bitwarden {
            // Bitwarden writes several addresses of one login in one
            // field, separated by commas.
            field(columns.url)
                .split(',')
                .map(|address| address.trim().to_string())
                .collect()
        } else {
            vec![field(columns.url).trim().to_string()]
        };
        result.add_login(
            &addresses,
            field(columns.username),
            field(columns.password).to_string(),
            columns.totp.map_or("", field),
        );
    }
    Ok((format, result))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The logins found, as (origin, user name, password).
    fn found(parsed: &ParsedImport) -> Vec<(String, String, String)> {
        parsed
            .logins
            .iter()
            .map(|login| {
                (
                    login.origin.serialized(),
                    login.username.clone(),
                    login.password.expose().to_string(),
                )
            })
            .collect()
    }

    fn row(origin: &str, username: &str, password: &str) -> (String, String, String) {
        (
            origin.to_string(),
            username.to_string(),
            password.to_string(),
        )
    }

    #[test]
    fn a_chrome_export_is_read() {
        let text = "\u{feff}name,url,username,password,note\r\n\
            example.com,https://example.com/login,alice,\"fake, \"\"quoted\"\"\",\"a note\non two lines\"\r\n\
            app,android://hash@com.example.app/,bob,fake-2,\r\n\
            plain,http://plain.example/,carol,fake-3,\r\n\
            empty,https://empty.example/,dave,,\r\n";
        let (format, parsed) = parse(text.to_string()).unwrap();
        assert_eq!(format, CsvFormat::Chrome);
        assert_eq!(
            found(&parsed),
            [row("https://example.com", "alice", "fake, \"quoted\"")]
        );
        assert_eq!(parsed.skipped.no_https_address, 2);
        assert_eq!(parsed.skipped.no_password, 1);
    }

    #[test]
    fn an_older_chrome_export_without_notes_is_read() {
        let text = "name,url,username,password\nsite,https://site.example/,erin,fake-4\n";
        let (format, parsed) = parse(text.to_string()).unwrap();
        assert_eq!(format, CsvFormat::Chrome);
        assert_eq!(
            found(&parsed),
            [row("https://site.example", "erin", "fake-4")]
        );
    }

    #[test]
    fn a_firefox_export_is_read() {
        let text = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\
            \"https://accounts.example.org\",\"frank\",\"fake-5\",,\"https://accounts.example.org\",\"{0000-1}\",\"1700000000000\",\"1700000000000\",\"1700000000000\"\n\
            \"https://intranet.example\",\"grace\",\"fake-6\",\"Staff only\",,\"{0000-2}\",\"1\",\"1\",\"1\"\n\
            \"https://accounts.example.org:8443\",\"\",\"fake-7\",,\"\",\"{0000-3}\",\"1\",\"1\",\"1\"\n";
        let (format, parsed) = parse(text.to_string()).unwrap();
        assert_eq!(format, CsvFormat::Firefox);
        assert_eq!(
            found(&parsed),
            [
                row("https://accounts.example.org", "frank", "fake-5"),
                row("https://accounts.example.org:8443", "", "fake-7"),
            ]
        );
        assert_eq!(parsed.skipped.not_login, 1, "HTTP authentication logins");
    }

    #[test]
    fn a_safari_export_is_read() {
        let text = "Title,URL,Username,Password,Notes,OTPAuth\n\
            Example (heidi),https://www.example.net/,heidi,fake-8,\"multi\r\nline\",otpauth://totp/x?secret=FAKE\n\
            bücher,https://bücher.example/,ivan,fake-9,,\n";
        let (format, parsed) = parse(text.to_string()).unwrap();
        assert_eq!(format, CsvFormat::Safari);
        assert_eq!(
            found(&parsed),
            [
                row("https://www.example.net", "heidi", "fake-8"),
                row("https://xn--bcher-kva.example", "ivan", "fake-9"),
            ]
        );
    }

    #[test]
    fn extra_columns_and_another_order_do_not_matter() {
        let text = "Password,Extra,username,URL,title\nfake-10,x,judy,https://judy.example,J\n";
        let (format, parsed) = parse(text.to_string()).unwrap();
        assert_eq!(format, CsvFormat::Safari);
        assert_eq!(
            found(&parsed),
            [row("https://judy.example", "judy", "fake-10")]
        );
    }

    #[test]
    fn repeats_are_imported_once_in_every_format() {
        let text = "name,url,username,password\n\
            a,https://same.example/a,kim,fake-11\n\
            b,https://same.example/b,kim,fake-12\n";
        let (_, parsed) = parse(text.to_string()).unwrap();
        assert_eq!(parsed.logins.len(), 1);
        assert_eq!(parsed.skipped.repeated_in_file, 1);
    }

    #[test]
    fn unknown_headers_are_refused() {
        for text in [
            "",
            "a,b,c\n1,2,3\n",
            "url,username\nhttps://x.example,y\n",
            "name,url,user,pass\nx,https://x.example,y,z\n",
        ] {
            assert_eq!(
                parse(text.to_string()).err(),
                Some(ImportError::UnknownFormat),
                "{text}"
            );
        }
    }

    #[test]
    fn broken_quoting_names_its_line() {
        let text = "name,url,username,password\nx,\"https://x.example,y,z\n";
        assert_eq!(
            parse(text.to_string()).err(),
            Some(ImportError::Csv(CsvError::UnterminatedQuote { line: 2 }))
        );
    }

    #[test]
    fn user_names_a_capture_would_refuse_are_counted() {
        let text = "Title,URL,Username,Password\nx,https://x.example,\"bell\u{7}\",fake\n";
        let (_, parsed) = parse(text.to_string()).unwrap();
        assert_eq!(parsed.skipped.bad_username, 1);
        assert!(parsed.logins.is_empty());
    }
}
