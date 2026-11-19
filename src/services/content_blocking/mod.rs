//! Built-in tracker and ad blocking (project decision 5).
//!
//! EasyList and EasyPrivacy ship inside the app (`filter-lists/`), so the
//! browser never downloads anything on its own; new lists arrive with app
//! updates. At launch they are converted to WebKit content rules
//! (`filter_converter`) and compiled by WebKit's `WKContentRuleListStore`,
//! which caches the compiled form on disk. Later launches only look the
//! cached lists up, keyed by a hash of the list text and converter version.
//!
//! WebKit applies the compiled lists inside the web content process, before
//! a request is sent. It does not report what it blocked, so wong shows
//! whether protection is on, not a count.
//!
//! Protection can be turned off entirely in Settings (project decision 28).
//! While it is off the lists are not compiled at all, so turning it off
//! also skips the one-time compile; turning it back on starts it.
//!
//! Protection can also be turned off per site. Rule lists are attached to or
//! removed from a tab's `WKUserContentController` before each main-frame
//! navigation, depending on the destination site. What a controller has
//! attached is remembered on the controller itself, so a navigation that
//! wants what is already there changes nothing (`configure_for_host`).

pub mod filter_converter;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSArray, NSError, NSNumber, NSString};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKUserContentController};

use crate::services::settings;

/// The bundled EasyList (ads). See `filter-lists/README.md` for sources
/// and licences; `scripts/update-filter-lists.sh` refreshes the files.
pub const EASYLIST: &str = include_str!("../../../filter-lists/easylist.txt");
/// The bundled EasyPrivacy (trackers), from the same source as [`EASYLIST`].
pub const EASYPRIVACY: &str = include_str!("../../../filter-lists/easyprivacy.txt");

/// Prefix of every rule list identifier wong stores, used to clean up lists
/// compiled from older list versions.
const IDENTIFIER_PREFIX: &str = "wong.";

/// Whether blocking could be set up at launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtectionState {
    /// The user turned blocking off in Settings.
    Off,
    /// Still compiling (first launch or after an update).
    Starting,
    /// The lists are loaded and attached to every protected page.
    Ready,
    /// WebKit rejected the rules; pages load unprotected and the toolbar
    /// says so.
    Failed,
}

thread_local! {
    /// Set while `prepare` runs, so turning protection on twice does not
    /// compile twice.
    static PREPARING: Cell<bool> = const { Cell::new(false) };
    static STATE: Cell<ProtectionState> = const { Cell::new(ProtectionState::Starting) };
    static COMPILED_LISTS: RefCell<Vec<Retained<WKContentRuleList>>> = const { RefCell::new(Vec::new()) };
    /// Counts the changes of `COMPILED_LISTS`, starting at 1. A content
    /// controller remembers the count its lists were attached at, so
    /// lists attached before a change are replaced at its next use.
    static LISTS_GENERATION: Cell<u64> = const { Cell::new(1) };
}

/// What a content controller remembers when no rule list is attached.
const NOTHING_ATTACHED: u64 = 0;

/// The key of the associated object that holds, on a content controller,
/// the list generation attached to it. Only its address is used.
static ATTACHED_GENERATION_KEY: u8 = 0;

/// Changes the loaded lists and counts the change.
fn change_compiled_lists(change: impl FnOnce(&mut Vec<Retained<WKContentRuleList>>)) {
    COMPILED_LISTS.with_borrow_mut(change);
    LISTS_GENERATION.set(LISTS_GENERATION.get() + 1);
}

/// Where protection stands now. The window code holds page loads back
/// while it is [`ProtectionState::Starting`].
pub fn state() -> ProtectionState {
    STATE.get()
}

/// The two compiled lists wong keeps (WebKit caps one list at 150 000
/// rules).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// Shared between the asynchronous WebKit callbacks of one `prepare` call.
struct Preparation {
    store: Retained<WKContentRuleListStore>,
    /// The lists' identifiers are made from this hash of their text.
    content_hash: u64,
    /// Lists not yet looked up or compiled.
    pending: Cell<usize>,
    /// Lists WebKit has not answered the lookup for yet.
    lookups_pending: Cell<usize>,
    failed: Cell<bool>,
    /// The lists WebKit has no compiled form of.
    missing: RefCell<Vec<RuleListKind>>,
    /// The JSON text of the missing lists that are not handed to WebKit
    /// yet. Each text leaves here, and is dropped, when its compile
    /// starts; WebKit compiles one list at a time.
    waiting: RefCell<VecDeque<(RuleListKind, String)>>,
    on_ready: RefCell<Option<Box<dyn FnOnce()>>>,
}

/// Starts protection at launch if the user has it on; otherwise records
/// that it is off and compiles nothing. `on_ready` runs once the lists are
/// ready, or at once when protection is off: a page may already be held
/// back by then (a link that launched wong opens its window before this
/// runs), and with protection off nothing else would ever release it
/// (ADR 0035, F12).
pub fn start(mtm: MainThreadMarker, on_ready: fn()) {
    if settings::protection_enabled() {
        prepare(mtm, on_ready);
    } else {
        STATE.set(ProtectionState::Off);
        on_ready();
    }
}

/// Turns protection on or off from Settings and saves the choice. Turning it
/// on loads (or compiles) the lists unless they are already loaded;
/// `on_ready` runs when they are.
pub fn set_enabled(enabled: bool, mtm: MainThreadMarker, on_ready: fn()) {
    settings::set_protection_enabled(enabled);
    if !enabled {
        STATE.set(ProtectionState::Off);
        return;
    }
    let loaded = COMPILED_LISTS.with_borrow(|lists| !lists.is_empty());
    if loaded {
        STATE.set(ProtectionState::Ready);
        on_ready();
    } else if !PREPARING.get() {
        STATE.set(ProtectionState::Starting);
        prepare(mtm, on_ready);
    } else {
        STATE.set(ProtectionState::Starting);
    }
}

/// Loads (or compiles on first use) the rule lists, then calls `on_ready`
/// on the main thread. `on_ready` runs even if compiling fails. Until then
/// `state()` is `Starting` and the window controller holds page loads back.
fn prepare(mtm: MainThreadMarker, on_ready: impl FnOnce() + 'static) {
    PREPARING.set(true);
    let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else {
        // Nothing is being prepared any more; with the flag left set, a
        // later `set_enabled(true)` waited for a result that never came
        // and every page load was held.
        PREPARING.set(false);
        STATE.set(ProtectionState::Failed);
        on_ready();
        return;
    };
    let preparation = Rc::new(Preparation {
        store,
        content_hash: content_hash(),
        pending: Cell::new(RuleListKind::ALL.len()),
        lookups_pending: Cell::new(RuleListKind::ALL.len()),
        failed: Cell::new(false),
        missing: RefCell::new(Vec::new()),
        waiting: RefCell::new(VecDeque::new()),
        on_ready: RefCell::new(Some(Box::new(on_ready))),
    });

    for kind in RuleListKind::ALL {
        let identifier = NSString::from_str(&kind.identifier(preparation.content_hash));
        let answered = preparation.clone();
        let looked_up = RcBlock::new(move |list: *mut WKContentRuleList, _error: *mut NSError| {
            // SAFETY: WebKit passes a valid list or null.
            match unsafe { Retained::retain(list) } {
                Some(list) => finish_one(&answered, Some(list), None),
                None => answered.missing.borrow_mut().push(kind),
            }
            let lookups_pending = answered.lookups_pending.get() - 1;
            answered.lookups_pending.set(lookups_pending);
            // Compiling starts once every lookup has answered, so the
            // lists are converted once and only the missing ones kept.
            if lookups_pending == 0 {
                convert_missing(&answered);
                compile_next(&answered);
            }
        });
        unsafe {
            preparation
                .store
                .lookUpContentRuleListForIdentifier_completionHandler(
                    Some(&identifier),
                    Some(&looked_up),
                )
        };
    }
}

/// Converts the bundled lists and keeps the JSON text of the lists WebKit
/// has to compile. Nothing is converted when every list was found.
///
/// What is alive afterwards is the text alone (about 13.5 MB for the
/// network list and 1.2 MB for element hiding): the converter writes each
/// rule into its list's text as it goes and builds no tree of values
/// (`filter_converter::RuleList`).
fn convert_missing(preparation: &Preparation) {
    let missing = preparation.missing.take();
    if missing.is_empty() {
        return;
    }
    let rules = filter_converter::convert(&[EASYLIST, EASYPRIVACY]);
    eprintln!(
        "wong: converted filter lists: {} network rules, {} element hiding rules, {} filters skipped, {} bytes of rule text",
        rules.network.len(),
        rules.cosmetic.len(),
        rules.skipped,
        rules.network.text_bytes() + rules.cosmetic.text_bytes()
    );
    let filter_converter::ConvertedRules {
        network, cosmetic, ..
    } = rules;
    let mut texts = [
        (RuleListKind::Network, Some(network)),
        (RuleListKind::Cosmetic, Some(cosmetic)),
    ];
    let mut waiting = preparation.waiting.borrow_mut();
    for kind in missing {
        let list = texts
            .iter_mut()
            .find(|(candidate, _)| *candidate == kind)
            .and_then(|(_, list)| list.take());
        if let Some(list) = list {
            waiting.push_back((kind, list.into_json()));
        }
    }
    // A list that was found compiled is dropped here with `texts`.
}

/// Hands the next missing list to WebKit, if one waits. The following
/// one starts when this one is done, so only one list's text is in
/// WebKit's hands (and compiler) at a time.
fn compile_next(preparation: &Rc<Preparation>) {
    let Some((kind, text)) = preparation.waiting.borrow_mut().pop_front() else {
        return;
    };
    let identifier = NSString::from_str(&kind.identifier(preparation.content_hash));
    let encoded = NSString::from_str(&text);
    // WebKit has its own copy from here on; wong's goes now rather than
    // when this function returns.
    drop(text);
    let compiled = preparation.clone();
    let done = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
        // SAFETY: WebKit passes a valid list or error, or null.
        let list = unsafe { Retained::retain(list) };
        let error = unsafe { Retained::retain(error) }
            .map(|error| error.localizedDescription().to_string());
        // The next list starts before this one is reported: the report
        // of the last list ends the preparation.
        compile_next(&compiled);
        finish_one(&compiled, list, error);
    });
    unsafe {
        preparation
            .store
            .compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&identifier),
                Some(&encoded),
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
        Some(list) => change_compiled_lists(|lists| lists.push(list)),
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

    PREPARING.set(false);
    if preparation.failed.get() {
        change_compiled_lists(Vec::clear);
        STATE.set(ProtectionState::Failed);
    } else {
        STATE.set(ProtectionState::Ready);
        remove_stale_lists(&preparation.store, preparation.content_hash);
    }
    // The user may have turned protection off while the lists compiled.
    if !settings::protection_enabled() {
        STATE.set(ProtectionState::Off);
    }
    // Every text was handed to WebKit and dropped by now; after a
    // failure nothing is left waiting either.
    preparation.waiting.borrow_mut().clear();
    if let Some(on_ready) = preparation.on_ready.borrow_mut().take() {
        on_ready();
    }
}

/// Deletes compiled lists left behind by older list versions from
/// `store`. `hash` is the current lists' [`content_hash`], passed in
/// because computing it reads all 3.6 MB of list text on the main thread.
fn remove_stale_lists(store: &Retained<WKContentRuleListStore>, hash: u64) {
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
///
/// Nothing is touched when the controller already has what is wanted.
/// Taking the lists off and putting them back on every main-frame
/// decision (redirects, back and forward, a link to a `#fragment` of the
/// shown page) also took the element hiding rules away from a page that
/// stays (ADR 0035, F05).
pub fn configure_for_host(controller: &WKUserContentController, host: Option<&str>) {
    let disabled_for_site =
        host.is_some_and(|host| settings::is_protection_disabled_for(&site_key(host)));
    let wanted = wanted_generation(state(), disabled_for_site, LISTS_GENERATION.get());
    if attached_generation(controller) == Some(wanted) {
        return;
    }
    unsafe { controller.removeAllContentRuleLists() };
    if wanted != NOTHING_ATTACHED {
        COMPILED_LISTS.with_borrow(|lists| {
            for list in lists {
                unsafe { controller.addContentRuleList(list) };
            }
        });
    }
    remember_attached_generation(controller, wanted);
}

/// The list generation a content controller should have attached:
/// `lists_generation` while protection applies to the site, and
/// [`NOTHING_ATTACHED`] when it is off, in Settings or for the site.
fn wanted_generation(
    state: ProtectionState,
    disabled_for_site: bool,
    lists_generation: u64,
) -> u64 {
    if state == ProtectionState::Off || disabled_for_site {
        NOTHING_ATTACHED
    } else {
        lists_generation
    }
}

/// What `configure_for_host` last attached to `controller`; `None` for a
/// controller it has not seen. The value lives on the controller (an
/// associated object), so it cannot outlive it or be mistaken for
/// another controller's, as an entry in a map keyed by address could.
fn attached_generation(controller: &WKUserContentController) -> Option<u64> {
    let object: *const WKUserContentController = controller;
    // SAFETY: `controller` is a live object; the key is a static's
    // address; only `remember_attached_generation` stores under it, and
    // it stores an `NSNumber`.
    let number = unsafe {
        objc2::ffi::objc_getAssociatedObject(object.cast(), attached_generation_key())
            .cast::<NSNumber>()
            .as_ref()
    };
    number.map(NSNumber::as_u64)
}

fn remember_attached_generation(controller: &WKUserContentController, generation: u64) {
    let object: *const WKUserContentController = controller;
    let number = NSNumber::new_u64(generation);
    // SAFETY: as in `attached_generation`; the controller retains the
    // number and releases it with itself.
    unsafe {
        objc2::ffi::objc_setAssociatedObject(
            object.cast_mut().cast(),
            attached_generation_key(),
            Retained::as_ptr(&number).cast_mut().cast(),
            objc2::ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
    }
}

fn attached_generation_key() -> *const std::ffi::c_void {
    let key: *const u8 = &ATTACHED_GENERATION_KEY;
    key.cast()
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
    fn lists_are_wanted_unless_protection_is_off_anywhere() {
        let generation = 7;
        for state in [
            ProtectionState::Ready,
            ProtectionState::Starting,
            ProtectionState::Failed,
        ] {
            assert_eq!(wanted_generation(state, false, generation), generation);
            assert_eq!(wanted_generation(state, true, generation), NOTHING_ATTACHED);
        }
        assert_eq!(
            wanted_generation(ProtectionState::Off, false, generation),
            NOTHING_ATTACHED
        );
        // Lists loaded later have another generation, so a controller
        // that got the earlier ones is configured again.
        assert_ne!(
            wanted_generation(ProtectionState::Ready, false, generation + 1),
            generation
        );
    }

    #[test]
    fn site_keys_ignore_www_and_case() {
        assert_eq!(site_key("www.Example.com"), "example.com");
        assert_eq!(site_key("news.example.com."), "news.example.com");
    }
}
