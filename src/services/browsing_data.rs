//! Clearing browsing data for a period: history, cookies and site data,
//! the cache and the downloads list (project decision 35, 10d; ADR 0010).
//!
//! History > Clear History… asks for the period and the kinds of data
//! (`library_dialogs`); this module turns the answer into work. Clearing
//! cookies and site data or the cache also empties the site icon cache
//! (`site_icon_store`). Only the
//! standard data store is touched: private windows keep their data in
//! memory and lose it when they close anyway.

use crate::services::change_notices::{self, Change};
use block2::RcBlock;
use objc2_foundation::{MainThreadMarker, NSDate, NSSet, NSString};
use objc2_web_kit::WKWebsiteDataStore;

use crate::services::library;

/// Which kinds of data to remove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearChoices {
    /// Visited pages in the library.
    pub history: bool,
    /// Cookies and everything sites store (local storage, databases,
    /// service workers…): signs you out of sites.
    pub cookies_and_site_data: bool,
    /// Cached copies of pages and files: costs only some speed.
    pub cache: bool,
    /// The session's list of finished downloads (the files stay).
    pub downloads: bool,
}

impl ClearChoices {
    /// What the dialog starts with: everything except cookies and site
    /// data. Clearing history should not quietly sign the user out of
    /// every site; that takes one deliberate tick.
    pub const DEFAULT: ClearChoices = ClearChoices {
        history: true,
        cookies_and_site_data: false,
        cache: true,
        downloads: true,
    };

    /// Whether nothing is ticked, so Clear has nothing to do.
    pub fn is_empty(self) -> bool {
        !(self.history || self.cookies_and_site_data || self.cache || self.downloads)
    }
}

/// WebKit's cache data types, by their constant names. Everything else in
/// `allWebsiteDataTypes` is site data (cookies, storage, databases).
const CACHE_TYPE_NAMES: [&str; 4] = [
    "WKWebsiteDataTypeDiskCache",
    "WKWebsiteDataTypeMemoryCache",
    "WKWebsiteDataTypeFetchCache",
    "WKWebsiteDataTypeOfflineWebApplicationCache",
];

/// Picks from WebKit's data types (`all`) the ones `choices` asks to
/// remove. Types added by future WebKit versions count as site data, so a
/// full clear stays full.
pub fn website_data_types(all: &[String], choices: ClearChoices) -> Vec<String> {
    all.iter()
        .filter(|name| {
            if CACHE_TYPE_NAMES.contains(&name.as_str()) {
                choices.cache
            } else {
                choices.cookies_and_site_data
            }
        })
        .cloned()
        .collect()
}

/// Removes the chosen data changed since `cutoff` (seconds since 1970;
/// `i64::MIN` for all time, see `ClearRange::cutoff`).
pub fn clear(choices: ClearChoices, cutoff: i64, mtm: MainThreadMarker) {
    if choices.history {
        library::with_library(|library| library.delete_visits_since(cutoff));
        change_notices::post(Change::Library);
        change_notices::post(Change::HistoryCleared);
    }
    if choices.downloads {
        crate::services::downloads::forget_finished_since(cutoff, mtm);
    }
    // Site icons are copies of files sites served: they go with either
    // kind of website data, whatever the period (the files carry no
    // useful date; an icon comes back when its site is opened).
    if choices.cookies_and_site_data || choices.cache {
        crate::services::site_icon_store::forget_all();
    }
    remove_website_data(choices, cutoff, mtm);
}

/// Asks WebKit to remove the chosen kinds of website data changed since
/// `cutoff` from every persistent store. WebKit works on its own; nothing
/// waits for it.
fn remove_website_data(choices: ClearChoices, cutoff: i64, mtm: MainThreadMarker) {
    let all: Vec<String> = unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) }
        .iter()
        .map(|name| name.to_string())
        .collect();
    let names = website_data_types(&all, choices);
    if names.is_empty() {
        return;
    }
    let names: Vec<objc2::rc::Retained<NSString>> =
        names.iter().map(|name| NSString::from_str(name)).collect();
    let types = NSSet::from_retained_slice(&names);
    // WebKit removes data modified at or after this date.
    let since = if cutoff == i64::MIN {
        NSDate::distantPast()
    } else {
        NSDate::dateWithTimeIntervalSince1970(cutoff as f64)
    };
    // The shared store and every container's (decision 38).
    let done = RcBlock::new(|| {});
    for store in crate::services::web_view_configuration::all_persistent_data_stores(mtm) {
        unsafe { store.removeDataOfTypes_modifiedSince_completionHandler(&types, &since, &done) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_types() -> Vec<String> {
        [
            "WKWebsiteDataTypeDiskCache",
            "WKWebsiteDataTypeMemoryCache",
            "WKWebsiteDataTypeCookies",
            "WKWebsiteDataTypeLocalStorage",
            "WKWebsiteDataTypeSomethingNew",
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn cache_and_site_data_are_chosen_separately() {
        let cache_only = ClearChoices {
            cookies_and_site_data: false,
            ..ClearChoices::DEFAULT
        };
        assert_eq!(
            website_data_types(&all_types(), cache_only),
            ["WKWebsiteDataTypeDiskCache", "WKWebsiteDataTypeMemoryCache"]
        );
        let site_data_only = ClearChoices {
            cache: false,
            cookies_and_site_data: true,
            ..ClearChoices::DEFAULT
        };
        assert_eq!(
            website_data_types(&all_types(), site_data_only),
            [
                "WKWebsiteDataTypeCookies",
                "WKWebsiteDataTypeLocalStorage",
                "WKWebsiteDataTypeSomethingNew"
            ]
        );
    }

    #[test]
    fn everything_ticked_removes_every_type_and_nothing_ticked_none() {
        let everything = ClearChoices {
            history: true,
            cookies_and_site_data: true,
            cache: true,
            downloads: true,
        };
        assert_eq!(website_data_types(&all_types(), everything), all_types());
        let nothing = ClearChoices {
            history: false,
            cookies_and_site_data: false,
            cache: false,
            downloads: false,
        };
        assert!(nothing.is_empty());
        assert!(website_data_types(&all_types(), nothing).is_empty());
    }
}
