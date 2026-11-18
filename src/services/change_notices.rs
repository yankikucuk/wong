//! Tells the interface that data a service owns has changed.
//!
//! Services sit below the interface (ADR 0030) and must not call window
//! code directly. Instead they `post` a [`Change`]; the application layer
//! installs one handler at launch that forwards it to the windows. Until a
//! handler is installed (in unit tests, for example) notices are dropped.

use std::sync::OnceLock;

/// What changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// History or bookmarks in the library database.
    Library,
    /// History was cleared: lists that remember visited pages outside the
    /// database (recently closed tabs) must forget them too.
    HistoryCleared,
    /// The fetched entries of a live folder.
    LiveFolders,
    /// The GitHub sign-in state shown in Settings.
    Account,
    /// Site icon files were removed from the cache on disk (website data
    /// was cleared): windows write the icons they still show again.
    SiteIconsRemoved,
    /// Saved logins or the "Never" sites changed (decision 80).
    Passwords,
    /// The password manager locked (screen lock, sleep, quit): a revealed
    /// password must be hidden.
    PasswordsLocked,
}

static HANDLER: OnceLock<fn(Change)> = OnceLock::new();

/// Installs the function that receives every notice. Called once at launch;
/// later calls are ignored.
pub fn set_handler(handler: fn(Change)) {
    let _ = HANDLER.set(handler);
}

/// Reports `change` to the interface. Must be called on the main thread,
/// like the window code the handler reaches.
pub fn post(change: Change) {
    if let Some(handler) = HANDLER.get() {
        handler(change);
    }
}
