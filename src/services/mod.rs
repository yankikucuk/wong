//! Service layer: storage, networking and WebKit configuration.
//!
//! Services own side effects (files, the defaults database, the Keychain,
//! network requests, content rule lists). They hold no window state; the UI
//! layer calls them.

pub mod browsing_data;
pub mod certificates;
pub mod change_notices;
pub mod content_blocking;
pub mod crash_journal;
pub mod default_browser;
pub mod downloads;
pub mod github_auth;
pub mod internal_pages;
pub mod library;
pub mod live_folder_fetch;
pub mod own_requests;
pub mod passwords;
pub mod proxy_configuration;
pub mod reader;
pub mod session_store;
pub mod settings;
pub mod sha256;
pub mod site_icon_store;
pub mod site_icons;
#[cfg(debug_assertions)]
pub mod test_certificate;
pub mod web_view_configuration;
