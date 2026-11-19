//! Exporting logins as CSV (project decision 80, 8A; ADR 0048, "Phase 2:
//! export").
//!
//! The file uses Bitwarden's CSV columns, which Bitwarden, most other
//! password managers and wong itself read back:
//!
//! `folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp`
//!
//! Each login is one `login` row: its site as the name, its origin as the
//! address, its user name, its password and, when it has one, its
//! verification code as an `otpauth` URI (`steam://` for Steam, as
//! Bitwarden writes it) in `login_totp`, which wong and Bitwarden read
//! back the same (ADR 0049); the other columns are empty (`reprompt` is
//! 0). wong's own switches (container, all containers,
//! subdomains, auto-fill) have no column there and are not kept; an
//! import asks for the container again.
//!
//! Every field is quoted, with `""` for a quote inside, and rows end in
//! CRLF (RFC 4180). Passwords and user names are written unchanged, so
//! the file reads back into Bitwarden and wong exactly; a spreadsheet
//! could read one that starts with `=`, `+`, `-`, `@`, a tab or a carriage
//! return as a formula, so the warning before the export says not to open
//! it there, and says so louder when a user name starts that way
//! ([`starts_like_formula`]). The `name` column, which wong makes up from
//! the site, is neutralised with a leading `'` when it would start that
//! way (security review L6).

use super::login::LoginMetadata;
use super::secret::Secret;

/// The header row.
pub const BITWARDEN_COLUMNS: [&str; 11] = [
    "folder",
    "favorite",
    "type",
    "name",
    "notes",
    "fields",
    "reprompt",
    "login_uri",
    "login_username",
    "login_password",
    "login_totp",
];

/// One login of an export: its metadata, its password and its code's URI
/// (`codes::uri::to_uri`), if it has a code.
pub type ExportRow<'a> = (&'a LoginMetadata, &'a Secret, Option<&'a Secret>);

/// The CSV text of `logins` with their passwords and codes. The caller
/// wipes the text once it is written (`secret::wipe_string`). The text is
/// made in one buffer sized for the worst case first, so it never grows: a
/// growing `String` would leave copies of earlier passwords in freed
/// memory (security review L4).
pub fn bitwarden_csv<'a>(logins: impl IntoIterator<Item = ExportRow<'a>>) -> String {
    let logins: Vec<ExportRow<'a>> = logins.into_iter().collect();
    let mut text = String::with_capacity(worst_case_size(&logins));
    push_row(&mut text, &BITWARDEN_COLUMNS);
    for (login, password, code) in logins {
        let name = spreadsheet_safe(&login.origin.display_host());
        let origin = login.origin.serialized();
        push_row(
            &mut text,
            &[
                "",
                "",
                "login",
                &name,
                "",
                "",
                "0",
                &origin,
                &login.username,
                password.expose(),
                code.map_or("", Secret::expose),
            ],
        );
    }
    text
}

/// Whether a spreadsheet would read `text` as a formula: it starts with
/// `=`, `+`, `-`, `@`, a tab or a carriage return (OWASP's list for CSV
/// injection).
pub fn starts_like_formula(text: &str) -> bool {
    text.starts_with(['=', '+', '-', '@', '\t', '\r'])
}

/// `text` with a leading `'` when it starts like a formula: for the
/// columns wong makes up, never for a password or a user name.
fn spreadsheet_safe(text: &str) -> String {
    if starts_like_formula(text) {
        format!("'{text}")
    } else {
        text.to_string()
    }
}

/// The most bytes the CSV of `logins` can take: every field quoted with
/// every character doubled (a field of quotes), plus the commas and line
/// ends.
fn worst_case_size(logins: &[ExportRow<'_>]) -> usize {
    let row = |fields: usize, text: usize| 2 * text + 3 * fields + 2;
    let header: usize = BITWARDEN_COLUMNS.iter().map(|column| column.len()).sum();
    let rows: usize = logins
        .iter()
        .map(|(login, password, code)| {
            // One more for the `'` a made-up name may get.
            let text = login.origin.display_host().len()
                + 1
                + login.origin.serialized().len()
                + login.username.len()
                + password.expose().len()
                + code.map_or(0, |code| code.expose().len())
                + "login".len()
                + "0".len();
            row(BITWARDEN_COLUMNS.len(), text)
        })
        .sum();
    row(BITWARDEN_COLUMNS.len(), header) + rows
}

/// Appends one row, every field quoted.
fn push_row(text: &mut String, fields: &[&str]) {
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        text.push('"');
        for character in field.chars() {
            if character == '"' {
                text.push('"');
            }
            text.push(character);
        }
        text.push('"');
    }
    text.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::passwords::import::bitwarden;
    use crate::model::passwords::login::LoginId;
    use crate::model::passwords::origin::Origin;

    fn login(byte: u8, address: &str, username: &str) -> LoginMetadata {
        LoginMetadata::new(
            LoginId::from_random_bytes([byte; 16]),
            Origin::parse(address).unwrap(),
            username,
            "work",
            1,
        )
    }

    #[test]
    fn the_header_and_a_row_are_bitwardens() {
        let alice = login(1, "https://example.com", "alice");
        let password = Secret::new("fake-pass".to_string());
        let text = bitwarden_csv([(&alice, &password, None)]);
        assert_eq!(
            text,
            "\"folder\",\"favorite\",\"type\",\"name\",\"notes\",\"fields\",\"reprompt\",\
             \"login_uri\",\"login_username\",\"login_password\",\"login_totp\"\r\n\
             \"\",\"\",\"login\",\"example.com\",\"\",\"\",\"0\",\"https://example.com\",\
             \"alice\",\"fake-pass\",\"\"\r\n"
        );
    }

    #[test]
    fn an_export_reads_back_exactly() {
        let logins = [
            login(1, "https://example.com", "alice"),
            login(2, "https://accounts.example.org:8443", "bob@example.org"),
            login(3, "https://xn--bcher-kva.example", ""),
            login(4, "https://quotes.example", "carol \"c\" o'neil"),
        ];
        let passwords = [
            Secret::new("fake, with comma".to_string()),
            Secret::new("fake \"quoted\" pass".to_string()),
            Secret::new("fake\r\nline break".to_string()),
            Secret::new("=SUM(1;2) şifre ✓".to_string()),
        ];
        let text = bitwarden_csv(
            logins
                .iter()
                .zip(passwords.iter())
                .map(|(login, password)| (login, password, None)),
        );
        let parsed = bitwarden::parse_csv(text).unwrap();
        assert_eq!(parsed.logins.len(), logins.len());
        assert_eq!(parsed.skipped, Default::default());
        for ((login, password), imported) in logins.iter().zip(&passwords).zip(&parsed.logins) {
            assert_eq!(imported.origin, login.origin);
            assert_eq!(imported.username, login.username);
            assert_eq!(imported.password.expose(), password.expose());
        }
    }

    #[test]
    fn formula_like_values_are_found_and_only_made_up_ones_neutralised() {
        for text in ["=SUM(A1)", "+1", "-2", "@cmd", "\tx", "\rx"] {
            assert!(starts_like_formula(text), "{text:?}");
            assert_eq!(spreadsheet_safe(text), format!("'{text}"));
        }
        for text in ["alice", "a=b", "", "'quoted"] {
            assert!(!starts_like_formula(text), "{text:?}");
            assert_eq!(spreadsheet_safe(text), text);
        }
        // User names and passwords stay raw, for the round trip.
        let formula = login(5, "https://example.com", "=HYPERLINK(1)");
        let password = Secret::new("@fake".to_string());
        let text = bitwarden_csv([(&formula, &password, None)]);
        assert!(text.contains("\"=HYPERLINK(1)\""));
        assert!(text.contains("\"@fake\""));
    }

    #[test]
    fn the_buffer_never_grows() {
        let logins = [
            login(1, "https://example.com", "\"\"\"\""),
            login(2, "https://example.org", "bob"),
        ];
        let passwords = [
            Secret::new("\"\"\"\"\"\"".to_string()),
            Secret::new("fake-plain".to_string()),
        ];
        let code = Secret::new("otpauth://totp/%22?secret=AAAAAAAAAAAAAAAA".to_string());
        let pairs: Vec<ExportRow<'_>> = logins
            .iter()
            .zip(passwords.iter())
            .map(|(login, password)| (login, password, Some(&code)))
            .collect();
        let capacity = worst_case_size(&pairs);
        let text = bitwarden_csv(pairs);
        assert!(text.len() <= capacity);
        assert_eq!(text.capacity(), capacity, "one allocation, never grown");
    }

    /// A code exported as a URI imports back as the same code, Steam too
    /// (decision 82, 6B: the export round-trips).
    #[test]
    fn codes_round_trip_through_login_totp() {
        use crate::model::passwords::codes::uri;
        let logins = [
            login(1, "https://example.com", "alice"),
            login(2, "https://store.example", "gamer"),
            login(3, "https://plain.example", "dave"),
        ];
        let passwords = [
            Secret::new("fake-1".to_string()),
            Secret::new("fake-2".to_string()),
            Secret::new("fake-3".to_string()),
        ];
        let originals = [
            uri::parse(
                "otpauth://totp/Example%2C%20Inc.:alice?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Example%2C%20Inc.&algorithm=SHA512&digits=8&period=45",
            )
            .unwrap(),
            uri::parse("steam://HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ").unwrap(),
        ];
        let uris: Vec<Secret> = originals
            .iter()
            .map(|code| uri::to_uri(&code.issuer, &code.account, &code.parameters, &code.key))
            .collect();
        let text = bitwarden_csv([
            (&logins[0], &passwords[0], Some(&uris[0])),
            (&logins[1], &passwords[1], Some(&uris[1])),
            (&logins[2], &passwords[2], None),
        ]);
        let parsed = bitwarden::parse_csv(text).unwrap();
        assert_eq!(parsed.codes, 2);
        assert_eq!(parsed.skipped.code_refused, 0);
        for (original, imported) in originals.iter().zip(&parsed.logins) {
            let code = imported.code.as_ref().unwrap();
            assert_eq!(code.issuer, original.issuer);
            assert_eq!(code.account, original.account);
            assert_eq!(code.parameters, original.parameters);
            assert!(code.key.same_as(&original.key));
        }
        assert!(parsed.logins[2].code.is_none());
    }

    #[test]
    fn an_empty_export_is_the_header_alone() {
        let text = bitwarden_csv(std::iter::empty());
        assert_eq!(text.lines().count(), 1);
        assert!(bitwarden::parse_csv(text).unwrap().logins.is_empty());
    }
}
