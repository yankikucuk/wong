//! The rules of wong's password manager, phase 1 (project decision 80,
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
//! - `page_messages`: reading what the form script posts.
//! - `lock`: the unlock timeout and the gate in front of every password.
//! - `secret`: a password in memory, wiped when dropped.
//! - `store`, `keychain_record`: the store trait, an in-memory store for
//!   tests, and how metadata is written into a Keychain item.
//! - `import`: Bitwarden's JSON and CSV exports.

pub mod field_menu;
pub mod frames;
pub mod import;
pub mod keychain_record;
pub mod lock;
pub mod login;
pub mod matching;
pub mod never_list;
pub mod origin;
pub mod page_messages;
pub mod punycode;
pub mod save_offer;
pub mod secret;
pub mod store;
