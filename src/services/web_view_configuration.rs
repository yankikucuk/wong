//! Builds the `WKWebViewConfiguration` every tab uses.
//!
//! All privacy-relevant WebKit settings live here so the baseline (decision 5
//! in the project rules) can be read and reviewed in one place.

use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSString};
use objc2_web_kit::{WKAudiovisualMediaTypes, WKWebViewConfiguration, WKWebsiteDataStore};

use crate::model::containers::ProxyScope;
use crate::services::proxy_configuration;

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

/// Safari's version when the installed one cannot be read.
const FALLBACK_SAFARI_VERSION: &str = "27.0";

/// Where macOS keeps Safari. Only its version number is read, from disk.
const SAFARI_BUNDLE_PATH: &str = "/Applications/Safari.app";

/// What is appended to WebKit's user agent so sites treat wong like Safari.
///
/// A bare WKWebView user agent lacks the `Version/... Safari/...` suffix, and
/// many sites then serve degraded pages. Matching Safari's string also keeps
/// wong inside the largest possible crowd, which matters for fingerprinting:
/// a unique "wong/0.1" token would single users out. For the same reason
/// the version is the installed Safari's (decision 53g): a fixed number
/// would drift away from the crowd after each system update.
///
/// `installed_version` is used only when it looks like a version number,
/// so nothing unexpected from disk can end up in a request header.
pub fn safari_application_name(installed_version: Option<&str>) -> String {
    let version = installed_version
        .map(str::trim)
        .filter(|version| is_version_number(version))
        .unwrap_or(FALLBACK_SAFARI_VERSION);
    format!("Version/{version} Safari/605.1.15")
}

/// `27.0.1`: one to four groups of digits separated by dots.
fn is_version_number(text: &str) -> bool {
    let groups: Vec<&str> = text.split('.').collect();
    (1..=4).contains(&groups.len())
        && groups.iter().all(|group| {
            !group.is_empty() && group.len() <= 4 && group.bytes().all(|b| b.is_ascii_digit())
        })
}

/// The installed Safari's version, read from its bundle on this Mac. No
/// request is made and Safari is not launched.
fn installed_safari_version() -> Option<String> {
    let bundle =
        objc2_foundation::NSBundle::bundleWithPath(&NSString::from_str(SAFARI_BUNDLE_PATH))?;
    let version =
        bundle.objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))?;
    version
        .downcast_ref::<NSString>()
        .map(|version| version.to_string())
}

thread_local! {
    /// Read once: every tab must send the same user agent.
    static APPLICATION_NAME: std::cell::OnceCell<String> = const { std::cell::OnceCell::new() };
}

/// The `Version/... Safari/...` suffix every web view of wong appends to
/// WebKit's user agent: tabs (here) and extension pages
/// (`ui::extensions::start`), so sites and extensions see one browser.
pub fn application_name_for_user_agent() -> String {
    APPLICATION_NAME.with(|name| {
        name.get_or_init(|| safari_application_name(installed_safari_version().as_deref()))
            .clone()
    })
}

thread_local! {
    /// Each container's data store, made once and then shared by every
    /// tab of the container in every window. One object per container
    /// means a changed proxy setting (decision 60a) reaches every open
    /// tab of that container through [`apply_proxy_settings`].
    static CONTAINER_STORES: std::cell::RefCell<std::collections::HashMap<String, Retained<WKWebsiteDataStore>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());

    /// The data store of extension pages, made once; see
    /// [`extension_pages_data_store`].
    static EXTENSION_PAGES_STORE: std::cell::OnceCell<Retained<WKWebsiteDataStore>> =
        const { std::cell::OnceCell::new() };

    /// Whether a standard window has used the shared store in this run.
    static SHARED_STORE_USED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };

    /// The stores of private windows, held weakly so a closed window's
    /// store (and what it holds in memory) goes when the window goes.
    /// [`apply_proxy_settings`] gives the live ones the private-window
    /// proxy again after a change (decision 61a).
    static PRIVATE_STORES: std::cell::RefCell<Vec<objc2::rc::Weak<WKWebsiteDataStore>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The data store for a new window. Call once per window and pass the result
/// to [`make_configuration`] for each of its tabs. The shared store gets
/// its proxy setting (decision 60a); a private window's store gets the
/// proxy chosen for private windows, if one is (decision 61a).
pub fn make_data_store(mode: BrowsingMode, mtm: MainThreadMarker) -> Retained<WKWebsiteDataStore> {
    match mode {
        BrowsingMode::Standard => {
            let store = unsafe { WKWebsiteDataStore::defaultDataStore(mtm) };
            proxy_configuration::apply(&store, &ProxyScope::Shared);
            SHARED_STORE_USED.set(true);
            store
        }
        BrowsingMode::Private => {
            let store = unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) };
            proxy_configuration::apply_private(&store);
            PRIVATE_STORES.with_borrow_mut(|stores| {
                stores.retain(|weak| weak.load().is_some());
                stores.push(objc2::rc::Weak::from_retained(&store));
            });
            store
        }
    }
}

/// The data store of container `id` (decision 38): its own cookies, local
/// storage and caches, and its own proxy (decision 60a). `None` for an id
/// that is not a UUID.
pub fn container_data_store(
    id: &str,
    mtm: MainThreadMarker,
) -> Option<Retained<WKWebsiteDataStore>> {
    let key = id.to_ascii_lowercase();
    if let Some(store) = CONTAINER_STORES.with_borrow(|stores| stores.get(&key).cloned()) {
        return Some(store);
    }
    let uuid = uuid_from(id)?;
    let store = unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&uuid, mtm) };
    proxy_configuration::apply(&store, &ProxyScope::Container(key.clone()));
    CONTAINER_STORES.with_borrow_mut(|stores| stores.insert(key, store.clone()));
    Some(store)
}

/// The id (in lower case) of the container whose store `store` is, or
/// `None` for the shared store, a private window's or any other: the
/// password manager's "place" of a tab (decision 80, 5A).
pub fn container_of_store(store: &WKWebsiteDataStore) -> Option<String> {
    CONTAINER_STORES.with_borrow(|stores| {
        stores
            .iter()
            .find(|(_, candidate)| std::ptr::eq(&***candidate, store))
            .map(|(id, _)| id.clone())
    })
}

/// Whether the store of `scope` has been in use in this run, so its
/// network session may hold connections made under the previous proxy
/// setting (WebKit keeps reusing them after a change).
pub fn store_in_use(scope: &ProxyScope) -> bool {
    match scope {
        ProxyScope::Shared => SHARED_STORE_USED.get(),
        ProxyScope::Container(id) => {
            CONTAINER_STORES.with_borrow(|stores| stores.contains_key(&id.to_ascii_lowercase()))
        }
    }
}

/// Identifier of the persistent store that holds the website data of
/// extension pages (background, popup, options). Fixed, so the pages keep
/// their data across launches; never a container's id.
const EXTENSION_PAGES_STORE_IDENTIFIER: &str = "e7a1c0de-5e1f-4b0a-9c3d-0e57e4510a6e";

/// The website data store of extension pages (ADR 0044, "Extension pages
/// get their own data store"). Extension pages must not share the store
/// of tabs: WebKit's tracking prevention deletes the script-written data
/// (service worker registration included) of every site without user
/// interaction once the store holds interactions older than about an
/// hour. Browsing in tabs always does, and an extension's background never
/// gets interaction, so a Manifest V3 extension lost its background
/// service worker at launch and its popup waited forever (Bitwarden). In
/// this store only extension pages record interactions. It uses the
/// shared store's proxy, as extension pages did before.
pub fn extension_pages_data_store(mtm: MainThreadMarker) -> Retained<WKWebsiteDataStore> {
    EXTENSION_PAGES_STORE.with(|cell| {
        cell.get_or_init(|| {
            let store = match uuid_from(EXTENSION_PAGES_STORE_IDENTIFIER) {
                Some(uuid) => unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&uuid, mtm) },
                None => unsafe { WKWebsiteDataStore::defaultDataStore(mtm) },
            };
            proxy_configuration::apply(&store, &ProxyScope::Shared);
            store
        })
        .clone()
    })
}

/// Gives the shared store (and the extension pages' store, which follows
/// it), every container store made so far and every open private
/// window's store the proxy the settings now say
/// (decisions 60a and 61a). Settings calls it after the user changes a
/// proxy or the private-window choice; stores made later get theirs when
/// made.
pub fn apply_proxy_settings(mtm: MainThreadMarker) {
    let shared = unsafe { WKWebsiteDataStore::defaultDataStore(mtm) };
    proxy_configuration::apply(&shared, &ProxyScope::Shared);
    let stores: Vec<(String, Retained<WKWebsiteDataStore>)> =
        CONTAINER_STORES.with_borrow(|stores| {
            stores
                .iter()
                .map(|(id, store)| (id.clone(), store.clone()))
                .collect()
        });
    for (id, store) in stores {
        proxy_configuration::apply(&store, &ProxyScope::Container(id));
    }
    if let Some(store) = EXTENSION_PAGES_STORE.with(|cell| cell.get().cloned()) {
        proxy_configuration::apply(&store, &ProxyScope::Shared);
    }
    let private_stores: Vec<Retained<WKWebsiteDataStore>> =
        PRIVATE_STORES.with_borrow(|stores| stores.iter().filter_map(|weak| weak.load()).collect());
    for store in private_stores {
        proxy_configuration::apply_private(&store);
    }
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

/// Creates a configuration for a new tab that stores its data in
/// `data_store`. `sound_needs_a_click` says whether media with sound
/// waits for a click or key press in the tab: what Settings says, or
/// what the user chose for the site the tab is made for
/// (`model::site_settings`).
pub fn make_configuration(
    data_store: &WKWebsiteDataStore,
    sound_needs_a_click: bool,
    mtm: MainThreadMarker,
) -> Retained<WKWebViewConfiguration> {
    let configuration = unsafe { WKWebViewConfiguration::new(mtm) };

    unsafe {
        configuration.setWebsiteDataStore(data_store);

        // Rewrite http:// to https:// for hosts known to support it, before
        // any request leaves the machine.
        configuration.setUpgradeKnownHostsToHTTPS(true);

        configuration.setApplicationNameForUserAgent(Some(&NSString::from_str(
            &application_name_for_user_agent(),
        )));

        // Pages may not open windows without a user gesture (pop-unders, ad
        // windows). Links with target="_blank" and window.open from a click
        // still work and open as tabs through the UI delegate. The window
        // switches this per site before each page loads, for sites the
        // user set to "ask" or "allow" (decision 57).
        configuration
            .preferences()
            .setJavaScriptCanOpenWindowsAutomatically(false);

        // Media with sound waits for a click or key press unless the user
        // turned this off in Settings (decision 32, 8f) or for the site
        // (decision 57). Muted autoplay (animated previews) still plays.
        // WebKit reads this once per web view; a tab that needs the other
        // rule gets a new web view (`site_settings_views`).
        let requires_user_action = if sound_needs_a_click {
            WKAudiovisualMediaTypes::Audio
        } else {
            WKAudiovisualMediaTypes::None
        };
        configuration.setMediaTypesRequiringUserActionForPlayback(requires_user_action);

        // No text smaller than the user's minimum (decision 57; none by
        // default). The window keeps it current for open tabs and takes
        // it off for wong's own pages (`page_zoom`).
        configuration
            .preferences()
            .setMinimumFontSize(crate::services::settings::minimum_font_size().points());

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_follows_the_installed_safari() {
        assert_eq!(
            safari_application_name(Some("27.0.1")),
            "Version/27.0.1 Safari/605.1.15"
        );
        assert_eq!(
            safari_application_name(Some(" 28.1 ")),
            "Version/28.1 Safari/605.1.15"
        );
    }

    #[test]
    fn user_agent_falls_back_when_the_version_is_missing_or_odd() {
        let fallback = "Version/27.0 Safari/605.1.15";
        assert_eq!(safari_application_name(None), fallback);
        for odd in [
            "",
            "27.x",
            "27..1",
            "1.2.3.4.5",
            "27.0 (beta)",
            "27.0\r\nX-Header: 1",
            "123456.0",
        ] {
            assert_eq!(safari_application_name(Some(odd)), fallback, "{odd:?}");
        }
    }
}
