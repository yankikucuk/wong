//! Importing logins from another password manager (project decision 80,
//! 8A; ADR 0048, "Import from Bitwarden").
//!
//! Phase 1 reads Bitwarden's unencrypted JSON and CSV exports
//! (`bitwarden`); `csv` is a format-neutral reader the other CSV imports
//! of phase 2 can share. Parsing gives a [`ParsedImport`]; [`plan`] then
//! compares it with what is already saved, so nothing is written twice
//! and nothing saved is overwritten without the user seeing it.

pub mod bitwarden;
pub mod csv;

use super::login::{LoginId, LoginMetadata, Place};
use super::origin::Origin;
use super::secret::Secret;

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
    NotBitwarden,
    /// A CSV file with broken quoting.
    Csv(csv::CsvError),
    /// More entries than [`ENTRY_LIMIT`].
    TooManyEntries,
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
