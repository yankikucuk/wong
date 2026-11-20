//! Importing logins from another password manager (project decision 80,
//! 8A; ADR 0048, "Import from Bitwarden" and "Phase 2: imports").
//!
//! Phase 1 read Bitwarden's unencrypted JSON export (`bitwarden`); phase 2
//! reads the CSV exports of Bitwarden, Chrome and the browsers built on
//! Chromium, Firefox and Safari, told apart by their header row
//! (`csv_exports`), with the format-neutral reader `csv`. Every format
//! comes down to the same [`ParsedImport`] through
//! [`ParsedImport::add_login`], so the limits, the https-only mapping and
//! the repeats are the same for all. [`plan`] then compares it with what
//! is already saved, so nothing is written twice and nothing saved is
//! overwritten without the user seeing it.
//!
//! Phase 3 (ADR 0049) reads Bitwarden's `login.totp` (JSON) and
//! `login_totp` (CSV) too: a code travels with its login, is attached to
//! the login made from it (or to the same login already saved, when that
//! one has no code yet), and is never put over a code that is there. A
//! `totp` value wong cannot read (`codes::uri`) is counted and the login is
//! imported without it.

pub mod bitwarden;
pub mod csv;
pub mod csv_exports;

use super::codes::{self, CodeEntry};
use super::login::{LoginId, LoginMetadata, Place};
use super::origin::Origin;
use super::page_messages::USERNAME_LIMIT;
use super::secret::{Secret, wipe_string};

/// One login read from an export, with its password.
#[derive(Debug)]
pub struct ImportedLogin {
    /// The https origin it is offered on.
    pub origin: Origin,
    /// Trimmed; may be empty.
    pub username: String,
    /// Never empty: an item without one is skipped.
    pub password: Secret,
    /// Its verification code, when the export had one wong can read.
    pub code: Option<CodeEntry>,
}

/// What an export held that is not imported, by reason.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkipCounts {
    /// Notes, cards, identities, keys.
    pub not_login: usize,
    /// Logins with no https address wong could fill.
    pub no_https_address: usize,
    /// Logins with an empty password.
    pub no_password: usize,
    /// The same site and user name a second time in the file.
    pub repeated_in_file: usize,
    /// User names longer than a capture may be, or with control
    /// characters (security review L7).
    pub bad_username: usize,
    /// Verification codes wong cannot read or does not support (HOTP,
    /// MD5, a short secret…): their logins are imported without them.
    pub code_refused: usize,
}

/// The most entries (JSON items or CSV rows) an export may have; a
/// person's vault is far smaller, and a larger file is refused with a
/// message rather than read (security review L8).
pub const ENTRY_LIMIT: usize = 100_000;

/// An export, read.
#[derive(Debug, Default)]
pub struct ParsedImport {
    /// One per distinct https origin of each login item, in file order.
    pub logins: Vec<ImportedLogin>,
    /// What was left out, by reason.
    pub skipped: SkipCounts,
    /// Login items that came with a code wong reads.
    pub codes: usize,
    /// How many of those codes have a secret under 128 bits (said before
    /// importing).
    pub short_codes: usize,
    /// The sites and user names already taken from the file, so a repeat
    /// is found in constant time (security review L8).
    pub(super) seen: std::collections::HashSet<(Origin, String)>,
}

/// Why an export could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// An encrypted Bitwarden export: wong cannot read it.
    Encrypted,
    /// Not an export of a format wong knows.
    UnknownFormat,
    /// A CSV file with broken quoting.
    Csv(csv::CsvError),
    /// More entries than [`ENTRY_LIMIT`].
    TooManyEntries,
}

/// The https origin an export's `address` stands for. Password managers
/// keep addresses as typed, often without a scheme (`example.com`); those
/// are read as https, the only scheme wong fills.
pub fn address_origin(address: &str) -> Option<Origin> {
    let address = address.trim();
    if address.is_empty() {
        return None;
    }
    let origin = if has_scheme_and_authority(address) {
        Origin::parse(address)
    } else if has_other_scheme(address) {
        None
    } else {
        Origin::parse(&format!("https://{address}"))
    };
    origin.filter(Origin::is_https)
}

/// Whether `address` starts with `scheme://`. A `://` after the first
/// `/`, `?` or `#` belongs to the path or query of an address typed
/// without a scheme (`example.com/login?next=https://…`), so it does not
/// count.
fn has_scheme_and_authority(address: &str) -> bool {
    address
        .find("://")
        .is_some_and(|separator| !address[..separator].contains(['/', '?', '#']))
}

/// Whether `address` starts with a scheme of its own (`androidapp:`,
/// `mailto:`) rather than a host with a port (`example.com:8443`).
fn has_other_scheme(address: &str) -> bool {
    let before_colon = address.split(['/', '?', '#']).next().unwrap_or(address);
    match before_colon.split_once(':') {
        Some((scheme, rest)) => {
            !scheme.contains('.') && !rest.chars().all(|character| character.is_ascii_digit())
        }
        None => false,
    }
}

impl ParsedImport {
    /// Adds one login item of the export: one login per distinct https
    /// origin of `addresses`, each with the item's code (`totp`, empty
    /// when it has none), or the reason it is skipped.
    fn add_login(
        &mut self,
        addresses: &[String],
        username: &str,
        mut password: String,
        totp: &str,
    ) {
        if password.is_empty() {
            self.skipped.no_password += 1;
            return;
        }
        // The same limits as a login captured from a page.
        let username = username.trim();
        if username.len() > USERNAME_LIMIT || username.chars().any(char::is_control) {
            self.skipped.bad_username += 1;
            wipe_string(&mut password);
            return;
        }
        let mut origins: Vec<Origin> = addresses
            .iter()
            .filter_map(|address| address_origin(address))
            .collect();
        origins.sort();
        origins.dedup();
        if origins.is_empty() {
            self.skipped.no_https_address += 1;
            wipe_string(&mut password);
            return;
        }
        let code = self.read_code(totp);
        for origin in origins {
            if !self.seen.insert((origin.clone(), username.to_string())) {
                self.skipped.repeated_in_file += 1;
                continue;
            }
            self.logins.push(ImportedLogin {
                origin,
                username: username.to_string(),
                password: Secret::new(password.clone()),
                code: code.as_ref().map(CodeEntry::duplicate),
            });
        }
        wipe_string(&mut password);
    }

    /// The code an item's `totp` holds, counted; `None` when it is empty
    /// or not a code wong supports (counted as refused).
    fn read_code(&mut self, totp: &str) -> Option<CodeEntry> {
        if totp.trim().is_empty() {
            return None;
        }
        match codes::uri::parse(totp) {
            Ok(code) => {
                self.codes += 1;
                if code.key.is_short() {
                    self.short_codes += 1;
                }
                Some(code)
            }
            Err(_) => {
                self.skipped.code_refused += 1;
                None
            }
        }
    }
}

/// Where imported logins go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportTarget {
    /// One container (its id in lower case), or "" for workspaces without
    /// one.
    Container(String),
    /// Every container and private windows.
    AllContainers,
}

/// What importing would do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportPlan {
    /// Indices into [`ParsedImport::logins`] to add.
    pub to_add: Vec<usize>,
    /// Saved already, with the same password: left out.
    pub already_saved: usize,
    /// Saved already with another password: left as it is, never
    /// overwritten by an import.
    pub different_password: usize,
    /// Codes for logins saved already with the same password and no code
    /// yet: index into [`ParsedImport::logins`] and the saved login.
    pub codes_for_saved: Vec<(usize, LoginId)>,
    /// Codes left out: their login has a code already (never replaced by
    /// an import) or is saved with another password.
    pub codes_left_out: usize,
}

/// Compares `parsed` with the logins saved (`existing`) for `target`.
/// `same_password` says whether a saved login's password equals an
/// imported one; it is called only for logins that share site and user
/// name. `has_code` says whether a saved login has a code already.
pub fn plan(
    parsed: &ParsedImport,
    target: &ImportTarget,
    existing: &[LoginMetadata],
    mut same_password: impl FnMut(&LoginMetadata, &Secret) -> bool,
    has_code: impl Fn(&LoginId) -> bool,
) -> ImportPlan {
    let mut result = ImportPlan::default();
    for (index, imported) in parsed.logins.iter().enumerate() {
        let saved = existing.iter().find(|login| {
            login.origin == imported.origin
                && login.username == imported.username
                && overlaps(login, target)
        });
        let has_imported_code = imported.code.is_some();
        match saved {
            Some(login) if same_password(login, &imported.password) => {
                result.already_saved += 1;
                if has_imported_code && has_code(&login.id) {
                    result.codes_left_out += 1;
                } else if has_imported_code {
                    result.codes_for_saved.push((index, login.id.clone()));
                }
            }
            Some(_) => {
                result.different_password += 1;
                if has_imported_code {
                    result.codes_left_out += 1;
                }
            }
            None => result.to_add.push(index),
        }
    }
    result
}

/// Whether a saved login would be offered where `target` imports to, so
/// importing the same site and user name would make a second copy.
fn overlaps(login: &LoginMetadata, target: &ImportTarget) -> bool {
    match target {
        ImportTarget::AllContainers => true,
        ImportTarget::Container(container) => login.visible_in(&Place::of(false, container)),
    }
}

/// The metadata of an imported login, saved now (`created`) under `id`.
pub fn metadata_for(
    imported: &ImportedLogin,
    target: &ImportTarget,
    id: LoginId,
    created: i64,
) -> LoginMetadata {
    let container = match target {
        ImportTarget::Container(container) => container.as_str(),
        ImportTarget::AllContainers => "",
    };
    let mut login = LoginMetadata::new(
        id,
        imported.origin.clone(),
        &imported.username,
        container,
        created,
    );
    login.all_containers = *target == ImportTarget::AllContainers;
    login
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imported(address: &str, username: &str, password: &str) -> ImportedLogin {
        ImportedLogin {
            origin: Origin::parse(address).unwrap(),
            username: username.to_string(),
            password: Secret::new(password.to_string()),
            code: None,
        }
    }

    fn saved(address: &str, username: &str, container: &str) -> LoginMetadata {
        LoginMetadata::new(
            LoginId::from_random_bytes([3; 16]),
            Origin::parse(address).unwrap(),
            username,
            container,
            1,
        )
    }

    fn parsed() -> ParsedImport {
        ParsedImport {
            logins: vec![
                imported("https://new.example", "alice", "fake-1"),
                imported("https://same.example", "alice", "fake-2"),
                imported("https://changed.example", "alice", "fake-3"),
            ],
            skipped: SkipCounts::default(),
            codes: 0,
            short_codes: 0,
            seen: Default::default(),
        }
    }

    #[test]
    fn duplicates_are_found_and_never_overwritten() {
        let existing = [
            saved("https://same.example", "alice", ""),
            saved("https://changed.example", "alice", ""),
        ];
        let result = plan(
            &parsed(),
            &ImportTarget::Container(String::new()),
            &existing,
            |login, password| {
                login.origin.host() == "same.example" && password.expose() == "fake-2"
            },
            |_| false,
        );
        assert_eq!(result.to_add, [0]);
        assert_eq!(result.already_saved, 1);
        assert_eq!(result.different_password, 1);
    }

    #[test]
    fn a_login_in_another_container_is_no_duplicate() {
        let existing = [saved("https://same.example", "alice", "work")];
        let result = plan(
            &parsed(),
            &ImportTarget::Container("home".to_string()),
            &existing,
            |_, _| true,
            |_| false,
        );
        assert_eq!(result.to_add, [0, 1, 2]);
        let everywhere = plan(
            &parsed(),
            &ImportTarget::AllContainers,
            &existing,
            |_, _| true,
            |_| false,
        );
        assert_eq!(everywhere.to_add, [0, 2]);
        assert_eq!(everywhere.already_saved, 1);
    }

    /// The RFC 6238 SHA-1 seed: a test key, not anyone's secret.
    const SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn codes_follow_their_login_and_never_replace_one() {
        let with_code = |address: &str, password: &str| ImportedLogin {
            code: Some(codes::uri::parse(SEED).unwrap()),
            ..imported(address, "alice", password)
        };
        let parsed = ParsedImport {
            logins: vec![
                with_code("https://new.example", "fake-1"),
                with_code("https://same.example", "fake-2"),
                with_code("https://coded.example", "fake-3"),
                with_code("https://changed.example", "fake-4"),
            ],
            ..ParsedImport::default()
        };
        let existing = [
            LoginMetadata {
                id: LoginId::from_random_bytes([1; 16]),
                ..saved("https://same.example", "alice", "")
            },
            LoginMetadata {
                id: LoginId::from_random_bytes([2; 16]),
                ..saved("https://coded.example", "alice", "")
            },
            LoginMetadata {
                id: LoginId::from_random_bytes([3; 16]),
                ..saved("https://changed.example", "alice", "")
            },
        ];
        let result = plan(
            &parsed,
            &ImportTarget::Container(String::new()),
            &existing,
            |login, _| login.origin.host() != "changed.example",
            |id| *id == LoginId::from_random_bytes([2; 16]),
        );
        assert_eq!(result.to_add, [0]);
        assert_eq!(
            result.codes_for_saved,
            [(1, LoginId::from_random_bytes([1; 16]))]
        );
        assert_eq!(result.codes_left_out, 2);
    }

    #[test]
    fn a_totp_value_is_read_counted_or_refused() {
        let mut parsed = ParsedImport::default();
        let address = ["https://a.example".to_string()];
        parsed.add_login(&address, "one", "fake-1".to_string(), SEED);
        parsed.add_login(
            &["https://b.example".to_string()],
            "two",
            "fake-2".to_string(),
            "otpauth://hotp/x?secret=AAAAAAAAAAAAAAAA&counter=1",
        );
        parsed.add_login(
            &["https://c.example".to_string()],
            "three",
            "fake-3".to_string(),
            "GEZDGNBVGY3TQOJQ",
        );
        parsed.add_login(
            &["https://d.example".to_string()],
            "four",
            "fake-4".to_string(),
            " ",
        );
        assert_eq!(parsed.logins.len(), 4);
        assert!(parsed.logins[0].code.is_some());
        assert!(parsed.logins[1].code.is_none());
        assert!(parsed.logins[2].code.is_some());
        assert!(parsed.logins[3].code.is_none());
        assert_eq!((parsed.codes, parsed.short_codes), (2, 1));
        assert_eq!(parsed.skipped.code_refused, 1);
    }

    #[test]
    fn an_address_without_a_scheme_may_carry_one_in_its_query() {
        let origin = address_origin("example.com/login?next=https://example.com/home");
        assert_eq!(origin, Origin::parse("https://example.com"));
        assert_eq!(
            address_origin("HTTPS://example.com/a?b=c://d"),
            Origin::parse("https://example.com")
        );
        assert_eq!(
            address_origin("http://example.com/?u=https://x.example"),
            None
        );
        assert_eq!(
            address_origin("androidapp://com.example/?u=https://x.example"),
            None
        );
    }

    #[test]
    fn imported_metadata_follows_the_target() {
        let login = imported("https://example.com", "alice", "fake");
        let id = LoginId::from_random_bytes([9; 16]);
        let in_work = metadata_for(
            &login,
            &ImportTarget::Container("work".to_string()),
            id.clone(),
            5,
        );
        assert_eq!(in_work.container, "work");
        assert!(!in_work.all_containers);
        let everywhere = metadata_for(&login, &ImportTarget::AllContainers, id, 5);
        assert_eq!(everywhere.container, "");
        assert!(everywhere.all_containers);
        assert_eq!(everywhere.created, 5);
    }
}
