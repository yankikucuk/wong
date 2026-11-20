//! A saved login without its password, and the place a window browses in
//! (ADR 0048, "Storage" and "Matching and filling").
//!
//! Everything here can be listed and shown without unlocking: the site,
//! the user name, the container and the switches. The password itself is
//! read from the store only through the lock gate.

use super::origin::Origin;

/// A login's id: 32 lowercase hexadecimal digits, made from random bytes
/// by the service layer. It is the Keychain item's account, so it says
/// nothing about the site or the person.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LoginId(String);

impl LoginId {
    /// The number of hex digits an id has.
    pub const LENGTH: usize = 32;

    /// An id from 16 random bytes.
    pub fn from_random_bytes(bytes: [u8; 16]) -> LoginId {
        LoginId(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// An id read back from the store, or `None` when it is not one wong
    /// could have made.
    pub fn parse(text: &str) -> Option<LoginId> {
        let well_formed = text.len() == LoginId::LENGTH
            && text
                .chars()
                .all(|character| character.is_ascii_digit() || ('a'..='f').contains(&character));
        well_formed.then(|| LoginId(text.to_string()))
    }

    /// The id as the Keychain item's account holds it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a window browses, as far as logins are concerned: which logins it
/// sees, and where a saved one goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A workspace without a container: the shared cookie store.
    Shared,
    /// A workspace with this container (its id, in lower case).
    Container(String),
    /// A private window: it may fill, never save (decision 80, 6A).
    Private,
}

impl Place {
    /// The place of a window whose tab uses `container` (empty for the
    /// shared store) or that is private.
    pub fn of(private: bool, container: &str) -> Place {
        if private {
            Place::Private
        } else if container.is_empty() {
            Place::Shared
        } else {
            Place::Container(container.to_ascii_lowercase())
        }
    }

    /// The place of a tab, or `None` when it cannot be told for sure:
    /// `store_is_expected` says whether the tab's data store is the one
    /// its window gives `workspace_container` (empty for the shared
    /// store). A tab whose store is anything else gets no place, so it is
    /// neither filled nor saved from; there is no fallback to the shared
    /// store (security review L4).
    pub fn of_tab(
        private: bool,
        workspace_container: &str,
        store_is_expected: bool,
    ) -> Option<Place> {
        store_is_expected.then(|| Place::of(private, workspace_container))
    }

    /// Whether a fill here may note the login's last use. Writing that
    /// rewrites the Keychain item, and a private window writes nothing
    /// to disk (decision 80, 6A; security review M4).
    pub fn records_use(&self) -> bool {
        !matches!(self, Place::Private)
    }

    /// The container key a login saved here gets ("" for the shared
    /// store), or `None` in a private window, where nothing is saved.
    pub fn container_key(&self) -> Option<&str> {
        match self {
            Place::Shared => Some(""),
            Place::Container(id) => Some(id),
            Place::Private => None,
        }
    }
}

/// A saved login without its password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginMetadata {
    /// Its Keychain item's account.
    pub id: LoginId,
    /// The exact origin the login was saved on (https only).
    pub origin: Origin,
    /// May be empty: some sites ask only for a password.
    pub username: String,
    /// The container it was saved in, in lower case; empty for the shared
    /// store.
    pub container: String,
    /// Offered in every container and in private windows (decision 80, 5A).
    pub all_containers: bool,
    /// Also offered on hosts under the saved host (decision 80, 4A).
    pub subdomains: bool,
    /// Filled once after a page of its site loads, without a click
    /// (decision 80, 3A; opt-in, off by default). Only ever under the rules
    /// of `model::passwords::auto_fill`; bound into the secret like the
    /// other switches, so a changed attribute cannot turn it on.
    pub auto_fill: bool,
    /// When it was saved, in seconds since 1970.
    pub created: i64,
    /// When it was last filled, in seconds since 1970.
    pub last_used: Option<i64>,
}

impl LoginMetadata {
    /// A new login saved now on `origin` in `container`.
    pub fn new(
        id: LoginId,
        origin: Origin,
        username: &str,
        container: &str,
        created: i64,
    ) -> LoginMetadata {
        LoginMetadata {
            id,
            origin,
            username: username.trim().to_string(),
            container: container.to_ascii_lowercase(),
            all_containers: false,
            subdomains: false,
            auto_fill: false,
            created,
            last_used: None,
        }
    }

    /// Whether a window in `place` sees this login at all, whatever the
    /// site: its own container's logins and every all-containers login.
    /// A private window sees the shared store's logins and the
    /// all-containers ones, never a container's own.
    pub fn visible_in(&self, place: &Place) -> bool {
        if self.all_containers {
            return true;
        }
        match place {
            Place::Shared | Place::Private => self.container.is_empty(),
            Place::Container(id) => self.container.eq_ignore_ascii_case(id),
        }
    }

    /// Whether this login was saved in exactly the container `place`
    /// saves to (all-containers logins included only when saved there).
    pub fn saved_in(&self, place: &Place) -> bool {
        place
            .container_key()
            .is_some_and(|key| self.container.eq_ignore_ascii_case(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(container: &str, all_containers: bool) -> LoginMetadata {
        let mut login = LoginMetadata::new(
            LoginId::from_random_bytes([7; 16]),
            Origin::parse("https://example.com").unwrap(),
            " alice ",
            container,
            1,
        );
        login.all_containers = all_containers;
        login
    }

    #[test]
    fn ids_are_32_hex_digits() {
        let id = LoginId::from_random_bytes([0xab; 16]);
        assert_eq!(id.as_str().len(), LoginId::LENGTH);
        assert_eq!(LoginId::parse(id.as_str()), Some(id));
        assert_eq!(LoginId::parse("ABABABABABABABABABABABABABABABAB"), None);
        assert_eq!(LoginId::parse("abc"), None);
        assert_eq!(LoginId::parse("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"), None);
    }

    #[test]
    fn user_names_are_trimmed_and_containers_lowered() {
        let login = login("WORK-ID", false);
        assert_eq!(login.username, "alice");
        assert_eq!(login.container, "work-id");
    }

    #[test]
    fn a_container_login_stays_in_its_container() {
        let work = login("work", false);
        assert!(work.visible_in(&Place::Container("work".to_string())));
        assert!(work.visible_in(&Place::Container("WORK".to_string())));
        assert!(!work.visible_in(&Place::Container("home".to_string())));
        assert!(!work.visible_in(&Place::Shared));
        assert!(!work.visible_in(&Place::Private));
    }

    #[test]
    fn shared_logins_reach_private_windows_but_not_containers() {
        let shared = login("", false);
        assert!(shared.visible_in(&Place::Shared));
        assert!(shared.visible_in(&Place::Private));
        assert!(!shared.visible_in(&Place::Container("work".to_string())));
    }

    #[test]
    fn all_container_logins_are_seen_everywhere() {
        let everywhere = login("work", true);
        for place in [
            Place::Shared,
            Place::Private,
            Place::Container("home".to_string()),
        ] {
            assert!(everywhere.visible_in(&place), "{place:?}");
        }
    }

    #[test]
    fn private_windows_save_nowhere() {
        assert_eq!(Place::of(true, "work").container_key(), None);
        assert_eq!(Place::of(false, "").container_key(), Some(""));
        assert_eq!(Place::of(false, "Work").container_key(), Some("work"));
        assert!(!login("", false).saved_in(&Place::Private));
    }

    #[test]
    fn a_tab_with_an_unexpected_store_has_no_place() {
        assert_eq!(Place::of_tab(false, "work", false), None);
        assert_eq!(Place::of_tab(false, "", false), None);
        assert_eq!(Place::of_tab(true, "", false), None);
        assert_eq!(
            Place::of_tab(false, "Work", true),
            Some(Place::Container("work".to_string()))
        );
        assert_eq!(Place::of_tab(false, "", true), Some(Place::Shared));
        assert_eq!(Place::of_tab(true, "", true), Some(Place::Private));
    }

    #[test]
    fn a_fill_in_a_private_window_leaves_no_trace_on_disk() {
        assert!(!Place::Private.records_use());
        assert!(Place::Shared.records_use());
        assert!(Place::Container("work".to_string()).records_use());
    }
}
