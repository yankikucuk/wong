//! Built-in tracker and ad blocking (project decision 5).
//!
//! EasyList and EasyPrivacy ship inside the app (`filter-lists/`), so the
//! browser never downloads anything on its own; new lists arrive with app
//! updates. At launch they are converted to WebKit content rules
//! (`filter_converter`) and compiled by WebKit's `WKContentRuleListStore`,
//! which caches the compiled form on disk. Later launches only look the
//! cached lists up, keyed by a hash of the list text and converter version.
//!
//! Release builds also carry the compiled lists inside the app
//! (`Contents/Resources/ContentRuleLists`, made by `scripts/bundle.sh`
//! through [`compile_into_directory`]). Launch looks there first, so even
//! the very first launch is instant. Compiled lists are tied to the WebKit
//! version; after a macOS update makes them unreadable, wong compiles once
//! into its own store and uses that from then on.
//!
//! WebKit applies the compiled lists inside the web content process, before
//! a request is sent. It does not report what it blocked, so wong shows
//! whether protection is on, not a count.
//!
//! Protection can be turned off per site. Rule lists are attached to or
//! removed from a tab's `WKUserContentController` before each main-frame
//! navigation, depending on the destination site.

pub mod filter_converter;

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSArray, NSBundle, NSError, NSString, NSURL};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKUserContentController};

use crate::settings;

/// The bundled filter lists. See `filter-lists/README.md` for sources and
/// licences.
pub const EASYLIST: &str = include_str!("../../filter-lists/easylist.txt");
pub const EASYPRIVACY: &str = include_str!("../../filter-lists/easyprivacy.txt");

/// Prefix of every rule list identifier wong stores, used to clean up lists
/// compiled from older list versions.
const IDENTIFIER_PREFIX: &str = "wong.";

/// Whether blocking could be set up at launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtectionState {
    /// Still compiling (first launch or after an update).
    Starting,
    Ready,
    /// WebKit rejected the rules; pages load unprotected and the toolbar
    /// says so.
    Failed,
}

thread_local! {
    static STATE: Cell<ProtectionState> = const { Cell::new(ProtectionState::Starting) };
    static COMPILED_LISTS: RefCell<Vec<Retained<WKContentRuleList>>> = const { RefCell::new(Vec::new()) };
}

pub fn state() -> ProtectionState {
    STATE.get()
}

/// The two compiled lists wong keeps (WebKit caps one list at 150 000
/// rules).
#[derive(Clone, Copy)]
enum RuleListKind {
    Network,
    Cosmetic,
}

impl RuleListKind {
    const ALL: [RuleListKind; 2] = [RuleListKind::Network, RuleListKind::Cosmetic];

    fn identifier(self, content_hash: u64) -> String {
        let name = match self {
            RuleListKind::Network => "network",
            RuleListKind::Cosmetic => "cosmetic",
        };
        format!("{IDENTIFIER_PREFIX}{name}.{content_hash:016x}")
    }
}

/// Folder inside the app bundle that holds the precompiled lists.
pub const BUNDLED_STORE_FOLDER: &str = "ContentRuleLists";

/// Shared between the asynchronous WebKit callbacks of one `prepare` call.
struct Preparation {
    pending: Cell<usize>,
    failed: Cell<bool>,
    /// Remove lists of older versions from the default store afterwards.
    /// Off when compiling for packaging, which must not touch it.
    cleans_default_store: bool,
    /// Converted lazily: only needed when a cached list is missing.
    converted: RefCell<Option<filter_converter::ConvertedRules>>,
    on_ready: RefCell<Option<Box<dyn FnOnce()>>>,
}

/// Loads the rule lists, then calls `on_ready` on the main thread. Looks
/// in the app bundle first, then in wong's own store, and compiles into
/// wong's own store only when neither has a usable copy. `on_ready` runs
/// even if compiling fails. Until then `state()` is `Starting` and the
/// window controller holds page loads back.
pub fn prepare(mtm: MainThreadMarker, on_ready: impl FnOnce() + 'static) {
    let Some(own_store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else {
        STATE.set(ProtectionState::Failed);
        on_ready();
        return;
    };
    let bundled_store = bundled_store(mtm);
    let hash = content_hash();
    let preparation = Rc::new(Preparation {
        pending: Cell::new(RuleListKind::ALL.len()),
        failed: Cell::new(false),
        cleans_default_store: true,
        converted: RefCell::new(None),
        on_ready: RefCell::new(Some(Box::new(on_ready))),
    });

    for kind in RuleListKind::ALL {
        let identifier = NSString::from_str(&kind.identifier(hash));
        let look_in_own_store = {
            let preparation = preparation.clone();
            let own_store = own_store.clone();
            let identifier = identifier.clone();
            move || {
                let compile_if_missing = {
                    let preparation = preparation.clone();
                    let own_store = own_store.clone();
                    let identifier = identifier.clone();
                    move || compile(&own_store, &identifier, kind, preparation)
                };
                look_up(&own_store, &identifier, preparation, compile_if_missing);
            }
        };
        match &bundled_store {
            Some(bundled) => look_up(bundled, &identifier, preparation.clone(), look_in_own_store),
            None => look_in_own_store(),
        }
    }
}

/// Looks `identifier` up in `store`; a hit finishes that list, a miss (or a
/// list WebKit can no longer read) runs `on_missing`.
fn look_up(
    store: &WKContentRuleListStore,
    identifier: &NSString,
    preparation: Rc<Preparation>,
    on_missing: impl FnOnce() + 'static,
) {
    let on_missing = RefCell::new(Some(on_missing));
    let looked_up = RcBlock::new(move |list: *mut WKContentRuleList, _error: *mut NSError| {
        // SAFETY: WebKit passes a valid list or null.
        match unsafe { Retained::retain(list) } {
            Some(list) => finish_one(&preparation, Some(list), None),
            None => {
                if let Some(on_missing) = on_missing.borrow_mut().take() {
                    on_missing();
                }
            }
        }
    });
    unsafe {
        store.lookUpContentRuleListForIdentifier_completionHandler(
            Some(identifier),
            Some(&looked_up),
        )
    };
}

/// The read-only store inside the app bundle, when this is a packaged app
/// that carries precompiled lists.
fn bundled_store(mtm: MainThreadMarker) -> Option<Retained<WKContentRuleListStore>> {
    let resources = NSBundle::mainBundle().resourcePath()?.to_string();
    let folder = Path::new(&resources).join(BUNDLED_STORE_FOLDER);
    if !folder.is_dir() {
        return None;
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
    unsafe { WKContentRuleListStore::storeWithURL(Some(&url), mtm) }
}

/// Packaging step (`wong --compile-content-rules <folder>`): compiles both
/// lists into `folder` for `scripts/bundle.sh` to place in the app, then
/// calls `on_done` with whether it worked.
pub fn compile_into_directory(
    folder: &Path,
    mtm: MainThreadMarker,
    on_done: impl FnOnce(bool) + 'static,
) {
    if std::fs::create_dir_all(folder).is_err() {
        on_done(false);
        return;
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
    let Some(store) = (unsafe { WKContentRuleListStore::storeWithURL(Some(&url), mtm) }) else {
        on_done(false);
        return;
    };
    let preparation = Rc::new(Preparation {
        pending: Cell::new(RuleListKind::ALL.len()),
        failed: Cell::new(false),
        cleans_default_store: false,
        converted: RefCell::new(None),
        on_ready: RefCell::new(Some(Box::new(move || {
            on_done(state() == ProtectionState::Ready)
        }))),
    });
    let hash = content_hash();
    for kind in RuleListKind::ALL {
        compile(
            &store,
            &NSString::from_str(&kind.identifier(hash)),
            kind,
            preparation.clone(),
        );
    }
}

/// Converts the bundled lists (once per launch) and compiles one rule list.
fn compile(
    store: &WKContentRuleListStore,
    identifier: &NSString,
    kind: RuleListKind,
    preparation: Rc<Preparation>,
) {
    let encoded = {
        let mut converted = preparation.converted.borrow_mut();
        let rules = converted.get_or_insert_with(|| {
            let rules = filter_converter::convert(&[EASYLIST, EASYPRIVACY]);
            eprintln!(
                "wong: converted filter lists: {} network rules, {} element hiding rules, {} filters skipped",
                rules.network.len(),
                rules.cosmetic.len(),
                rules.skipped
            );
            rules
        });
        let list = match kind {
            RuleListKind::Network => &rules.network,
            RuleListKind::Cosmetic => &rules.cosmetic,
        };
        // A unit test keeps the bundled lists under the limit; the cut is a
        // guard so an oversized list degrades instead of failing to compile.
        let list = &list[..list.len().min(filter_converter::WEBKIT_RULE_LIMIT)];
        serde_json::to_string(list).unwrap_or_else(|_| "[]".to_string())
    };
    let done = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
        // SAFETY: WebKit passes a valid list or error, or null.
        let list = unsafe { Retained::retain(list) };
        let error = unsafe { Retained::retain(error) }
            .map(|error| error.localizedDescription().to_string());
        finish_one(&preparation, list, error);
    });
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(identifier),
            Some(&NSString::from_str(&encoded)),
            Some(&done),
        );
    }
}

fn finish_one(
    preparation: &Preparation,
    list: Option<Retained<WKContentRuleList>>,
    error: Option<String>,
) {
    match list {
        Some(list) => COMPILED_LISTS.with_borrow_mut(|lists| lists.push(list)),
        None => {
            eprintln!(
                "wong: content blocking unavailable: {}",
                error.unwrap_or_default()
            );
            preparation.failed.set(true);
        }
    }
    let remaining = preparation.pending.get() - 1;
    preparation.pending.set(remaining);
    if remaining > 0 {
        return;
    }

    if preparation.failed.get() {
        COMPILED_LISTS.with_borrow_mut(Vec::clear);
        STATE.set(ProtectionState::Failed);
    } else {
        STATE.set(ProtectionState::Ready);
        if preparation.cleans_default_store {
            remove_stale_lists();
        }
    }
    // The converted rules are only needed while compiling.
    preparation.converted.borrow_mut().take();
    if let Some(on_ready) = preparation.on_ready.borrow_mut().take() {
        on_ready();
    }
}

/// Deletes compiled lists left behind by older list versions.
fn remove_stale_lists() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else {
        return;
    };
    let hash = content_hash();
    let current: Vec<String> = RuleListKind::ALL
        .iter()
        .map(|kind| kind.identifier(hash))
        .collect();
    let store_for_removal = store.clone();
    let listed = RcBlock::new(move |identifiers: *mut NSArray<NSString>| {
        // SAFETY: WebKit passes a valid array or null.
        let Some(identifiers) = (unsafe { Retained::retain(identifiers) }) else {
            return;
        };
        for identifier in identifiers.iter() {
            let name = identifier.to_string();
            if name.starts_with(IDENTIFIER_PREFIX) && !current.contains(&name) {
                let ignore = RcBlock::new(|_error: *mut NSError| {});
                unsafe {
                    store_for_removal.removeContentRuleListForIdentifier_completionHandler(
                        Some(&identifier),
                        Some(&ignore),
                    );
                }
            }
        }
    });
    unsafe { store.getAvailableContentRuleListIdentifiers(Some(&listed)) };
}

/// Attaches or removes the rule lists on a tab's content controller for a
/// navigation to `host`. Call before the main frame loads.
pub fn configure_for_host(controller: &WKUserContentController, host: Option<&str>) {
    unsafe { controller.removeAllContentRuleLists() };
    let disabled = host.is_some_and(|host| settings::is_protection_disabled_for(&site_key(host)));
    if disabled {
        return;
    }
    COMPILED_LISTS.with_borrow(|lists| {
        for list in lists {
            unsafe { controller.addContentRuleList(list) };
        }
    });
}

/// The settings key for a site: lowercase host without a leading `www.`, so
/// turning protection off for `www.example.com` also covers `example.com`.
pub fn site_key(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host.strip_prefix("www.")
        .map(str::to_string)
        .unwrap_or(host)
}

/// FNV-1a over the list text and converter version. Stable across Rust
/// versions, unlike `DefaultHasher`, so cached lists survive toolchain
/// updates.
fn content_hash() -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let version = filter_converter::CONVERTER_VERSION.to_le_bytes();
    [EASYLIST.as_bytes(), EASYPRIVACY.as_bytes(), &version]
        .into_iter()
        .flatten()
        .fold(OFFSET_BASIS, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_keys_ignore_www_and_case() {
        assert_eq!(site_key("www.Example.com"), "example.com");
        assert_eq!(site_key("news.example.com."), "news.example.com");
    }
}
