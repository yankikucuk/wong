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

pub mod bitwarden;
pub mod csv;
pub mod csv_exports;

use super::login::{LoginId, LoginMetadata, Place};
use super::origin::Origin;
use super::page_messages::USERNAME_LIMIT;
use super::secret::{Secret, wipe_string};

/// One login read from an export, with its password.
#[derive(Debug)]
pub struct ImportedLogin {
    pub origin: Origin,
    pub username: String,
    pub password: Secret,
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
}

/// The most entries (JSON items or CSV rows) an export may have; a
/// person's vault is far smaller, and a larger file is refused with a
/// message rather than read (security review L8).
pub const ENTRY_LIMIT: usize = 100_000;

/// An export, read.
#[derive(Debug, Default)]
pub struct ParsedImport {
    pub logins: Vec<ImportedLogin>,
    pub skipped: SkipCounts,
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
    let origin = if address.contains("://") {
        Origin::parse(address)
    } else if has_other_scheme(address) {
        None
    } else {
        Origin::parse(&format!("https://{address}"))
    };
    origin.filter(Origin::is_https)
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
    /// origin of `addresses`, or the reason it is skipped.
    fn add_login(&mut self, addresses: &[String], username: &str, mut password: String) {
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
        for origin in origins {
            if !self.seen.insert((origin.clone(), username.to_string())) {
                self.skipped.repeated_in_file += 1;
                continue;
            }
            self.logins.push(ImportedLogin {
                origin,
                username: username.to_string(),
                password: Secret::new(password.clone()),
            });
        }
        wipe_string(&mut password);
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
}

/// Compares `parsed` with the logins saved (`existing`) for `target`.
/// `same_password` says whether a saved login's password equals an
/// imported one; it is called only for logins that share site and user
/// name.
pub fn plan(
    parsed: &ParsedImport,
    target: &ImportTarget,
    existing: &[LoginMetadata],
    mut same_password: impl FnMut(&LoginMetadata, &Secret) -> bool,
) -> ImportPlan {
    let mut result = ImportPlan::default();
    for (index, imported) in parsed.logins.iter().enumerate() {
        let saved = existing.iter().find(|login| {
            login.origin == imported.origin
                && login.username == imported.username
                && overlaps(login, target)
        });
        match saved {
            Some(login) if same_password(login, &imported.password) => result.already_saved += 1,
            Some(_) => result.different_password += 1,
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
        );
        assert_eq!(result.to_add, [0, 1, 2]);
        let everywhere = plan(
            &parsed(),
            &ImportTarget::AllContainers,
            &existing,
            |_, _| true,
        );
        assert_eq!(everywhere.to_add, [0, 2]);
        assert_eq!(everywhere.already_saved, 1);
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
