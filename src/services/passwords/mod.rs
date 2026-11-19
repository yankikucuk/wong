//! wong's password manager, the system side (project decision 80,
//! ADR 0048 and 0049): the Keychain store, the LocalAuthentication
//! prompt, the events that lock it, copying to the pasteboard, the system
//! random source and HMAC, the private export file, and reading QR codes
//! with Vision. The rules are in
//! `model::passwords`; the page script, the bar, the field menu and the
//! Settings pane are in `ui`.
//!
//! The interface reaches all of it through [`with`], which hands out the
//! one `PasswordManager` of the app (main thread only). The manager
//! never returns passwords in bulk: `PasswordManager::with_password`
//! reads one, through the lock gate, for one operation.

pub mod authenticator;
pub mod clipboard;
pub mod export_file;
pub mod hmac;
pub mod keychain;
pub mod lock_events;
mod manager;
pub mod qr;
pub mod random;

pub use manager::{CopyPermission, ExportText, lock_now, with};
