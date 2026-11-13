//! Builds the `WKWebViewConfiguration` every tab uses.
//!
//! All privacy-relevant WebKit settings live here so the baseline (decision 5
//! in the project rules) can be read and reviewed in one place.

use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSString};
use objc2_web_kit::{WKAudiovisualMediaTypes, WKWebViewConfiguration, WKWebsiteDataStore};

/// Whether a window keeps what it learns about the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowsingMode {
    /// Cookies, cache and site storage persist across launches in the
    /// app's own data store.
    Standard,
    /// Every private window gets a fresh in-memory data store that is thrown
    /// away when the window closes. Tabs of one private window share it; two
    /// private windows never do.
    Private,
}

/// Appended to WebKit's user agent so sites treat wong like Safari.
///
/// A bare WKWebView user agent lacks the `Version/... Safari/...` suffix, and
/// many sites then serve degraded pages. Matching Safari's string also keeps
/// wong inside the largest possible crowd, which matters for fingerprinting:
/// a unique "wong/0.1" token would single users out.
const SAFARI_COMPATIBLE_APPLICATION_NAME: &str = "Version/27.0 Safari/605.1.15";

/// The data store for a new window. Call once per window and pass the result
/// to [`make_configuration`] for each of its tabs.
pub fn make_data_store(mode: BrowsingMode, mtm: MainThreadMarker) -> Retained<WKWebsiteDataStore> {
    match mode {
        BrowsingMode::Standard => unsafe { WKWebsiteDataStore::defaultDataStore(mtm) },
        BrowsingMode::Private => unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) },
    }
}

/// The data store of container `id` (decision 38): its own cookies, local
/// storage and caches. `None` for an id that is not a UUID.
pub fn container_data_store(
    id: &str,
    mtm: MainThreadMarker,
) -> Option<Retained<WKWebsiteDataStore>> {
    let uuid = uuid_from(id)?;
    Some(unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&uuid, mtm) })
}

/// Every persistent store wong uses: the shared one and each container's,
/// for clearing website data everywhere.
pub fn all_persistent_data_stores(mtm: MainThreadMarker) -> Vec<Retained<WKWebsiteDataStore>> {
    let mut stores = vec![unsafe { WKWebsiteDataStore::defaultDataStore(mtm) }];
    stores.extend(
        crate::services::settings::containers()
            .list
            .iter()
            .filter_map(|container| container_data_store(&container.id, mtm)),
    );
    stores
}

/// Removes the stores of containers deleted in an earlier run. Call at
/// launch, before any web view exists: WebKit refuses to remove a store
/// that is in use. Ids that fail stay queued for the next launch.
pub fn remove_deleted_container_stores(mtm: MainThreadMarker) {
    for id in crate::services::settings::containers().pending_removal {
        let Some(uuid) = uuid_from(&id) else {
            continue;
        };
        let completion = block2::RcBlock::new(move |error: *mut objc2_foundation::NSError| {
            if error.is_null() {
                let mut containers = crate::services::settings::containers();
                containers.removal_done(&id);
                crate::services::settings::set_containers(&containers);
            }
        });
        unsafe {
            WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(
                &uuid,
                &completion,
                mtm,
            )
        };
    }
}

fn uuid_from(id: &str) -> Option<Retained<objc2_foundation::NSUUID>> {
    if !crate::model::containers::is_uuid(id) {
        return None;
    }
    objc2_foundation::NSUUID::initWithUUIDString(
        <objc2_foundation::NSUUID as objc2::AnyThread>::alloc(),
        &objc2_foundation::NSString::from_str(id),
    )
}

/// Creates a configuration for a new tab that stores its data in `data_store`.
pub fn make_configuration(
    data_store: &WKWebsiteDataStore,
    mtm: MainThreadMarker,
) -> Retained<WKWebViewConfiguration> {
    let configuration = unsafe { WKWebViewConfiguration::new(mtm) };

    unsafe {
        configuration.setWebsiteDataStore(data_store);

        // Rewrite http:// to https:// for hosts known to support it, before
        // any request leaves the machine.
        configuration.setUpgradeKnownHostsToHTTPS(true);

        configuration.setApplicationNameForUserAgent(Some(&NSString::from_str(
            SAFARI_COMPATIBLE_APPLICATION_NAME,
        )));

        // Pages may not open windows without a user gesture (pop-unders, ad
        // windows). Links with target="_blank" and window.open from a click
        // still work and open as tabs through the UI delegate.
        configuration
            .preferences()
            .setJavaScriptCanOpenWindowsAutomatically(false);

        // Media with sound waits for a click or key press unless the user
        // turned this off in Settings (decision 32, 8f). Muted autoplay
        // (animated previews) still plays. WebKit reads this once per web
        // view, so a change applies to new tabs.
        let requires_user_action = if crate::services::settings::block_autoplay_with_sound() {
            WKAudiovisualMediaTypes::Audio
        } else {
            WKAudiovisualMediaTypes::None
        };
        configuration.setMediaTypesRequiringUserActionForPlayback(requires_user_action);

        // Videos and pages may go full screen (YouTube's full screen
        // button). WKWebView leaves the Fullscreen API off by default.
        configuration
            .preferences()
            .setElementFullscreenEnabled(true);
    }

    // Tracker and ad blocking rules; adjusted per site before each page
    // load by the window controller.
    // wong://history and wong://bookmarks.
    crate::services::internal_pages::register(&configuration, mtm);

    let content_controller = unsafe { configuration.userContentController() };
    crate::services::content_blocking::configure_for_host(&content_controller, None);

    // WebKit's Intelligent Tracking Prevention is on by default in WKWebView
    // and blocks third-party cookies; nothing here turns it off.

    configuration
}
