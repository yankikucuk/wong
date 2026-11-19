//! The rules of wong's password manager, phases 1 to 3 (project decision 80,
//! ADR 0048). Pure and tested; the Keychain, LocalAuthentication and the
//! page script are in `services::passwords` and `ui`.
//!
//! - `origin`, `punycode`: what a site is (scheme, host, port), compared in
//!   ASCII form.
//! - `login`: a saved login without its password, and the place (container,
//!   shared store, private window) a window browses in.
//! - `matching`: which logins a page may be offered.
//! - `save_offer`: what the bar offers after a submit (save, update,
//!   nothing), and `never_list`: the sites answered "Never".
//! - `frames`: which frames are listened to and filled.
//! - `field_menu`: when the field menu may open and which choice in it
//!   counts (generations, the 400 ms grace, the pause after a dismissal).
//! - `page_messages`: reading what the form script posts.
//! - `lock`: the unlock timeout and the gate in front of every password.
//! - `secret`: a password in memory, wiped when dropped.
//! - `store`, `keychain_record`: the store trait, an in-memory store for
//!   tests, and how metadata is written into a Keychain item.
//! - `import`: Bitwarden's JSON export and the CSV exports of Bitwarden,
//!   Chrome, Firefox and Safari.
//! - `generator`, `password_rules`: new passwords and the site rules they
//!   follow (phase 2).
//! - `export`: the CSV export (phase 2).
//! - `auto_fill`: when a login is filled without a click (phase 2, opt-in).
//! - `strength`: weak and reused passwords, found locally (phase 2).
//! - `codes`: two-step verification codes (TOTP) bound to logins
//!   (phase 3, ADR 0049).

pub mod auto_fill;
pub mod codes;
pub mod export;
pub mod field_menu;
pub mod frames;
pub mod generator;
pub mod import;
pub mod keychain_record;
pub mod lock;
pub mod login;
pub mod matching;
pub mod never_list;
pub mod origin;
pub mod page_messages;
pub mod password_rules;
pub mod punycode;
pub mod save_offer;
pub mod secret;
pub mod store;
pub mod strength;
