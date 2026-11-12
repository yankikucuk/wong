//! Builds the `WKWebViewConfiguration` every tab uses.
//!
//! All privacy-relevant WebKit settings live here so the baseline (decision 5
//! in the project rules) can be read and reviewed in one place.

use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSString};
use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};

/// Whether a window keeps what it learns about the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowsingMode {
    /// Cookies, cache and site storage persist across launches in the
    /// app's own data store.
    Standard,
    /// Every private window gets a fresh in-memory data store that is thrown
    /// away when the window closes. Two private windows never share cookies.
    Private,
}

/// Appended to WebKit's user agent so sites treat wong like Safari.
///
/// A bare WKWebView user agent lacks the `Version/... Safari/...` suffix, and
/// many sites then serve degraded pages. Matching Safari's string also keeps
/// wong inside the largest possible crowd, which matters for fingerprinting:
/// a unique "wong/0.1" token would single users out.
const SAFARI_COMPATIBLE_APPLICATION_NAME: &str = "Version/27.0 Safari/605.1.15";

/// Creates a configuration for a new web view in the given mode.
pub fn make_configuration(
    mode: BrowsingMode,
    mtm: MainThreadMarker,
) -> Retained<WKWebViewConfiguration> {
    let configuration = unsafe { WKWebViewConfiguration::new(mtm) };

    let data_store = match mode {
        BrowsingMode::Standard => unsafe { WKWebsiteDataStore::defaultDataStore(mtm) },
        BrowsingMode::Private => unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) },
    };

    unsafe {
        configuration.setWebsiteDataStore(&data_store);

        // Rewrite http:// to https:// for hosts known to support it, before
        // any request leaves the machine.
        configuration.setUpgradeKnownHostsToHTTPS(true);

        configuration.setApplicationNameForUserAgent(Some(&NSString::from_str(
            SAFARI_COMPATIBLE_APPLICATION_NAME,
        )));

        // Pages may not open new windows on their own (pop-unders, ad
        // windows); user-initiated window.open still works through the UI
        // delegate once tabs exist.
        configuration
            .preferences()
            .setJavaScriptCanOpenWindowsAutomatically(false);
    }

    // WebKit's Intelligent Tracking Prevention is on by default in WKWebView
    // and blocks third-party cookies; nothing here turns it off.

    configuration
}
