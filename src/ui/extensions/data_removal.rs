//! What removing an extension deletes besides its files (ADR 0044).
//!
//! An extension leaves data in three places, and all go when it is
//! removed:
//!
//! - **Extension storage** (`storage.local`, `storage.sync`,
//!   `storage.session`), which WebKit keeps per context identifier. The
//!   controller lists it as `WKWebExtensionDataRecord`s and removes it
//!   (`fetchDataRecordsOfTypes:` + `removeDataOfTypes:fromDataRecords:`).
//!   This works whether the extension is loaded or not, because WebKit
//!   reads the records from disk.
//! - **Website data of its own pages**: the background page's, popup's
//!   and options page's `localStorage`, IndexedDB, caches and cookies live
//!   in the extension pages' own `WKWebsiteDataStore`
//!   (`services::web_view_configuration::extension_pages_data_store`),
//!   under the origin `webkit-extension://<host>/`. Since 2026-11-18 the
//!   host is the extension's id (`super::base_url_for`); before, WebKit
//!   picked a new random host at every load. wong takes the host from the
//!   loaded context's base URL, or from the one remembered in the
//!   registry when the extension was turned off
//!   ([`super::registry::ExtensionEntry::last_origin_host`]), or else the
//!   fixed one.
//!
//! - **The service-worker-as-page copy** (`super::page_background`,
//!   ADR 0047) and its remembered outcome: wong's own files next to the
//!   installed extension.
//!
//! WebKit keeps a small `State.plist` per identifier after its storage is
//! removed; it holds no extension data, only its name, version and last
//! base URL, and is not reachable through public API.

use objc2::Message;
use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSArray};
use objc2_web_kit::{
    WKWebExtensionController, WKWebExtensionDataRecord, WKWebsiteDataRecord, WKWebsiteDataStore,
};

/// Whether a website data record (named after its origin's host) is the
/// one of an extension whose pages had the host `origin_host`.
pub fn is_extension_record(record_name: &str, origin_host: &str) -> bool {
    !origin_host.is_empty() && record_name.trim().eq_ignore_ascii_case(origin_host)
}

/// The host of a `webkit-extension://<host>/` base URL.
pub fn origin_host(base_url: &str) -> Option<String> {
    let rest = base_url.strip_prefix("webkit-extension://")?;
    let host = rest.split('/').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Deletes the service-worker-as-page copy kept in `entry_folder`
/// (`Extensions/<id>`). The caller deletes the whole folder next; the
/// copy goes first and on its own, so it is gone even if that fails half
/// way (it is the largest part: a whole unpacked extension).
pub fn remove_page_copy(entry_folder: &std::path::Path) {
    super::page_background::remove_copy(entry_folder);
}

/// Deletes the extension storage WebKit keeps for context `id`.
pub fn remove_extension_storage(
    controller: &WKWebExtensionController,
    id: &str,
    mtm: MainThreadMarker,
) {
    let types = unsafe { WKWebExtensionController::allExtensionDataTypes(mtm) };
    let id = id.to_string();
    let controller_for_removal = controller.retain();
    let types_for_removal = types.clone();
    let fetched = block2::RcBlock::new(
        move |records: std::ptr::NonNull<NSArray<WKWebExtensionDataRecord>>| {
            // SAFETY: WebKit passes a valid array for the duration of the call.
            let records = unsafe { records.as_ref() };
            let matching: Vec<Retained<WKWebExtensionDataRecord>> = records
                .iter()
                .filter(|record| unsafe { record.uniqueIdentifier() }.to_string() == id)
                .collect();
            if matching.is_empty() {
                return;
            }
            let done = block2::RcBlock::new(|| {});
            unsafe {
                controller_for_removal.removeDataOfTypes_fromDataRecords_completionHandler(
                    &types_for_removal,
                    &NSArray::from_retained_slice(&matching),
                    &done,
                );
            }
        },
    );
    unsafe { controller.fetchDataRecordsOfTypes_completionHandler(&types, &fetched) };
}

/// Deletes the website data of the extension's own pages, whose origin
/// had `origin_host`, from `store`.
pub fn remove_page_data(store: &WKWebsiteDataStore, origin_host: &str, mtm: MainThreadMarker) {
    let types = unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) };
    let host = origin_host.to_string();
    let store_for_removal = store.retain();
    let types_for_removal = types.clone();
    let fetched = block2::RcBlock::new(
        move |records: std::ptr::NonNull<NSArray<WKWebsiteDataRecord>>| {
            // SAFETY: WebKit passes a valid array for the duration of the call.
            let records = unsafe { records.as_ref() };
            let matching: Vec<Retained<WKWebsiteDataRecord>> = records
                .iter()
                .filter(|record| {
                    is_extension_record(&unsafe { record.displayName() }.to_string(), &host)
                })
                .collect();
            if matching.is_empty() {
                return;
            }
            let done = block2::RcBlock::new(|| {});
            unsafe {
                store_for_removal.removeDataOfTypes_forDataRecords_completionHandler(
                    &types_for_removal,
                    &NSArray::from_retained_slice(&matching),
                    &done,
                );
            }
        },
    );
    unsafe { store.fetchDataRecordsOfTypes_completionHandler(&types, &fetched) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_is_read_from_the_base_url() {
        assert_eq!(
            origin_host("webkit-extension://BD0B529A-E28F-43A6-83C5-E91B7BC2ED9D/").as_deref(),
            Some("bd0b529a-e28f-43a6-83c5-e91b7bc2ed9d")
        );
        assert_eq!(origin_host("https://example.com/"), None);
        assert_eq!(origin_host("webkit-extension:///"), None);
    }

    #[test]
    fn only_the_extensions_own_record_matches() {
        let host = "bd0b529a-e28f-43a6-83c5-e91b7bc2ed9d";
        assert!(is_extension_record(
            "BD0B529A-E28F-43A6-83C5-E91B7BC2ED9D",
            host
        ));
        assert!(!is_extension_record("example.com", host));
        assert!(!is_extension_record(
            "e3d286c7-0924-4420-a37b-2eadf5167817",
            host
        ));
        // No host known: nothing matches, never everything.
        assert!(!is_extension_record("", ""));
    }
}
